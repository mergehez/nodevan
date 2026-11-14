use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::sites::SiteStatus;
use crate::state::AppState;
use crate::support;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TunnelStatus {
    Starting,
    Running,
    Error,
}

pub struct TunnelRuntime {
    pub site_id: String,
    pub pid: Option<u32>,
    pub url: Option<String>,
    pub status: TunnelStatus,
    pub error: Option<String>,
    pub generation: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelView {
    pub site_id: String,
    pub url: Option<String>,
    pub status: TunnelStatus,
    pub error: Option<String>,
}

impl TunnelRuntime {
    pub fn view(&self) -> TunnelView {
        TunnelView {
            site_id: self.site_id.clone(),
            url: self.url.clone(),
            status: self.status,
            error: self.error.clone(),
        }
    }
}

/// Cloudflare prints the quick-tunnel URL inside a box on stderr.
pub fn parse_tunnel_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let candidate: String = line[start..]
        .chars()
        .take_while(|ch| !ch.is_whitespace() && *ch != '|' && *ch != '"' && *ch != '\'')
        .collect();
    candidate
        .contains(".trycloudflare.com")
        .then(|| candidate.trim_end_matches('.').to_string())
}

pub fn download_url() -> String {
    let asset = if cfg!(target_arch = "aarch64") {
        "cloudflared-darwin-arm64.tgz"
    } else {
        "cloudflared-darwin-amd64.tgz"
    };
    format!("https://github.com/cloudflare/cloudflared/releases/latest/download/{asset}")
}

pub fn resolve_binary(state: &AppState) -> Option<PathBuf> {
    let configured = state.inner.lock().settings.cloudflared_bin.clone();
    if let Some(raw) = configured.map(|value| support::shellexpand(value.trim())) {
        if !raw.is_empty() {
            let path = PathBuf::from(raw);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let local = state.paths.data_dir.join("bin").join("cloudflared");
    if local.is_file() {
        return Some(local);
    }
    support::which("cloudflared")
}

async fn ensure_binary(state: &AppState) -> Result<PathBuf, String> {
    if let Some(path) = resolve_binary(state) {
        return Ok(path);
    }
    let dir = state.paths.data_dir.join("bin");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|err| format!("Could not create {}: {err}", dir.display()))?;
    let archive = dir.join("cloudflared.tgz");
    let url = download_url();
    let output = Command::new("/usr/bin/curl")
        .args(["-fL", "--retry", "2", "--connect-timeout", "15", "-o"])
        .arg(&archive)
        .arg(&url)
        .output()
        .await
        .map_err(|err| format!("Could not run curl: {err}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Could not download cloudflared: {}",
            detail.lines().last().unwrap_or("network error").trim()
        ));
    }
    let extracted = Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .output()
        .await
        .map_err(|err| format!("Could not unpack cloudflared: {err}"))?;
    let _ = tokio::fs::remove_file(&archive).await;
    if !extracted.status.success() {
        let detail = String::from_utf8_lossy(&extracted.stderr);
        return Err(format!("Could not unpack cloudflared: {}", detail.trim()));
    }
    let binary = dir.join("cloudflared");
    if !binary.is_file() {
        return Err("cloudflared was not found in the downloaded archive.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755));
    }
    let version = Command::new(&binary)
        .arg("--version")
        .output()
        .await
        .map_err(|err| format!("Could not run cloudflared: {err}"))?;
    if !version.status.success() {
        return Err("The downloaded cloudflared binary did not run.".into());
    }
    Ok(binary)
}

pub async fn start(state: &AppState, site_id: &str) -> Result<(), String> {
    let (port, domain) = {
        let inner = state.inner.lock();
        let runtime = inner
            .sites
            .get(site_id)
            .ok_or_else(|| "Site not found.".to_string())?;
        if runtime.status != SiteStatus::Running {
            return Err("Start the site before opening a public tunnel.".into());
        }
        (runtime.config.port, runtime.config.domain.clone())
    };
    {
        let inner = state.inner.lock();
        if let Some(existing) = inner.tunnel.as_ref() {
            if existing.site_id == site_id && existing.status == TunnelStatus::Starting {
                return Ok(());
            }
        }
    }

    let generation = {
        let mut inner = state.inner.lock();
        let generation = inner
            .tunnel
            .as_ref()
            .map(|tunnel| tunnel.generation + 1)
            .unwrap_or(1);
        if let Some(previous) = inner.tunnel.take() {
            if let Some(pid) = previous.pid {
                support::signal_group(pid, libc::SIGTERM);
            }
        }
        inner.tunnel = Some(TunnelRuntime {
            site_id: site_id.to_string(),
            pid: None,
            url: None,
            status: TunnelStatus::Starting,
            error: None,
            generation,
        });
        generation
    };
    state.push_site_log(site_id, "system", "Opening a Cloudflare quick tunnel…");
    state.emit();

    // The first run downloads cloudflared, so keep the command responsive and
    // let the UI follow the state events.
    let state = state.clone();
    let site_id = site_id.to_string();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = launch(&state, &site_id, port, &domain, generation).await {
            fail(&state, generation, &err);
        }
    });
    Ok(())
}

async fn launch(
    state: &AppState,
    site_id: &str,
    port: u16,
    domain: &str,
    generation: u64,
) -> Result<(), String> {
    let binary = ensure_binary(state).await?;
    let mut child = Command::new(&binary)
        .arg("tunnel")
        .arg("--url")
        .arg(format!("http://127.0.0.1:{port}"))
        .arg("--no-autoupdate")
        .arg("--http-host-header")
        .arg(domain)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|err| format!("Could not start cloudflared: {err}"))?;

    let pid = child.id();
    let stderr = child.stderr.take();
    {
        let mut inner = state.inner.lock();
        if let Some(tunnel) = inner.tunnel.as_mut() {
            if tunnel.generation == generation {
                tunnel.pid = pid;
            }
        }
    }

    if let Some(stderr) = stderr {
        let state = state.clone();
        let site = site_id.to_string();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let clean = support::strip_ansi(&line);
                state.push_site_log(&site, "system", format!("[tunnel] {clean}"));
                if let Some(url) = parse_tunnel_url(&clean) {
                    let mut inner = state.inner.lock();
                    let updated = match inner.tunnel.as_mut() {
                        Some(tunnel)
                            if tunnel.generation == generation
                                && tunnel.status == TunnelStatus::Starting =>
                        {
                            tunnel.url = Some(url);
                            tunnel.status = TunnelStatus::Running;
                            true
                        }
                        _ => false,
                    };
                    drop(inner);
                    if updated {
                        state.emit();
                    }
                }
            }
            let mut inner = state.inner.lock();
            if let Some(tunnel) = inner.tunnel.as_mut() {
                if tunnel.generation == generation && !matches!(tunnel.status, TunnelStatus::Error)
                {
                    tunnel.status = TunnelStatus::Error;
                    tunnel.error = Some("The tunnel stopped unexpectedly.".into());
                }
            }
            drop(inner);
            state.emit();
        });
    }

    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(90)).await;
        let mut inner = state.inner.lock();
        let timed_out = match inner.tunnel.as_mut() {
            Some(tunnel)
                if tunnel.generation == generation && tunnel.status == TunnelStatus::Starting =>
            {
                tunnel.status = TunnelStatus::Error;
                tunnel.error = Some("Cloudflare did not return a tunnel URL.".into());
                true
            }
            _ => false,
        };
        drop(inner);
        if timed_out {
            stop(&state);
            state.emit();
        }
    });

    Ok(())
}

fn fail(state: &AppState, generation: u64, message: &str) {
    let mut inner = state.inner.lock();
    if let Some(tunnel) = inner.tunnel.as_mut() {
        if tunnel.generation == generation {
            tunnel.status = TunnelStatus::Error;
            tunnel.error = Some(message.to_string());
        }
    }
    drop(inner);
    state.emit();
}

pub fn stop(state: &AppState) {
    let pid = {
        let mut inner = state.inner.lock();
        match inner.tunnel.take() {
            Some(mut tunnel) => {
                tunnel.generation = tunnel.generation.wrapping_add(1);
                tunnel.pid
            }
            None => None,
        }
    };
    if let Some(pid) = pid {
        support::signal_group(pid, libc::SIGTERM);
    }
    state.emit();
}

pub fn stop_for_site(state: &AppState, site_id: &str) {
    let matches_site = state
        .inner
        .lock()
        .tunnel
        .as_ref()
        .map(|tunnel| tunnel.site_id == site_id)
        .unwrap_or(false);
    if matches_site {
        stop(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_quick_tunnel_banner() {
        let line = "2026-11-14T01:02:03Z INF |  https://quick-fox-lake.trycloudflare.com  |";
        assert_eq!(
            parse_tunnel_url(line).as_deref(),
            Some("https://quick-fox-lake.trycloudflare.com")
        );
        assert_eq!(
            parse_tunnel_url("Visit https://abc-def.trycloudflare.com for results").as_deref(),
            Some("https://abc-def.trycloudflare.com")
        );
        assert_eq!(parse_tunnel_url("INF Registered tunnel connection"), None);
        assert_eq!(parse_tunnel_url("https://example.com"), None);
    }

    #[test]
    fn picks_the_platform_archive() {
        let url = download_url();
        let expected = if cfg!(target_arch = "aarch64") {
            "cloudflared-darwin-arm64.tgz"
        } else {
            "cloudflared-darwin-amd64.tgz"
        };
        assert!(url.ends_with(expected), "unexpected url: {url}");
        assert!(url.starts_with("https://github.com/cloudflare/cloudflared/releases/"));
    }
}
