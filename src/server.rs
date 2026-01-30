use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context as _};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use crate::config::{Config, Protocol, Route};
use crate::proto::detect_protocol;

#[derive(Clone)]
struct Runtime {
    routes: Arc<HashMap<Protocol, SocketAddr>>,
    peek_timeout: Duration,
    max_peek_bytes: usize,
}

pub async fn run(config: Config) -> anyhow::Result<()> {
    let listen_addr: SocketAddr = config
        .listen
        .parse()
        .with_context(|| format!("invalid listen socket addr: {}", config.listen))?;

    let runtime = Runtime {
        routes: Arc::new(build_routes(&config.routes)?),
        peek_timeout: Duration::from_millis(config.peek_timeout_ms),
        max_peek_bytes: config.max_peek_bytes,
    };

    let listener = TcpListener::bind(listen_addr)
        .await
        .with_context(|| format!("failed to bind {}", config.listen))?;

    tracing::info!(listen = %listen_addr, "listening");

    loop {
        let (client, peer) = listener.accept().await?;
        let runtime = runtime.clone();
        tokio::spawn(async move {
            if let Err(err) = handle_client(client, peer, runtime).await {
                tracing::warn!(peer = %peer, err = %err, "connection ended with error");
            }
        });
    }
}

fn build_routes(routes: &[Route]) -> anyhow::Result<HashMap<Protocol, SocketAddr>> {
    let mut map = HashMap::with_capacity(routes.len());
    for route in routes {
        let backend: SocketAddr = route
            .backend
            .parse()
            .with_context(|| format!("invalid backend socket addr: {}", route.backend))?;
        map.insert(route.r#match, backend);
    }
    Ok(map)
}

async fn handle_client(mut client: TcpStream, peer: SocketAddr, runtime: Runtime) -> anyhow::Result<()> {
    client.set_nodelay(true).ok();

    let Some((protocol, initial)) = read_initial_for_protocol(&mut client, &runtime).await? else {
        return Ok(());
    };
    let backend_addr = *runtime
        .routes
        .get(&protocol)
        .ok_or_else(|| anyhow!("no backend configured for {:?}", protocol))?;

    tracing::info!(peer = %peer, proto = ?protocol, backend = %backend_addr, "routing");

    let mut backend = TcpStream::connect(backend_addr)
        .await
        .with_context(|| format!("failed to connect backend {backend_addr}"))?;
    backend.set_nodelay(true).ok();

    if !initial.is_empty() {
        backend.write_all(&initial).await?;
    }

    let (client_to_backend, backend_to_client) =
        tokio::io::copy_bidirectional(&mut client, &mut backend).await?;

    tracing::info!(
        peer = %peer,
        proto = ?protocol,
        c2b = client_to_backend + initial.len() as u64,
        b2c = backend_to_client,
        "connection closed"
    );

    Ok(())
}

async fn read_initial_for_protocol(
    client: &mut TcpStream,
    runtime: &Runtime,
) -> anyhow::Result<Option<(Protocol, Vec<u8>)>> {
    let deadline = tokio::time::Instant::now() + runtime.peek_timeout;

    let mut buf = vec![0u8; runtime.max_peek_bytes];
    let mut filled = 0usize;

    loop {
        if let Some(protocol) = detect_protocol(&buf[..filled]) {
            return Ok(Some((protocol, buf[..filled].to_vec())));
        }
        if filled == runtime.max_peek_bytes {
            return Err(anyhow!(
                "unknown protocol (exceeded max_peek_bytes={})",
                runtime.max_peek_bytes
            ));
        }

        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(anyhow!(
                "protocol detection timeout after {:?}",
                runtime.peek_timeout
            ));
        }

        let remaining = deadline - now;
        let n = tokio::time::timeout(remaining, client.read(&mut buf[filled..]))
            .await
            .map_err(|_| anyhow!("protocol detection timeout after {:?}", runtime.peek_timeout))??;

        if n == 0 {
            if filled == 0 {
                return Ok(None);
            }
            return Err(anyhow!("client disconnected before protocol detected"));
        }
        filled += n;
    }
}
