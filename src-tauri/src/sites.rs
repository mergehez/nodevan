use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use uuid::Uuid;

use crate::logbuf::LOG_CAPACITY;
use crate::paths::AppPaths;
use crate::services;
use crate::settings::Settings;
use crate::state::AppState;
use crate::support;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SiteStatus {
    Stopped,
    Starting,
    Running,
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteConfig {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub path: String,
    pub start_command: String,
    pub port: u16,
    pub framework: String,
    #[serde(default)]
    pub node_version: Option<String>,
    /// Served on the LAN expose port so phones can reach this site.
    #[serde(default)]
    pub exposed: bool,
    pub created_at: i64,
}

pub struct SiteRuntime {
    pub config: SiteConfig,
    pub hmr_port: Option<u16>,
    pub status: SiteStatus,
    pub child: Option<tokio::process::Child>,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub error: Option<String>,
    pub generation: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteView {
    #[serde(flatten)]
    pub config: SiteConfig,
    pub status: SiteStatus,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub error: Option<String>,
    pub url: String,
    pub expose_url: Option<String>,
}

impl SiteRuntime {
    pub fn new(config: SiteConfig) -> Self {
        Self {
            config,
            hmr_port: None,
            status: SiteStatus::Stopped,
            child: None,
            pid: None,
            started_at: None,
            error: None,
            generation: 0,
        }
    }

    pub fn view(&self, settings: &Settings) -> SiteView {
        SiteView {
            config: self.config.clone(),
            status: self.status,
            pid: self.pid,
            started_at: self.started_at,
            error: self.error.clone(),
            url: settings.site_url(&self.config.domain),
            expose_url: expose_url(settings, self.config.exposed, support::lan_ip().as_deref()),
        }
    }
}

/// The phone-facing URL of an exposed site. Always HTTPS (Caddy serves the
/// expose port with its internal CA).
pub fn expose_url(settings: &Settings, exposed: bool, ip: Option<&str>) -> Option<String> {
    if !exposed {
        return None;
    }
    ip.map(|ip| format!("https://{ip}:{}", settings.expose_port))
}

#[derive(Serialize, Deserialize)]
struct SitesFile {
    sites: Vec<SiteConfig>,
}

pub fn load(paths: &AppPaths) -> Result<Vec<SiteConfig>, String> {
    let raw = match fs::read_to_string(&paths.sites_file) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("Could not read sites.json: {err}")),
    };

    let parsed = serde_json::from_str::<SitesFile>(&raw).or_else(|_| {
        serde_json::from_str::<Vec<SiteConfig>>(&raw).map(|sites| SitesFile { sites })
    });

    match parsed {
        Ok(file) => Ok(file.sites),
        Err(err) => {
            let backup = paths
                .sites_file
                .with_extension(format!("json.broken-{}", Utc::now().timestamp()));
            let _ = fs::rename(&paths.sites_file, &backup);
            eprintln!(
                "[sites] could not parse sites.json ({err}); moved to {}",
                backup.display()
            );
            Ok(Vec::new())
        }
    }
}

pub fn save(paths: &AppPaths, sites: &[SiteConfig]) -> Result<(), String> {
    let body = serde_json::to_string_pretty(&SitesFile {
        sites: sites.to_vec(),
    })
    .map_err(|err| format!("Could not serialize sites: {err}"))?;
    let tmp = paths.sites_file.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|err| format!("Could not write sites.json: {err}"))?;
    fs::rename(tmp, &paths.sites_file).map_err(|err| format!("Could not save sites.json: {err}"))
}

pub async fn create(
    state: &AppState,
    name: Option<String>,
    domain: Option<String>,
    path: String,
    start_command: Option<String>,
    port: Option<u16>,
    auto_start: bool,
) -> Result<SiteConfig, String> {
    let directory = PathBuf::from(support::shellexpand(path.trim()));
    if !directory.is_dir() {
        return Err(format!("{} is not a directory.", directory.display()));
    }

    let detected = detect_project(&directory);
    let domain = match domain.map(|value| value.trim().to_string()) {
        Some(value) if !value.is_empty() => support::normalize_domain(&value)?,
        _ => detected.domain.clone(),
    };
    let name = name
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            domain
                .trim_end_matches(".test")
                .split('.')
                .next()
                .unwrap_or("app")
                .to_string()
        });
    let start_command = start_command
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| detected.start_command.clone());

    let port = {
        let inner = state.inner.lock();
        if inner
            .sites
            .values()
            .any(|runtime| runtime.config.domain == domain)
        {
            return Err(format!("{domain} is already registered."));
        }
        if inner
            .sites
            .values()
            .any(|runtime| PathBuf::from(&runtime.config.path) == directory)
        {
            return Err("That folder is already registered as a site.".into());
        }
        match port {
            Some(requested) => validate_port(&inner, requested, None)?,
            None => allocate_port(&inner)?,
        }
    };

    let config = SiteConfig {
        id: Uuid::new_v4().simple().to_string(),
        name,
        domain,
        path: directory.display().to_string(),
        start_command,
        port,
        framework: detected.framework,
        node_version: node_version().await,
        exposed: false,
        created_at: Utc::now().timestamp_millis(),
    };

    {
        let mut inner = state.inner.lock();
        inner.site_logs.insert(
            config.id.clone(),
            crate::logbuf::RingBuffer::new(LOG_CAPACITY),
        );
        inner
            .sites
            .insert(config.id.clone(), SiteRuntime::new(config.clone()));
    }

    if let Err(err) = state.persist_sites() {
        let mut inner = state.inner.lock();
        inner.sites.remove(&config.id);
        inner.site_logs.remove(&config.id);
        return Err(err);
    }

    if auto_start {
        let id = config.id.clone();
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(err) = start(&state, &id).await {
                state.notice("error", err);
            }
        });
    }

    state.emit();
    Ok(config)
}

pub async fn update_site(
    state: &AppState,
    id: &str,
    name: Option<String>,
    domain: Option<String>,
    path: Option<String>,
    start_command: Option<String>,
    port: Option<u16>,
) -> Result<(), String> {
    let was_running = state
        .inner
        .lock()
        .sites
        .get(id)
        .map(|runtime| matches!(runtime.status, SiteStatus::Running | SiteStatus::Starting))
        .unwrap_or(false);

    if was_running {
        stop(state, id).await?;
    }

    if let Err(err) = update(state, id, name, domain, path, start_command, port) {
        if was_running {
            let _ = start(state, id).await;
        }
        return Err(err);
    }

    if was_running {
        start(state, id)
            .await
            .map_err(|err| format!("Site updated, but restart failed: {err}"))?;
    }

    state.emit();
    Ok(())
}

pub fn update(
    state: &AppState,
    id: &str,
    name: Option<String>,
    domain: Option<String>,
    path: Option<String>,
    start_command: Option<String>,
    port: Option<u16>,
) -> Result<(), String> {
    let mut inner = state.inner.lock();
    {
        let runtime = inner
            .sites
            .get(id)
            .ok_or_else(|| "Site not found.".to_string())?;
        if matches!(runtime.status, SiteStatus::Running | SiteStatus::Starting) {
            return Err("Stop the site before editing it.".into());
        }
    }

    let domain = match domain {
        Some(domain) => {
            let normalized = support::normalize_domain(&domain)?;
            if inner
                .sites
                .iter()
                .any(|(other_id, other)| other_id != id && other.config.domain == normalized)
            {
                return Err(format!("{normalized} is already registered."));
            }
            Some(normalized)
        }
        None => None,
    };
    let path = match path {
        Some(path) => {
            let dir = PathBuf::from(support::shellexpand(path.trim()));
            if !dir.is_dir() {
                return Err(format!("{} is not a directory.", dir.display()));
            }
            Some(dir.display().to_string())
        }
        None => None,
    };
    let port = match port {
        Some(port) => Some(validate_port(&inner, port, Some(id))?),
        None => None,
    };

    let runtime = inner
        .sites
        .get_mut(id)
        .ok_or_else(|| "Site not found.".to_string())?;
    if let Some(domain) = domain {
        runtime.config.domain = domain;
    }
    if let Some(path) = path {
        runtime.config.path = path;
    }
    if let Some(name) = name {
        if !name.trim().is_empty() {
            runtime.config.name = name.trim().to_string();
        }
    }
    if let Some(command) = start_command {
        if !command.trim().is_empty() {
            runtime.config.start_command = command.trim().to_string();
        }
    }
    if let Some(port) = port {
        runtime.config.port = port;
    }
    drop(inner);
    state.persist_sites()?;
    // The domain may have changed while the site was stopped, so refresh the
    // routes even when no restart follows.
    let state = state.clone();
    tokio::spawn(async move {
        let _ = services::apply_caddy(&state).await;
    });
    Ok(())
}

/// Serves one site on the LAN expose port. Only one site is exposed at a time.
pub fn set_exposed(state: &AppState, id: &str, exposed: bool) -> Result<(), String> {
    if exposed {
        if support::lan_ip().is_none() {
            return Err("No LAN address found. Connect this Mac to Wi-Fi or Ethernet.".to_string());
        }
        let port = state.inner.lock().settings.expose_port;
        if !support::is_port_free(port) {
            return Err(format!("Port {port} is already in use."));
        }
    }
    {
        let mut inner = state.inner.lock();
        if !inner.sites.contains_key(id) {
            return Err("Site not found.".to_string());
        }
        for (site_id, runtime) in inner.sites.iter_mut() {
            runtime.config.exposed = exposed && site_id == id;
        }
    }
    state.persist_sites()?;
    state.emit();
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        let _ = services::apply_caddy(&state).await;
    });
    Ok(())
}

pub fn remove(state: &AppState, id: &str) -> Result<(), String> {
    crate::tunnel::stop_for_site(state, id);
    let pid = {
        let mut inner = state.inner.lock();
        let Some(runtime) = inner.sites.remove(id) else {
            return Err("Site not found.".into());
        };
        inner.site_logs.remove(id);
        runtime.pid
    };
    if let Some(pid) = pid {
        support::signal_group(pid, libc::SIGTERM);
    }
    persist_running_pids(state);
    state.persist_sites()?;
    state.emit();
    let state = state.clone();
    tokio::spawn(async move {
        let _ = services::apply_caddy(&state).await;
    });
    Ok(())
}

pub fn allocate_port(inner: &crate::state::Inner) -> Result<u16, String> {
    let used: std::collections::HashSet<u16> = inner
        .sites
        .values()
        .map(|runtime| runtime.config.port)
        .collect();
    for port in 4100..=4200u16 {
        if !used.contains(&port) && support::is_port_free(port) {
            return Ok(port);
        }
    }
    Err("No free port in the 4100–4200 range. Stop another site or choose a port manually.".into())
}

fn validate_port(
    inner: &crate::state::Inner,
    port: u16,
    ignore_id: Option<&str>,
) -> Result<u16, String> {
    if port < 1024 {
        return Err("Choose a site port between 1024 and 65535.".into());
    }
    if inner.sites.iter().any(|(other_id, runtime)| {
        Some(other_id.as_str()) != ignore_id && runtime.config.port == port
    }) {
        return Err(format!("Port {port} is already assigned to another site."));
    }
    if !support::is_port_free(port) {
        return Err(format!("Port {port} is already in use."));
    }
    Ok(port)
}

fn running_pids_path(state: &AppState) -> PathBuf {
    state.paths.data_dir.join("site-pids.json")
}

fn persist_running_pids(state: &AppState) {
    let entries: std::collections::BTreeMap<String, u32> = {
        let inner = state.inner.lock();
        inner
            .sites
            .values()
            .filter_map(|runtime| runtime.pid.map(|pid| (runtime.config.id.clone(), pid)))
            .collect()
    };
    let path = running_pids_path(state);
    if entries.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    let Ok(raw) = serde_json::to_string(&entries) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, raw).is_ok() {
        let _ = fs::rename(tmp, path);
    }
}

/// Kills dev server groups recorded by a previous Nodevan run (force-quit or
/// crash) so their ports are free before sites auto-start.
pub fn cleanup_stale_pids(state: &AppState) {
    let path = running_pids_path(state);
    let Ok(raw) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(entries) = serde_json::from_str::<std::collections::BTreeMap<String, u32>>(&raw) else {
        let _ = fs::remove_file(&path);
        return;
    };
    let mut killed = 0;
    for (id, pid) in entries {
        let site_path = state
            .inner
            .lock()
            .sites
            .get(&id)
            .map(|runtime| runtime.config.path.clone());
        let Some(site_path) = site_path else {
            continue;
        };
        if !support::process_alive(pid) {
            continue;
        }
        // Only kill processes still running from the site's folder (PID reuse
        // or a manually started shell elsewhere must not be touched).
        let matches = support::process_cwd(pid)
            .map(|cwd| cwd == site_path || cwd.starts_with(&format!("{site_path}/")))
            .unwrap_or(false);
        if matches {
            support::signal_group(pid, libc::SIGKILL);
            killed += 1;
        }
    }
    let _ = fs::remove_file(&path);
    if killed > 0 {
        state.notice(
            "warn",
            format!("Cleaned up {killed} dev server(s) left over from a previous run."),
        );
    }
}

pub async fn start(state: &AppState, id: &str) -> Result<(), String> {
    if state.shutting_down() {
        return Err("Nodevan is shutting down.".into());
    }
    state.inner.lock().resume_sites.retain(|entry| entry != id);
    let (command_line, cwd, port, generation, domain) = {
        let mut inner = state.inner.lock();
        let runtime = inner
            .sites
            .get_mut(id)
            .ok_or_else(|| "Site not found.".to_string())?;
        if matches!(runtime.status, SiteStatus::Running | SiteStatus::Starting) {
            return Ok(());
        }
        let cwd = PathBuf::from(&runtime.config.path);
        if !cwd.is_dir() {
            runtime.status = SiteStatus::Error;
            runtime.error = Some(format!("{} no longer exists.", cwd.display()));
            return Err(runtime.error.clone().unwrap_or_default());
        }
        if !support::is_port_free(runtime.config.port) {
            runtime.status = SiteStatus::Error;
            runtime.error = Some(format!(
                "Port {} is already in use by another process.",
                runtime.config.port
            ));
            return Err(runtime.error.clone().unwrap_or_default());
        }
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.status = SiteStatus::Starting;
        runtime.started_at = Some(Utc::now().timestamp_millis());
        runtime.error = None;
        let command_line = runtime
            .config
            .start_command
            .replace("{port}", &runtime.config.port.to_string());
        (
            command_line,
            cwd,
            runtime.config.port,
            runtime.generation,
            runtime.config.domain.clone(),
        )
    };

    let mut command = Command::new("/bin/zsh");
    command
        .arg("-lc")
        .arg(&command_line)
        .current_dir(&cwd)
        .env("PORT", port.to_string())
        .env("HOST", "127.0.0.1")
        .env("BROWSER", "none")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("CLICOLOR", "0")
        // Vite 6+ blocks unknown Host headers by default. This hidden env var
        // adds the .test domain without modifying the user's vite.config.
        .env("__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS", &domain)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        command.process_group(0);
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            let message = format!("Could not start dev server: {err}");
            if let Some(runtime) = state.inner.lock().sites.get_mut(id) {
                runtime.status = SiteStatus::Error;
                runtime.error = Some(message.clone());
                runtime.started_at = None;
            }
            state.emit();
            return Err(message);
        }
    };

    let pid = child.id();
    if let Some(stdout) = child.stdout.take() {
        spawn_site_pump(state.clone(), id.to_string(), "stdout", stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_site_pump(state.clone(), id.to_string(), "stderr", stderr);
    }

    let adopted = {
        let mut inner = state.inner.lock();
        match inner.sites.get_mut(id) {
            Some(runtime) if runtime.generation == generation && !state.shutting_down() => {
                runtime.pid = pid;
                runtime.child = Some(child);
                true
            }
            _ => false,
        }
    };
    if !adopted {
        if let Some(pid) = pid {
            support::signal_group(pid, libc::SIGKILL);
        }
        return Err("Site start was cancelled.".into());
    }
    persist_running_pids(state);

    state.push_site_log(id, "system", format!("$ {command_line}"));
    spawn_site_supervisor(state.clone(), id.to_string(), generation, port);
    if let Some(pid) = pid {
        spawn_hmr_detector(state.clone(), id.to_string(), generation, port, pid);
    }
    state.emit();
    let _ = services::apply_caddy(state).await;
    Ok(())
}

/// Stops every running dev server without touching Caddy (used when the proxy
/// itself goes away, e.g. Caddy crashed).
pub fn stop_all(state: &AppState) -> usize {
    let pids: Vec<u32> = {
        let mut inner = state.inner.lock();
        let mut pids = Vec::new();
        let mut stopped_ids = Vec::new();
        for runtime in inner.sites.values_mut() {
            if !matches!(
                runtime.status,
                SiteStatus::Running | SiteStatus::Starting | SiteStatus::Error
            ) {
                continue;
            }
            runtime.generation = runtime.generation.wrapping_add(1);
            if matches!(runtime.status, SiteStatus::Running | SiteStatus::Starting) {
                if let Some(pid) = runtime.pid.take() {
                    pids.push(pid);
                }
                stopped_ids.push(runtime.config.id.clone());
            }
            runtime.status = SiteStatus::Stopped;
            runtime.started_at = None;
            runtime.error = None;
            runtime.hmr_port = None;
            runtime.child.take();
        }
        for id in &stopped_ids {
            if !inner.resume_sites.contains(id) {
                inner.resume_sites.push(id.clone());
            }
        }
        pids
    };
    for pid in &pids {
        support::signal_group(*pid, libc::SIGTERM);
    }
    persist_running_pids(state);
    if !pids.is_empty() {
        crate::tunnel::stop(state);
        state.emit();
    }
    pids.len()
}

pub async fn stop(state: &AppState, id: &str) -> Result<(), String> {
    crate::tunnel::stop_for_site(state, id);
    let pid = {
        let mut inner = state.inner.lock();
        inner.resume_sites.retain(|entry| entry != id);
        let runtime = inner
            .sites
            .get_mut(id)
            .ok_or_else(|| "Site not found.".to_string())?;
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.status = SiteStatus::Stopped;
        runtime.started_at = None;
        runtime.error = None;
        runtime.hmr_port = None;
        runtime.child.take();
        runtime.pid.take()
    };

    if let Some(pid) = pid {
        support::terminate_group(pid).await;
        state.push_site_log(id, "system", "Stopped by Nodevan.");
    }
    persist_running_pids(state);
    state.emit();
    let _ = services::apply_caddy(state).await;
    Ok(())
}

pub async fn restart(state: &AppState, id: &str) -> Result<(), String> {
    stop(state, id).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    start(state, id).await
}

fn spawn_site_pump<R>(state: AppState, id: String, stream: &'static str, reader: R)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let clean = support::strip_ansi(&line);
            state.push_site_log(&id, stream, clean);
        }
    });
}

/// What the Vite dev client served at `/@vite/client` dials for HMR.
#[derive(Debug, PartialEq, Eq)]
enum ViteHmr {
    /// The client reuses the page origin; Caddy already proxies that socket.
    SameOrigin,
    /// The client dials a dedicated HMR port (Vite middleware mode).
    Port(u16),
    /// The dev server did not answer with a Vite client.
    Unknown,
}

fn parse_vite_hmr_port(client: &str) -> ViteHmr {
    let Some(start) = client.find("const hmrPort = ") else {
        return ViteHmr::Unknown;
    };
    let rest = &client[start + "const hmrPort = ".len()..];
    let Some(end) = rest.find(';') else {
        return ViteHmr::Unknown;
    };
    let value = rest[..end].trim();
    if value == "null" {
        return ViteHmr::SameOrigin;
    }
    match value.parse::<u16>() {
        Ok(port) => ViteHmr::Port(port),
        Err(_) => ViteHmr::Unknown,
    }
}

/// Asks the dev server itself which port its HMR client dials. Listener
/// addresses are not enough: Vite middleware mode binds its HMR WebSocket on
/// the wildcard address, where Caddy cannot take the same port, and project
/// APIs also live on extra wildcard ports. The served client is authoritative.
///
/// Caddy exposes HMR on the site's own origin and rewrites the client's port
/// (see `build_caddyfile`), so no extra listener is needed.
fn spawn_hmr_detector(state: AppState, id: String, generation: u64, port: u16, pid: u32) {
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let mut ready_at: Option<Instant> = None;
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let alive = {
                let inner = state.inner.lock();
                inner
                    .sites
                    .get(&id)
                    .map(|runtime| {
                        runtime.generation == generation
                            && matches!(runtime.status, SiteStatus::Running | SiteStatus::Starting)
                    })
                    .unwrap_or(false)
            };
            if !alive {
                return;
            }
            if ready_at.is_none() {
                if support::port_open(port) {
                    ready_at = Some(Instant::now());
                } else if started.elapsed() > Duration::from_secs(60) {
                    return;
                } else {
                    continue;
                }
            }
            let ready_for = ready_at.unwrap_or(started).elapsed();
            let current = state.inner.lock().sites.get(&id).and_then(|r| r.hmr_port);
            let found = support::http_get_local(port, "/@vite/client")
                .as_deref()
                .map(parse_vite_hmr_port)
                .unwrap_or(ViteHmr::Unknown);
            let hmr = match found {
                ViteHmr::SameOrigin => None,
                ViteHmr::Port(hmr) if hmr != port => {
                    let listening = support::group_listening_ports(pid)
                        .iter()
                        .any(|(_, candidate)| *candidate == hmr);
                    if !listening {
                        if ready_for > Duration::from_secs(20) {
                            return;
                        }
                        continue;
                    }
                    Some(hmr)
                }
                // A dedicated port equal to the site port needs no bridge.
                ViteHmr::Port(_) => None,
                _ => {
                    if ready_for > Duration::from_secs(20) {
                        if current.is_some() {
                            if let Some(runtime) = state.inner.lock().sites.get_mut(&id) {
                                runtime.hmr_port = None;
                            }
                            let _ = services::apply_caddy(&state).await;
                            state.emit();
                        }
                        return;
                    }
                    continue;
                }
            };

            if hmr == current {
                return;
            }
            {
                let mut inner = state.inner.lock();
                let Some(runtime) = inner.sites.get_mut(&id) else {
                    return;
                };
                if runtime.generation != generation {
                    return;
                }
                runtime.hmr_port = hmr;
            }
            if let Some(hmr) = hmr {
                state.push_site_log(&id, "system", format!("Live reload bridged on port {hmr}."));
            }
            let _ = services::apply_caddy(&state).await;
            state.emit();
            return;
        }
    });
}

fn spawn_site_supervisor(state: AppState, id: String, generation: u64, port: u16) {
    tokio::spawn(async move {
        let started = Instant::now();
        let mut ready = false;
        loop {
            tokio::time::sleep(if ready {
                Duration::from_secs(1)
            } else {
                Duration::from_millis(250)
            })
            .await;

            let mut terminated = false;
            let mut timed_out = false;
            let mut caddy_dirty = false;
            let mut hmr_cleared = false;
            let mut system_line: Option<String> = None;

            {
                let mut inner = state.inner.lock();
                let Some(runtime) = inner.sites.get_mut(&id) else {
                    return;
                };
                if runtime.generation != generation {
                    return;
                }

                if let Some(child) = runtime.child.as_mut() {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            let code = status
                                .code()
                                .map(|code| code.to_string())
                                .unwrap_or_else(|| "signal".into());
                            runtime.child = None;
                            runtime.pid = None;
                            runtime.started_at = None;
                            runtime.status = if status.success() {
                                SiteStatus::Stopped
                            } else {
                                SiteStatus::Error
                            };
                            hmr_cleared = true;
                            runtime.error = if status.success() {
                                None
                            } else {
                                Some(format!("Dev server exited (code {code})."))
                            };
                            system_line = Some(format!("Process exited with code {code}."));
                            caddy_dirty = true;
                            terminated = true;
                        }
                        Ok(None) => {}
                        Err(err) => {
                            runtime.status = SiteStatus::Error;
                            runtime.error = Some(format!("Could not watch dev server: {err}"));
                            terminated = true;
                        }
                    }
                } else {
                    return;
                }

                if !terminated && !ready && support::port_open(port) {
                    runtime.status = SiteStatus::Running;
                    runtime.error = None;
                    ready = true;
                    caddy_dirty = true;
                } else if !terminated && !ready && started.elapsed() > Duration::from_secs(60) {
                    runtime.status = SiteStatus::Error;
                    runtime.error = Some(format!(
                        "Timed out waiting for port {port}. The dev server did not start listening — check the site logs, or cancel the start."
                    ));
                    runtime.child.take();
                    if let Some(pid) = runtime.pid.take() {
                        support::signal_group(pid, libc::SIGTERM);
                    }
                    runtime.started_at = None;
                    system_line = Some(format!("Timed out waiting for port {port}."));
                    caddy_dirty = true;
                    terminated = true;
                    timed_out = true;
                }
            }

            if hmr_cleared {
                persist_running_pids(&state);
            }
            if let Some(line) = system_line {
                state.push_site_log(&id, "system", line);
            }
            if caddy_dirty {
                state.emit();
                let _ = services::apply_caddy(&state).await;
            }
            if terminated {
                let _ = timed_out;
                return;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Project inspection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
    pub domain: String,
    pub framework: String,
    pub package_manager: String,
    pub start_command: String,
    pub node_version: Option<String>,
    pub has_package_json: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum FrameworkKind {
    Next,
    Nuxt,
    ViteLike,
    Remix,
    Astro,
    Generic,
    PlainNode,
}

pub fn detect_project(dir: &Path) -> ProjectInfo {
    let package = read_package_json(dir);
    let package_manager = detect_package_manager(dir);
    let directory_name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "app".into());

    let (name, framework, kind) = match &package {
        Some(pkg) => {
            let name = pkg
                .get("name")
                .and_then(Value::as_str)
                .map(|value| value.trim_start_matches('@').replace('/', "-"))
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| directory_name.clone());
            let (framework, kind) = detect_framework(pkg);
            (name, framework, kind)
        }
        None => (
            "Node app".to_string(),
            "Node".to_string(),
            FrameworkKind::PlainNode,
        ),
    };

    let has_dev = package
        .as_ref()
        .and_then(|pkg| pkg.get("scripts"))
        .and_then(|scripts| scripts.get("dev"))
        .is_some();
    let has_start = package
        .as_ref()
        .and_then(|pkg| pkg.get("scripts"))
        .and_then(|scripts| scripts.get("start"))
        .is_some();

    let runner = match package_manager.as_str() {
        "pnpm" => "pnpm run",
        "yarn" => "yarn run",
        "bun" => "bun run",
        _ => "npm run",
    };

    let start_command = match kind {
        FrameworkKind::Next if has_dev => format!("{runner} dev -- -p {{port}}"),
        FrameworkKind::Nuxt if has_dev => format!("{runner} dev -- --port {{port}}"),
        FrameworkKind::ViteLike if has_dev => {
            format!("{runner} dev -- --port {{port}} --strictPort")
        }
        FrameworkKind::Remix if has_dev => format!("{runner} dev -- --port {{port}}"),
        FrameworkKind::Astro if has_dev => format!("{runner} dev -- --port {{port}}"),
        FrameworkKind::Generic if has_dev => format!("{runner} dev"),
        FrameworkKind::PlainNode => "node --watch .".to_string(),
        _ if has_start => format!("{runner} start"),
        _ => format!("{runner} dev"),
    };

    let domain = format!("{}.test", support::slugify(&name));

    ProjectInfo {
        name: support::slugify(&name),
        domain,
        framework,
        package_manager,
        start_command,
        node_version: None,
        has_package_json: package.is_some(),
    }
}

pub async fn inspect(dir: &Path) -> Result<ProjectInfo, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a directory.", dir.display()));
    }
    let mut info = detect_project(dir);
    info.node_version = node_version().await;
    Ok(info)
}

async fn node_version() -> Option<String> {
    let output = tokio::time::timeout(
        Duration::from_secs(3),
        Command::new("/bin/zsh")
            .args(["-lc", "node --version"])
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Some(version.trim_start_matches('v').to_string())
}

fn read_package_json(dir: &Path) -> Option<Value> {
    let raw = fs::read_to_string(dir.join("package.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn detect_package_manager(dir: &Path) -> String {
    if dir.join("pnpm-lock.yaml").exists() {
        "pnpm".into()
    } else if dir.join("bun.lock").exists() || dir.join("bun.lockb").exists() {
        "bun".into()
    } else if dir.join("yarn.lock").exists() {
        "yarn".into()
    } else {
        "npm".into()
    }
}

fn has_dep(pkg: &Value, name: &str) -> bool {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .any(|key| {
            pkg.get(key)
                .and_then(Value::as_object)
                .map(|deps| deps.contains_key(name))
                .unwrap_or(false)
        })
}

fn detect_framework(pkg: &Value) -> (String, FrameworkKind) {
    if has_dep(pkg, "next") {
        ("Next.js".into(), FrameworkKind::Next)
    } else if has_dep(pkg, "nuxt") {
        ("Nuxt".into(), FrameworkKind::Nuxt)
    } else if has_dep(pkg, "@sveltejs/kit") {
        ("SvelteKit".into(), FrameworkKind::ViteLike)
    } else if has_dep(pkg, "astro") {
        ("Astro".into(), FrameworkKind::Astro)
    } else if has_dep(pkg, "@remix-run/dev") {
        ("Remix".into(), FrameworkKind::Remix)
    } else if has_dep(pkg, "vite") {
        if has_dep(pkg, "react") {
            ("Vite + React".into(), FrameworkKind::ViteLike)
        } else if has_dep(pkg, "vue") {
            ("Vite + Vue".into(), FrameworkKind::ViteLike)
        } else if has_dep(pkg, "svelte") {
            ("Vite + Svelte".into(), FrameworkKind::ViteLike)
        } else {
            ("Vite".into(), FrameworkKind::ViteLike)
        }
    } else if has_dep(pkg, "express")
        || has_dep(pkg, "fastify")
        || has_dep(pkg, "koa")
        || has_dep(pkg, "hono")
    {
        ("Node server".into(), FrameworkKind::Generic)
    } else {
        ("Node".into(), FrameworkKind::Generic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_vite_hmr_client() {
        // Vite middleware mode: the client dials a dedicated port that may be
        // bound to the wildcard address (Caddy cannot reuse that port).
        assert_eq!(
            parse_vite_hmr_port("const hmrPort = 62343;\nconst socketHost = ..."),
            ViteHmr::Port(62343)
        );
        // Same-origin HMR: Caddy already proxies the page origin's WebSocket.
        assert_eq!(
            parse_vite_hmr_port("const hmrPort = null;\nconst socketHost = ..."),
            ViteHmr::SameOrigin
        );
        assert_eq!(
            parse_vite_hmr_port("<html>not vite</html>"),
            ViteHmr::Unknown
        );
        assert_eq!(parse_vite_hmr_port("const hmrPort = ;"), ViteHmr::Unknown);
    }

    #[test]
    fn share_urls_are_https() {
        let settings = Settings::default();
        assert_eq!(
            expose_url(&settings, true, Some("192.168.1.42")).as_deref(),
            Some("https://192.168.1.42:8090")
        );
        assert_eq!(expose_url(&settings, true, None), None);
        assert_eq!(expose_url(&settings, false, Some("192.168.1.42")), None);
    }

    fn project_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nodevan-test-{name}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detects_vite_react_project() {
        let dir = project_dir("vite");
        fs::write(
            dir.join("package.json"),
            r#"{
                "name": "@acme/store-api",
                "scripts": { "dev": "vite" },
                "devDependencies": { "vite": "^6.0.0", "react": "^19.0.0" }
            }"#,
        )
        .unwrap();
        fs::write(dir.join("pnpm-lock.yaml"), "").unwrap();
        let info = detect_project(&dir);
        assert_eq!(info.framework, "Vite + React");
        assert_eq!(info.package_manager, "pnpm");
        assert_eq!(info.domain, "acme-store-api.test");
        assert!(info.start_command.contains("--port {port}"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn detects_next_project() {
        let dir = project_dir("next");
        fs::write(
            dir.join("package.json"),
            r#"{"name": "web", "scripts": {"dev": "next dev"}, "dependencies": {"next": "15"}}"#,
        )
        .unwrap();
        let info = detect_project(&dir);
        assert_eq!(info.framework, "Next.js");
        assert!(info.start_command.contains("-p {port}"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn falls_back_to_plain_node() {
        let dir = project_dir("plain");
        let info = detect_project(&dir);
        assert_eq!(info.framework, "Node");
        assert_eq!(info.start_command, "node --watch .");
        let _ = fs::remove_dir_all(dir);
    }
}
