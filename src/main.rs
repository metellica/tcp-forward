use std::path::PathBuf;

use clap::Parser;
use tcp_forward::config::Config;
use tcp_forward::server;

#[derive(Parser, Debug)]
#[command(name = "tcp_forward")]
#[command(about = "Single-port multi-protocol TCP forwarder (HTTP/SSH)", long_about = None)]
struct Cli {
    #[arg(long)]
    config: PathBuf,
    #[arg(long, default_value_t = false)]
    validate_only: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    let config_text = tokio::fs::read_to_string(&cli.config).await?;
    let config: Config = serde_yaml::from_str(&config_text)?;
    config.validate()?;

    tracing::info!(
        listen = %config.listen,
        routes = config.routes.len(),
        "loaded config"
    );

    if cli.validate_only {
        tracing::info!("config OK");
        return Ok(());
    }

    server::run(config).await
}
