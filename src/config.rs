use std::collections::HashSet;

use anyhow::{bail, Context as _};
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Http,
    Ssh,
    Tls,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Route {
    #[serde(rename = "match")]
    pub r#match: Protocol,
    pub backend: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub listen: String,
    #[serde(default = "default_peek_timeout_ms")]
    pub peek_timeout_ms: u64,
    #[serde(default = "default_max_peek_bytes")]
    pub max_peek_bytes: usize,
    pub routes: Vec<Route>,
}

fn default_peek_timeout_ms() -> u64 {
    200
}

fn default_max_peek_bytes() -> usize {
    1024
}

/// Minimum bytes needed to detect all supported protocols:
/// - SSH: 4 bytes ("SSH-")
/// - TLS: 6 bytes (record header + handshake type)
/// - HTTP/2 h2c: 24 bytes ("PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n")
/// - HTTP/1.x: 4+ bytes (e.g., "GET ")
const MIN_PEEK_BYTES: usize = 24;

impl Config {
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.listen.trim().is_empty() {
            bail!("config.listen must not be empty");
        }
        if self.routes.is_empty() {
            bail!("config.routes must not be empty");
        }
        if self.max_peek_bytes < MIN_PEEK_BYTES {
            bail!(
                "config.max_peek_bytes must be >= {} (minimum for protocol detection)",
                MIN_PEEK_BYTES
            );
        }

        let mut seen = HashSet::new();
        for route in &self.routes {
            if !seen.insert(route.r#match) {
                bail!("duplicate route for protocol {:?}", route.r#match);
            }
            let backend = route.backend.trim();
            if backend.is_empty() {
                bail!("route.backend must not be empty");
            }
            backend
                .parse::<std::net::SocketAddr>()
                .with_context(|| format!("invalid backend socket addr: {backend}"))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_config() -> Config {
        Config {
            listen: "127.0.0.1:10080".to_string(),
            peek_timeout_ms: 200,
            max_peek_bytes: MIN_PEEK_BYTES,
            routes: vec![Route {
                r#match: Protocol::Http,
                backend: "127.0.0.1:8080".to_string(),
            }],
        }
    }

    #[test]
    fn validate_rejects_too_small_max_peek_bytes() {
        let mut config = base_config();
        config.max_peek_bytes = MIN_PEEK_BYTES - 1;
        let err = config.validate().unwrap_err().to_string();
        assert!(err.contains("max_peek_bytes"));
    }

    #[test]
    fn validate_accepts_min_peek_bytes() {
        let config = base_config();
        config.validate().unwrap();
    }
}
