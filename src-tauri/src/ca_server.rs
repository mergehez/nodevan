use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::state::AppState;

pub const CA_PATH: &str = "/nodevan-ca.crt";

/// Only the public root certificate is ever served, and only for GET/HEAD.
pub fn is_allowed(method: &str, path: &str) -> bool {
    matches!(method, "GET" | "HEAD") && path.split('?').next() == Some(CA_PATH)
}

/// Serves the root CA over plain HTTP so a phone can download it by scanning a
/// QR code. Listens on the LAN; port is picked next to the expose port.
pub async fn start(state: AppState) {
    let base = state.inner.lock().settings.expose_port;
    let mut bound = None;
    for port in base.saturating_add(1)..=base.saturating_add(20) {
        if let Ok(listener) = TcpListener::bind(("0.0.0.0", port)).await {
            bound = Some((listener, port));
            break;
        }
    }
    let Some((listener, port)) = bound else {
        return;
    };
    {
        let mut inner = state.inner.lock();
        inner.ca_port = Some(port);
    }
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            continue;
        };
        let state = state.clone();
        tokio::spawn(async move {
            let mut buffer = vec![0u8; 8192];
            let read = tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buffer)).await;
            let Ok(Ok(read)) = read else {
                return;
            };
            let request = String::from_utf8_lossy(&buffer[..read]);
            let mut parts = request
                .lines()
                .next()
                .unwrap_or_default()
                .split_whitespace();
            let method = parts.next().unwrap_or_default();
            let path = parts.next().unwrap_or_default();
            let certificate = std::fs::read(state.paths.ca_root()).unwrap_or_default();

            let response = if !certificate.is_empty() && is_allowed(method, path) {
                let mut header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/x-x509-ca-cert\r\nContent-Disposition: attachment; filename=\"nodevan-ca.crt\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                    certificate.len()
                )
                .into_bytes();
                if method == "GET" {
                    header.extend_from_slice(&certificate);
                }
                header
            } else {
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found"
                    .to_vec()
            };
            let _ = socket.write_all(&response).await;
            let _ = socket.shutdown().await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_only_the_certificate() {
        assert!(is_allowed("GET", CA_PATH));
        assert!(is_allowed("HEAD", CA_PATH));
        assert!(is_allowed("GET", "/nodevan-ca.crt?download=1"));
        assert!(!is_allowed("POST", CA_PATH));
        assert!(!is_allowed("GET", "/"));
        assert!(!is_allowed("GET", "/../secret"));
    }
}
