//! Second-instance hand-off.
//!
//! When [`crate::DractionRuntime::bootstrap`] finds the lock held by another
//! process, the second instance asks the running one to show its window: the
//! port comes from the lifecycle state file the first instance wrote, the
//! bearer token from the base dir, and the request is an authenticated
//! `POST /api/v1/app/show` on the local API. The running instance answers
//! with a `UI_SHOW` event on its bus; the second instance then exits.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

/// The base dir [`crate::DractionRuntime::bootstrap`] would use:
/// `DRACTION_BASE_DIR` when set, otherwise `~/Draction`.
pub fn resolve_base_dir() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("DRACTION_BASE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let home = dirs::home_dir().context("Cannot find home directory")?;
    Ok(home.join("Draction"))
}

/// Ask the running instance to show its window.
///
/// Ok means the running instance accepted the request; the caller then exits.
pub async fn request_show_window(base_dir: &Path) -> Result<()> {
    let state_path = base_dir.join("state.json");
    let state = draction_lifecycle::state_file::read_state(&state_path)
        .with_context(|| format!("Read the state file at {}", state_path.display()))?;
    let token = read_token(base_dir)?;
    post_show(state.port, &token).await
}

/// The bearer token the running instance wrote to `config.json`.
fn read_token(base_dir: &Path) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct Config {
        token: String,
    }

    let config_path = base_dir.join("config.json");
    let content = std::fs::read_to_string(&config_path)
        .with_context(|| format!("Read {}", config_path.display()))?;
    let config: Config = serde_json::from_str(&content)
        .with_context(|| format!("Parse {}", config_path.display()))?;
    Ok(config.token)
}

/// A minimal HTTP/1.1 POST. The API is localhost-only plain HTTP, so a
/// hand-written request avoids pulling in an HTTP client.
async fn post_show(port: u16, token: &str) -> Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect(addr)
        .await
        .with_context(|| format!("Connect to the running instance on port {port}"))?;

    let request = format!(
        "POST /api/v1/app/show HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Authorization: Bearer {token}\r\n\
         Content-Length: 0\r\n\
         Connection: close\r\n\
         \r\n"
    );
    stream
        .write_all(request.as_bytes())
        .await
        .context("Send the show request")?;

    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .await
        .context("Read the show response")?;

    let head = String::from_utf8_lossy(&response);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok());

    match status {
        Some(200..=299) => Ok(()),
        Some(code) => bail!("The running instance answered HTTP {code}"),
        None => bail!("The running instance sent an unreadable response"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hand-off reaches a bootstrapped runtime: the state file carries the
    /// real port, and the show request emits UI_SHOW on the bus.
    #[tokio::test]
    async fn request_show_window_reaches_the_running_instance() {
        let tmp = tempfile::TempDir::new().unwrap();
        let runtime = crate::DractionRuntime::bootstrap_with_base_and_port(
            tmp.path().to_path_buf(),
            9701,
        )
        .await
        .expect("bootstrap against a temp dir must succeed");

        let mut rx = runtime.subscribe();
        request_show_window(tmp.path()).await.unwrap();

        let mut saw_show = false;
        for _ in 0..4 {
            match rx.recv().await {
                Ok(envelope) if envelope.payload["type"].as_str() == Some("UI_SHOW") => {
                    saw_show = true;
                    break;
                }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        assert!(saw_show, "UI_SHOW must reach bus subscribers");
    }

    /// A missing state file is a clear error, not a panic.
    #[tokio::test]
    async fn request_show_window_without_a_state_file_errors() {
        let tmp = tempfile::TempDir::new().unwrap();
        let err = request_show_window(tmp.path()).await.unwrap_err();
        assert!(err.to_string().contains("state.json"), "{err}");
    }
}