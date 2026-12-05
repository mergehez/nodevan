use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::settings::Settings;
use crate::sites::SiteConfig;
use crate::state::AppState;
use crate::support;

const CADDY_ADMIN: &str = "http://127.0.0.1:2019";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceId {
    Caddy,
    Mailpit,
    Mysql,
}

impl ServiceId {
    pub fn all() -> [ServiceId; 3] {
        [ServiceId::Caddy, ServiceId::Mailpit, ServiceId::Mysql]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ServiceId::Caddy => "caddy",
            ServiceId::Mailpit => "mailpit",
            ServiceId::Mysql => "mysql",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "caddy" => Some(ServiceId::Caddy),
            "mailpit" => Some(ServiceId::Mailpit),
            "mysql" => Some(ServiceId::Mysql),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceStatus {
    Stopped,
    Starting,
    Running,
    Error,
}

pub struct ServiceRuntime {
    pub status: ServiceStatus,
    pub child: Option<tokio::process::Child>,
    pub pid: Option<u32>,
    pub detail: Option<String>,
    pub generation: u64,
    pub auto_restarts: u32,
}

impl ServiceRuntime {
    pub fn new() -> Self {
        Self {
            status: ServiceStatus::Stopped,
            child: None,
            pid: None,
            detail: None,
            generation: 0,
            auto_restarts: 0,
        }
    }

    pub fn view(&self, id: ServiceId, installed: bool, settings: &Settings) -> ServiceView {
        let (port, secondary_port) = match id {
            ServiceId::Caddy => (settings.http_port, Some(settings.https_port)),
            ServiceId::Mailpit => (settings.mailpit_smtp_port, Some(settings.mailpit_ui_port)),
            ServiceId::Mysql => (settings.mysql_port, None),
        };
        ServiceView {
            id,
            status: self.status,
            port,
            secondary_port,
            pid: self.pid,
            detail: self.detail.clone(),
            installed,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub id: ServiceId,
    pub status: ServiceStatus,
    pub port: u16,
    pub secondary_port: Option<u16>,
    pub pid: Option<u32>,
    pub detail: Option<String>,
    pub installed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Binaries {
    pub caddy: Option<PathBuf>,
    pub mailpit: Option<PathBuf>,
    pub mysql_server: Option<PathBuf>,
    pub mysql_install: Option<PathBuf>,
    pub editor: Option<support::Editor>,
}

impl Binaries {
    pub fn resolve(app: &tauri::AppHandle, settings: &Settings) -> Self {
        let caddy = support::find_binary(app, &settings.caddy_bin, &["caddy"]);
        let mailpit = support::find_binary(app, &settings.mailpit_bin, &["mailpit"]);
        let mysql_server = support::find_binary(app, &settings.mysql_bin, &["mysqld", "mariadbd"])
            .or_else(|| support::find_dbngin_mysql(&["mysqld", "mariadbd"]));
        let mysql_install = mysql_server
            .as_ref()
            .and_then(|server| find_sibling(server, &["mariadb-install-db", "mysql_install_db"]))
            .or_else(|| support::which("mariadb-install-db"))
            .or_else(|| support::which("mysql_install_db"));
        Self {
            caddy,
            mailpit,
            mysql_server,
            mysql_install,
            editor: support::resolve_editor(settings.editor.as_deref()),
        }
    }

    pub fn has(&self, id: ServiceId) -> bool {
        match id {
            ServiceId::Caddy => self.caddy.is_some(),
            ServiceId::Mailpit => self.mailpit.is_some(),
            ServiceId::Mysql => self.mysql_server.is_some(),
        }
    }

    pub fn get(&self, id: ServiceId) -> Option<&PathBuf> {
        match id {
            ServiceId::Caddy => self.caddy.as_ref(),
            ServiceId::Mailpit => self.mailpit.as_ref(),
            ServiceId::Mysql => self.mysql_server.as_ref(),
        }
    }
}

fn find_sibling(server: &Path, names: &[&str]) -> Option<PathBuf> {
    let dir = server.parent()?;
    for name in names {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// True when a command line belongs to a process Nodevan spawned.
fn is_nodevan_process(command: &str) -> bool {
    command.contains("nodevan-mysql.sock") || command.contains("/Nodevan.app/Contents/MacOS/")
}

/// Kills sidecars left behind by a force-quit or crash of a previous run.
pub fn cleanup_stale_processes(state: &AppState) {
    let settings = state.inner.lock().settings.clone();
    for port in [
        settings.mysql_port,
        settings.mailpit_smtp_port,
        settings.mailpit_ui_port,
        settings.http_port,
        settings.https_port,
    ] {
        let Some((pid, _)) = support::port_owner(port) else {
            continue;
        };
        let Some(command) = support::process_command_line(pid) else {
            continue;
        };
        if is_nodevan_process(&command) {
            support::signal_group(pid, libc::SIGKILL);
        }
    }
}

pub async fn start(state: &AppState, id: ServiceId) -> Result<(), String> {
    start_inner(state, id, true).await
}

async fn start_inner(state: &AppState, id: ServiceId, reset_attempts: bool) -> Result<(), String> {
    if state.shutting_down() {
        return Err("Nodevan is shutting down.".into());
    }
    if let Some(status) = state.service_status(id) {
        if matches!(status, ServiceStatus::Running | ServiceStatus::Starting) {
            return Ok(());
        }
    }

    let generation = {
        let mut inner = state.inner.lock();
        let runtime = inner
            .services
            .get_mut(&id)
            .ok_or_else(|| "Unknown service.".to_string())?;
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.status = ServiceStatus::Starting;
        runtime.detail = None;
        if reset_attempts {
            runtime.auto_restarts = 0;
        }
        runtime.generation
    };
    state.emit();

    if id == ServiceId::Caddy && caddy_admin_ready().await {
        let caddyfile = match state.write_caddyfile() {
            Ok(file) => file,
            Err(err) => {
                fail(state, id, generation, err.clone());
                return Err(err);
            }
        };
        match load_caddyfile(&caddyfile).await {
            Ok(()) => {
                mark_running(
                    state,
                    id,
                    generation,
                    Some("Connected to an existing Caddy instance on :2019".into()),
                );
                state.refresh_env();
                state.emit();
                resume_sites_after_caddy(state);
                return Ok(());
            }
            Err(err) => {
                fail(
                    state,
                    id,
                    generation,
                    format!("Existing Caddy rejected the config: {err}"),
                );
                return Err(err);
            }
        }
    }

    let binary = {
        let inner = state.inner.lock();
        inner.binaries.get(id).cloned()
    };
    let Some(binary) = binary else {
        let message = match id {
            ServiceId::Caddy => {
                "Caddy was not found. Run `npm run fetch:sidecars` or set its path in Settings."
            }
            ServiceId::Mailpit => {
                "Mailpit was not found. Run `npm run fetch:sidecars` or set its path in Settings."
            }
            ServiceId::Mysql => {
                "MySQL was not found. Install it with `brew install mysql`, use DBngin, or set its path in Settings."
            }
        };
        fail(state, id, generation, message.into());
        return Err(message.into());
    };

    let outcome = match id {
        ServiceId::Caddy => start_caddy(state, generation, &binary).await,
        ServiceId::Mailpit => start_mailpit(state, generation, &binary).await,
        ServiceId::Mysql => start_mysql(state, generation, &binary).await,
    };

    if let Err(err) = &outcome {
        fail(state, id, generation, err.clone());
    }
    state.emit();
    outcome
}

pub async fn stop(state: &AppState, id: ServiceId) -> Result<(), String> {
    let pid = {
        let mut inner = state.inner.lock();
        let runtime = inner
            .services
            .get_mut(&id)
            .ok_or_else(|| "Unknown service.".to_string())?;
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.status = ServiceStatus::Stopped;
        runtime.detail = None;
        runtime.auto_restarts = 0;
        runtime.child.take();
        runtime.pid.take()
    };
    if let Some(pid) = pid {
        support::terminate_group(pid).await;
        state.push_service_log(id, "system", "Stopped by Nodevan.");
    }
    state.emit();
    Ok(())
}

pub async fn restart(state: &AppState, id: ServiceId) -> Result<(), String> {
    stop(state, id).await?;
    tokio::time::sleep(Duration::from_millis(350)).await;
    start(state, id).await
}

// ---------------------------------------------------------------------------
// Caddy
// ---------------------------------------------------------------------------

impl AppState {
    pub fn write_caddyfile(&self) -> Result<String, String> {
        let caddyfile = {
            let inner = self.inner.lock();
            let mut running: Vec<&SiteConfig> = inner
                .sites
                .values()
                .filter(|runtime| {
                    matches!(
                        runtime.status,
                        crate::sites::SiteStatus::Running | crate::sites::SiteStatus::Starting
                    )
                })
                .map(|runtime| &runtime.config)
                .collect();
            running.sort_by_key(|site| site.created_at);
            let sites: Vec<SiteConfig> = running.into_iter().cloned().collect();
            let hmr_ports: std::collections::HashMap<String, u16> = inner
                .sites
                .values()
                .filter_map(|runtime| {
                    runtime
                        .hmr_port
                        .map(|port| (runtime.config.id.clone(), port))
                })
                .collect();
            build_caddyfile(
                &inner.settings,
                &sites,
                &self.paths.caddy_storage,
                support::lan_ip().as_deref(),
                &hmr_ports,
            )
        };
        fs::write(&self.paths.caddyfile, &caddyfile)
            .map_err(|err| format!("Could not write Caddyfile: {err}"))?;
        Ok(caddyfile)
    }
}

pub fn build_caddyfile(
    settings: &Settings,
    sites: &[SiteConfig],
    storage: &Path,
    lan_ip: Option<&str>,
    hmr_ports: &std::collections::HashMap<String, u16>,
) -> String {
    let storage = storage
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("\tadmin 127.0.0.1:2019\n");
    out.push_str(&format!("\thttp_port {}\n", settings.http_port));
    out.push_str(&format!("\thttps_port {}\n", settings.https_port));
    out.push_str(&format!("\tstorage file_system \"{storage}\"\n"));
    out.push_str("\tauto_https disable_redirects\n");
    out.push_str("\tskip_install_trust\n");
    out.push_str("\tpki {\n");
    out.push_str("\t\tca local {\n");
    out.push_str("\t\t\tname \"Nodevan Local Development CA\"\n");
    out.push_str("\t\t\troot_cn \"Nodevan Local Development CA\"\n");
    out.push_str("\t\t\tintermediate_cn \"Nodevan Local Development Intermediate CA\"\n");
    out.push_str("\t\t}\n");
    out.push_str("\t}\n");
    out.push_str("}\n");

    // macOS only allows non-root processes to bind ports < 1024 on the
    // wildcard address, so Caddy listens on 0.0.0.0/:: and these routes reject
    // anything that did not come from the loopback interface.
    const LOCAL_GUARD: &str = "\t\t@not_local not remote_ip 127.0.0.1/32 ::1/128\n\t\trespond @not_local \"Nodevan: local access only\" 403\n";

    // Listeners started with the default `localhost` host bind `[::1]` only
    // (Node 17+ prefers IPv6), while others bind `127.0.0.1` or the wildcard.
    // `localhost` makes Caddy dial both families instead of hard-coding one.
    for site in sites {
        let hmr = site_hmr_port(site, hmr_ports);
        out.push_str(&format!(
            "\nhttps://{} {{\n\ttls internal\n\troute {{\n{}",
            site.domain, LOCAL_GUARD
        ));
        if let Some(hmr) = hmr {
            push_hmr_routes(&mut out, hmr);
        }
        out.push_str(&format!(
            "\t\treverse_proxy localhost:{}\n\t}}\n}}\n",
            site.port
        ));
        let redirect = if settings.https_port == 443 {
            format!("https://{}{{uri}}", site.domain)
        } else {
            format!("https://{}:{}{{uri}}", site.domain, settings.https_port)
        };
        out.push_str(&format!(
            "\nhttp://{} {{\n\troute {{\n{}\t\tredir {} permanent\n\t}}\n}}\n",
            site.domain, LOCAL_GUARD, redirect
        ));
    }

    // LAN sharing for phone testing: HTTPS with Caddy's internal CA so the
    // page is a secure context, and no loopback guard. Only one site at a time.
    if let (Some(site), Some(ip)) = (sites.iter().find(|site| site.exposed), lan_ip) {
        let hmr = site_hmr_port(site, hmr_ports);
        out.push_str(&format!(
            "\nhttps://{ip}:{} {{\n\tbind {ip}\n\ttls internal\n\troute {{\n",
            settings.expose_port
        ));
        if let Some(hmr) = hmr {
            push_hmr_routes(&mut out, hmr);
        }
        out.push_str(&format!(
            "\t\treverse_proxy localhost:{}\n\t}}\n}}\n",
            site.port
        ));
    }
    out
}

/// The dev server's dedicated HMR port, or `None` when the client already uses
/// the page origin.
fn site_hmr_port(
    site: &SiteConfig,
    hmr_ports: &std::collections::HashMap<String, u16>,
) -> Option<u16> {
    hmr_ports
        .get(&site.id)
        .copied()
        .filter(|hmr| *hmr != site.port)
}

/// Bridges Vite's HMR WebSocket through the site's own origin.
///
/// Vite middleware mode binds its HMR server to the wildcard address, so Caddy
/// cannot take that port. Instead the client is replaced by a tiny shim that
/// dials the page origin, and Caddy routes the WebSocket protocols Vite uses to
/// the HMR port. Works on `.test` domains and on the LAN expose listener.
fn push_hmr_routes(out: &mut String, hmr: u16) {
    out.push_str(&format!(
        "\t\t@nodevan_hmr header_regexp nodevan_hmr Sec-WebSocket-Protocol ^vite-(hmr|ping)$\n\
\t\treverse_proxy @nodevan_hmr localhost:{hmr}\n\
\t\t@nodevan_vite_client {{\n\
\t\t\tpath_regexp nodevan_vite_client ^(.*/)?@vite/client$\n\
\t\t\tnot {{\n\
\t\t\t\tquery nodevan=direct\n\
\t\t\t}}\n\
\t\t}}\n\
\t\theader @nodevan_vite_client {{\n\
\t\t\tContent-Type \"text/javascript\"\n\
\t\t\tCache-Control \"no-cache\"\n\
\t\t}}\n\
\t\trespond @nodevan_vite_client <<NODEVAN_HMR\n\
{}\
NODEVAN_HMR\n",
        hmr_shim(hmr)
    ));
}

/// Replaces the Vite HMR client with a shim that keeps the WebSocket on the
/// page's origin. The real client is fetched by appending `nodevan=direct`,
/// which Caddy proxies to the dev server instead of serving this shim again.
fn hmr_shim(hmr: u16) -> String {
    const SHIM: &str = r#"const NativeWebSocket = window.WebSocket;
const wsOrigin = (location.protocol === "https:" ? "wss://" : "ws://") + location.host;
const dial = ":__HMR__";
window.WebSocket = class NodevanWebSocket extends NativeWebSocket {
  constructor(url, protocols) {
    if (typeof url === "string" && url.indexOf(dial) !== -1) {
      url = url.replace(/^wss?:\/\/[^/]+/, wsOrigin);
    }
    super(url, protocols);
  }
};
const direct = new URL(import.meta.url);
direct.searchParams.set("nodevan", "direct");
const real = await import(direct.href);
// Vite's transformed modules import these helpers by name; the shim must keep
// exposing the same surface as the client it replaces.
export const ErrorOverlay = real.ErrorOverlay;
export const createHotContext = real.createHotContext;
export const injectQuery = real.injectQuery;
export const removeStyle = real.removeStyle;
export const updateStyle = real.updateStyle;
export const inject = real.inject;
"#;
    SHIM.replace("__HMR__", &hmr.to_string())
}

fn caddy_port_error(label: &str, port: u16) -> Option<String> {
    match support::port_problem(port, true) {
        None => None,
        Some(support::PortProblem::PermissionDenied) => Some(format!(
            "{label} port {port} could not be bound (permission denied). Choose a port above 1024 in Settings."
        )),
        Some(support::PortProblem::InUse) => {
            Some(format!("{label} port {port} is already in use."))
        }
    }
}

async fn start_caddy(state: &AppState, generation: u64, binary: &Path) -> Result<(), String> {
    let (http_port, https_port) = {
        let inner = state.inner.lock();
        (inner.settings.http_port, inner.settings.https_port)
    };

    if let Some(error) = caddy_port_error("HTTP", http_port) {
        return Err(error);
    }
    if let Some(error) = caddy_port_error("HTTPS", https_port) {
        return Err(error);
    }

    state.write_caddyfile()?;

    let mut command = Command::new(binary);
    command
        .arg("run")
        .arg("--config")
        .arg(&state.paths.caddyfile)
        .arg("--adapter")
        .arg("caddyfile")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(home) = std::env::var_os("HOME") {
        command.env("HOME", home);
    }
    #[cfg(unix)]
    {
        command.process_group(0);
    }

    let mut child = command
        .spawn()
        .map_err(|err| format!("Could not start Caddy: {err}"))?;
    let pid = child.id();
    if let Some(stdout) = child.stdout.take() {
        spawn_service_pump(state.clone(), ServiceId::Caddy, "stdout", stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_service_pump(state.clone(), ServiceId::Caddy, "stderr", stderr);
    }
    adopt_child(state, ServiceId::Caddy, generation, child, pid)?;
    state.push_service_log(
        ServiceId::Caddy,
        "system",
        format!("$ caddy run --config {}", state.paths.caddyfile.display()),
    );
    spawn_supervisor(
        state.clone(),
        ServiceId::Caddy,
        generation,
        Readiness::Caddy,
        Duration::from_secs(15),
    );
    Ok(())
}

pub async fn apply_caddy(state: &AppState) -> Result<(), String> {
    let caddyfile = state.write_caddyfile()?;
    if state.service_status(ServiceId::Caddy) != Some(ServiceStatus::Running) {
        return Ok(());
    }
    match load_caddyfile(&caddyfile).await {
        Ok(()) => Ok(()),
        Err(err) => {
            if let Some(runtime) = state.inner.lock().services.get_mut(&ServiceId::Caddy) {
                runtime.detail = Some(format!("Last reload failed: {err}"));
            }
            state.push_service_log(
                ServiceId::Caddy,
                "stderr",
                format!("Config reload failed: {err}"),
            );
            state.emit();
            Err(err)
        }
    }
}

pub async fn caddy_admin_ready() -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(800))
        .build()
    else {
        return false;
    };
    client
        .get(format!("{CADDY_ADMIN}/config/"))
        .send()
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false)
}

async fn load_caddyfile(caddyfile: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|err| format!("Could not create Caddy client: {err}"))?;
    let response = client
        .post(format!("{CADDY_ADMIN}/load"))
        .header("Content-Type", "text/caddyfile")
        .body(caddyfile.to_string())
        .send()
        .await
        .map_err(|err| format!("Caddy is not responding on :2019 ({err})."))?;
    if response.status().is_success() {
        Ok(())
    } else {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let body = body.trim().replace('\n', " ");
        let short: String = body.chars().take(400).collect();
        Err(format!("Caddy rejected the config ({status}): {short}"))
    }
}

// ---------------------------------------------------------------------------
// Mailpit
// ---------------------------------------------------------------------------

async fn start_mailpit(state: &AppState, generation: u64, binary: &Path) -> Result<(), String> {
    let (smtp_port, ui_port) = {
        let inner = state.inner.lock();
        (
            inner.settings.mailpit_smtp_port,
            inner.settings.mailpit_ui_port,
        )
    };
    if !support::is_port_free(smtp_port) {
        return Err(format!("Mailpit SMTP port {smtp_port} is already in use."));
    }
    if !support::is_port_free(ui_port) {
        return Err(format!("Mailpit UI port {ui_port} is already in use."));
    }
    let database = state.paths.mailpit_dir.join("mailpit.db");

    let mut command = Command::new(binary);
    command
        .arg("--smtp")
        .arg(format!("127.0.0.1:{smtp_port}"))
        .arg("--listen")
        .arg(format!("127.0.0.1:{ui_port}"))
        .arg("--database")
        .arg(&database)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        command.process_group(0);
    }

    let mut child = command
        .spawn()
        .map_err(|err| format!("Could not start Mailpit: {err}"))?;
    let pid = child.id();
    if let Some(stdout) = child.stdout.take() {
        spawn_service_pump(state.clone(), ServiceId::Mailpit, "stdout", stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_service_pump(state.clone(), ServiceId::Mailpit, "stderr", stderr);
    }
    adopt_child(state, ServiceId::Mailpit, generation, child, pid)?;
    state.push_service_log(
        ServiceId::Mailpit,
        "system",
        format!("$ mailpit --smtp 127.0.0.1:{smtp_port} --listen 127.0.0.1:{ui_port}"),
    );
    spawn_supervisor(
        state.clone(),
        ServiceId::Mailpit,
        generation,
        Readiness::Port(ui_port),
        Duration::from_secs(10),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// MySQL / MariaDB
// ---------------------------------------------------------------------------

async fn start_mysql(state: &AppState, generation: u64, binary: &Path) -> Result<(), String> {
    let (port, install_binary, sql_data_dir, custom_data_dir) = {
        let inner = state.inner.lock();
        let custom = inner
            .settings
            .mysql_data_dir
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| PathBuf::from(support::shellexpand(value)));
        let data_dir = custom
            .clone()
            .unwrap_or_else(|| state.paths.mysql_data.clone());
        (
            inner.settings.mysql_port,
            inner.binaries.mysql_install.clone(),
            data_dir,
            custom,
        )
    };
    let data_dir = sql_data_dir;
    if !support::is_port_free(port) {
        // An orphaned mysqld from this app can still hold the port; reclaim it.
        if let Some((pid, _)) = support::port_owner(port) {
            let ours = support::process_command_line(pid)
                .map(|command| is_nodevan_process(&command))
                .unwrap_or(false);
            if ours {
                support::signal_pid(pid, libc::SIGTERM);
                for _ in 0..50 {
                    if support::is_port_free(port) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                if !support::is_port_free(port) {
                    support::signal_pid(pid, libc::SIGKILL);
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
        }
    }
    if !support::is_port_free(port) {
        if support::dbngin_mysql_running() {
            return Err(format!(
                "Port {port} is already used by DBngin's MySQL. Stop it in DBngin or choose another port in Settings."
            ));
        }
        return Err(format!("MySQL port {port} is already in use."));
    }
    if !data_dir.join("mysql").exists() {
        if custom_data_dir.is_some() {
            return Err(format!(
                "{} is not a MySQL data folder. Pick the folder that contains a `mysql` directory, or clear the data folder in Settings.",
                data_dir.display()
            ));
        }
        initialize_mysql(state, binary, install_binary.as_deref(), &data_dir).await?;
    }

    let init_file = data_dir.join("nodevan-init.sql");
    ensure_mysql_init_file(&init_file)?;
    let is_mariadb = binary
        .file_name()
        .map(|name| name.to_string_lossy().starts_with("mariadb"))
        .unwrap_or(false);

    let mut command = Command::new(binary);
    command
        .arg(format!("--datadir={}", data_dir.display()))
        .arg(format!("--port={port}"))
        .arg(format!("--socket={}", state.paths.mysql_socket.display()))
        .arg(format!(
            "--pid-file={}",
            data_dir.join("mysqld.pid").display()
        ))
        .arg("--bind-address=127.0.0.1")
        .arg("--skip-name-resolve")
        .arg(format!("--init-file={}", init_file.display()))
        .current_dir(&data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !is_mariadb {
        // Avoid the X plugin's extra 33060 listener conflicting with DBngin.
        command.arg("--mysqlx=0");
    }
    add_mysql_basedir(&mut command, binary);
    #[cfg(unix)]
    {
        command.process_group(0);
    }

    let mut child = command
        .spawn()
        .map_err(|err| format!("Could not start MySQL: {err}"))?;
    let pid = child.id();
    if let Some(stdout) = child.stdout.take() {
        spawn_service_pump(state.clone(), ServiceId::Mysql, "stdout", stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_service_pump(state.clone(), ServiceId::Mysql, "stderr", stderr);
    }
    adopt_child(state, ServiceId::Mysql, generation, child, pid)?;
    state.push_service_log(
        ServiceId::Mysql,
        "system",
        format!("$ {} --port {port}", binary.display()),
    );
    spawn_supervisor(
        state.clone(),
        ServiceId::Mysql,
        generation,
        Readiness::Port(port),
        Duration::from_secs(30),
    );
    Ok(())
}

async fn initialize_mysql(
    state: &AppState,
    server: &Path,
    install_binary: Option<&Path>,
    data_dir: &Path,
) -> Result<(), String> {
    fs::create_dir_all(data_dir)
        .map_err(|err| format!("Could not create MySQL data directory: {err}"))?;

    let is_mariadb = server
        .file_name()
        .map(|name| name.to_string_lossy().starts_with("mariadb"))
        .unwrap_or(false);

    let (program, args) = if is_mariadb {
        let installer = install_binary.ok_or_else(|| {
            "mariadb-install-db was not found next to the MariaDB server. Reinstall MariaDB or set the binary path in Settings."
                .to_string()
        })?;
        let mut args = vec![
            format!("--datadir={}", data_dir.display()),
            "--auth-root-authentication-method=normal".to_string(),
            "--skip-test-db".to_string(),
        ];
        if let Some(basedir) = server.parent().and_then(|bin| bin.parent()) {
            args.push(format!("--basedir={}", basedir.display()));
        }
        (installer.to_path_buf(), args)
    } else {
        let mut args = vec![
            "--initialize-insecure".to_string(),
            format!("--datadir={}", data_dir.display()),
        ];
        args.extend(mysql_basedir_args(server));
        (server.to_path_buf(), args)
    };

    state.push_service_log(
        ServiceId::Mysql,
        "system",
        format!("Initializing database in {}", data_dir.display()),
    );

    let mut command = Command::new(&program);
    command
        .args(&args)
        .env("PATH", mysql_path(server))
        .stdin(Stdio::null());
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    let output = tokio::time::timeout(Duration::from_secs(120), command.output())
        .await
        .map_err(|_| "Database initialization timed out after 120s.".to_string())?
        .map_err(|err| format!("Could not initialize MySQL: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail: String = format!("{stdout}\n{stderr}")
            .lines()
            .filter(|line| !line.trim().is_empty())
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(format!(
            "MySQL initialization failed ({}): {detail}",
            output.status
        ));
    }
    state.push_service_log(ServiceId::Mysql, "system", "Database initialized.");
    Ok(())
}

const MYSQL_INIT_SQL: &str = "CREATE USER IF NOT EXISTS 'root'@'%' IDENTIFIED BY '';\n\
GRANT ALL PRIVILEGES ON *.* TO 'root'@'%' WITH GRANT OPTION;\n\
FLUSH PRIVILEGES;\n";

fn ensure_mysql_init_file(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, MYSQL_INIT_SQL).map_err(|err| format!("Could not write MySQL init file: {err}"))
}

fn mysql_basedir_args(server: &Path) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(basedir) = server.parent().and_then(|bin| bin.parent()) {
        args.push(format!("--basedir={}", basedir.display()));
        let plugin = basedir.join("lib").join("plugin");
        if plugin.is_dir() {
            args.push(format!("--plugin-dir={}", plugin.display()));
        }
    }
    args
}
fn add_mysql_basedir(command: &mut Command, server: &Path) {
    for arg in mysql_basedir_args(server) {
        command.arg(arg);
    }
}

fn mysql_path(server: &Path) -> String {
    let mut parts = Vec::new();
    if let Some(dir) = server.parent() {
        parts.push(dir.display().to_string());
    }
    parts.push("/opt/homebrew/bin".into());
    parts.push("/usr/local/bin".into());
    parts.push("/usr/bin".into());
    parts.push("/bin".into());
    parts.push("/usr/sbin".into());
    parts.push("/sbin".into());
    parts.join(":")
}

// ---------------------------------------------------------------------------
// Shared process plumbing
// ---------------------------------------------------------------------------

enum Readiness {
    Port(u16),
    Caddy,
}

fn adopt_child(
    state: &AppState,
    id: ServiceId,
    generation: u64,
    child: tokio::process::Child,
    pid: Option<u32>,
) -> Result<(), String> {
    if state.shutting_down() {
        if let Some(pid) = pid {
            support::signal_group(pid, libc::SIGTERM);
        }
        return Err("Nodevan is shutting down.".into());
    }
    let mut inner = state.inner.lock();
    let Some(runtime) = inner.services.get_mut(&id) else {
        return Err("Unknown service.".into());
    };
    if runtime.generation != generation {
        drop(inner);
        if let Some(pid) = pid {
            support::signal_group(pid, libc::SIGTERM);
        }
        return Err("Service start was cancelled.".into());
    }
    runtime.pid = pid;
    runtime.child = Some(child);
    Ok(())
}

fn spawn_service_pump<R>(state: AppState, id: ServiceId, stream: &'static str, reader: R)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let clean = support::strip_ansi(&line);
            state.push_service_log(id, stream, clean);
        }
    });
}

#[cfg(unix)]
fn exit_signal(status: &std::process::ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
fn exit_signal(_: &std::process::ExitStatus) -> Option<i32> {
    None
}

const AUTO_RESTART_LIMIT: u32 = 3;

/// Mailpit and MySQL recover from unexpected exits; Caddy has its own path.
fn auto_restartable(id: ServiceId) -> bool {
    matches!(id, ServiceId::Mailpit | ServiceId::Mysql)
}

fn should_auto_restart(id: ServiceId, ready: bool, attempts: u32) -> bool {
    ready && auto_restartable(id) && attempts <= AUTO_RESTART_LIMIT
}

/// Clear, user-facing text for a service that exited (never a stray log line).
fn exit_message(success: bool, code: Option<i32>, signal: Option<i32>) -> String {
    if success {
        return "Stopped.".to_string();
    }
    if let Some(signal) = signal {
        return format!("Stopped by signal {signal}.");
    }
    match code {
        Some(code) => format!("Exited with code {code}."),
        None => "Stopped unexpectedly.".to_string(),
    }
}

/// Restarts dev servers that were stopped when Caddy went away.
fn resume_sites_after_caddy(state: &AppState) {
    let state = state.clone();
    tauri::async_runtime::spawn(async move {
        let ids = {
            let mut inner = state.inner.lock();
            std::mem::take(&mut inner.resume_sites)
        };
        for id in ids {
            if let Err(err) = crate::sites::start(&state, &id).await {
                state.notice("warn", format!("Could not restart a dev server: {err}"));
            }
        }
    });
}

fn spawn_supervisor(
    state: AppState,
    id: ServiceId,
    generation: u64,
    readiness: Readiness,
    timeout: Duration,
) {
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

            let exit = {
                let mut inner = state.inner.lock();
                let Some(runtime) = inner.services.get_mut(&id) else {
                    return;
                };
                if runtime.generation != generation {
                    return;
                }
                let status = runtime
                    .child
                    .as_mut()
                    .and_then(|child| child.try_wait().ok())
                    .flatten();
                if status.is_some() {
                    runtime.child.take();
                    runtime.pid.take();
                }
                status
            };

            if let Some(status) = exit {
                let code = status.code();
                let signal = exit_signal(&status);
                let detail = exit_message(status.success(), code, signal);
                if let Some(runtime) = state.inner.lock().services.get_mut(&id) {
                    if runtime.generation == generation {
                        runtime.status = if status.success() {
                            ServiceStatus::Stopped
                        } else {
                            ServiceStatus::Error
                        };
                        runtime.detail = Some(detail.clone());
                    }
                }
                let attempt = if ready && auto_restartable(id) {
                    let mut inner = state.inner.lock();
                    match inner.services.get_mut(&id) {
                        Some(runtime) if runtime.generation == generation => {
                            runtime.auto_restarts += 1;
                            runtime.auto_restarts
                        }
                        _ => 0,
                    }
                } else {
                    0
                };
                state.push_service_log(id, "system", format!("Process exited: {detail}"));
                if id == ServiceId::Caddy {
                    // Without the proxy the sites are unreachable; stop their
                    // dev servers instead of leaving orphan processes behind.
                    let stopped = crate::sites::stop_all(&state);
                    if stopped > 0 {
                        state.notice(
                            "warn",
                            format!("Caddy stopped; {stopped} dev server(s) stopped too."),
                        );
                    }
                } else if attempt > 0 {
                    if should_auto_restart(id, ready, attempt) {
                        state.notice(
                            "warn",
                            format!("{} exited; restarting automatically (attempt {attempt}/{AUTO_RESTART_LIMIT}).", id.as_str()),
                        );
                        let state = state.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_secs(u64::from(attempt))).await;
                            if state.shutting_down() {
                                return;
                            }
                            if let Err(err) = start_inner(&state, id, false).await {
                                state.notice(
                                    "error",
                                    format!("{} could not restart: {err}", id.as_str()),
                                );
                            }
                        });
                    } else {
                        state.notice(
                            "error",
                            format!(
                                "{} keeps exiting; start it manually once the cause is fixed.",
                                id.as_str()
                            ),
                        );
                    }
                }
                state.emit();
                return;
            }

            if !ready {
                let is_ready = match readiness {
                    Readiness::Port(port) => support::port_open(port),
                    Readiness::Caddy => caddy_admin_ready().await,
                };
                if is_ready {
                    ready = true;
                    mark_running(&state, id, generation, None);
                    if id == ServiceId::Caddy {
                        let caddyfile = state.write_caddyfile().unwrap_or_default();
                        if let Err(err) = load_caddyfile(&caddyfile).await {
                            if let Some(runtime) =
                                state.inner.lock().services.get_mut(&ServiceId::Caddy)
                            {
                                runtime.detail = Some(format!("Config reload failed: {err}"));
                            }
                            state.push_service_log(
                                ServiceId::Caddy,
                                "stderr",
                                format!("Config reload failed: {err}"),
                            );
                            state.emit();
                        }
                        state.refresh_env();
                    }
                    state.emit();
                    if id == ServiceId::Caddy {
                        resume_sites_after_caddy(&state);
                    }
                } else if started.elapsed() > timeout {
                    let last = state.last_service_line(id);
                    let message = match last {
                        Some(line) if !line.trim().is_empty() => {
                            format!("Service did not become ready: {line}")
                        }
                        _ => "Service did not become ready in time.".to_string(),
                    };
                    let pid = {
                        let mut inner = state.inner.lock();
                        let Some(runtime) = inner.services.get_mut(&id) else {
                            return;
                        };
                        if runtime.generation != generation {
                            return;
                        }
                        runtime.child.take();
                        runtime.pid.take()
                    };
                    if let Some(pid) = pid {
                        support::signal_group(pid, libc::SIGTERM);
                    }
                    fail(&state, id, generation, message);
                    return;
                }
            }
        }
    });
}

fn mark_running(state: &AppState, id: ServiceId, generation: u64, detail: Option<String>) {
    if let Some(runtime) = state.inner.lock().services.get_mut(&id) {
        if runtime.generation == generation {
            runtime.status = ServiceStatus::Running;
            runtime.detail = detail;
        }
    }
}

fn fail(state: &AppState, id: ServiceId, generation: u64, message: String) {
    {
        let mut inner = state.inner.lock();
        if let Some(runtime) = inner.services.get_mut(&id) {
            if runtime.generation == generation {
                runtime.status = ServiceStatus::Error;
                runtime.detail = Some(message.clone());
                runtime.child.take();
                runtime.pid.take();
            }
        }
    }
    state.push_service_log(id, "stderr", message);
    state.emit();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mailpit_and_mysql_auto_restart() {
        assert!(should_auto_restart(ServiceId::Mailpit, true, 1));
        assert!(should_auto_restart(ServiceId::Mysql, true, 3));
        assert!(!should_auto_restart(ServiceId::Mysql, true, 4));
        assert!(!should_auto_restart(ServiceId::Mailpit, false, 1));
        assert!(!should_auto_restart(ServiceId::Caddy, true, 1));
    }

    #[test]
    fn recognizes_its_own_sidecars() {
        assert!(is_nodevan_process(
            "/Users/x/Nodevan.app/Contents/MacOS/mailpit --smtp 127.0.0.1:1025"
        ));
        assert!(is_nodevan_process(
            "/Users/Shared/DBngin/mysql/8.0.33/bin/mysqld --socket=/tmp/nodevan-mysql.sock --port=3306"
        ));
        assert!(!is_nodevan_process(
            "/Users/Shared/DBngin/mysql/8.0.33/bin/mysqld --datadir=/Users/Shared/DBngin/data"
        ));
    }

    #[test]
    fn describes_service_exits() {
        assert_eq!(exit_message(true, Some(0), None), "Stopped.");
        assert_eq!(exit_message(false, None, Some(15)), "Stopped by signal 15.");
        assert_eq!(exit_message(false, Some(1), None), "Exited with code 1.");
        assert_eq!(exit_message(false, None, None), "Stopped unexpectedly.");
    }

    #[test]
    fn caddyfile_contains_routes_and_redirects() {
        let settings = Settings {
            http_port: 8080,
            https_port: 8443,
            ..Settings::default()
        };
        let site = SiteConfig {
            id: "1".into(),
            name: "api".into(),
            domain: "api.test".into(),
            path: "/tmp/api".into(),
            start_command: "npm run dev".into(),
            port: 4101,
            framework: "Vite".into(),
            node_version: Some("20".into()),
            exposed: false,
            created_at: 1,
        };
        let file = build_caddyfile(
            &settings,
            &[site],
            Path::new("/tmp/caddy storage"),
            Some("192.168.1.42"),
            &hmr_ports(),
        );
        assert!(file.contains("https://api.test"));
        assert!(file.contains("reverse_proxy localhost:4101"));
        assert!(file.contains("https://api.test:8443{uri}"));
        assert!(file.contains("storage file_system \"/tmp/caddy storage\""));
        assert!(file.contains("skip_install_trust"));
        assert!(file.contains("@not_local not remote_ip 127.0.0.1/32 ::1/128"));
        assert!(file.contains("route {"));
        assert!(file.contains("tls internal"));
    }

    fn hmr_ports() -> std::collections::HashMap<String, u16> {
        std::collections::HashMap::new()
    }

    fn vite_site(exposed: bool) -> SiteConfig {
        SiteConfig {
            id: "1".into(),
            name: "api".into(),
            domain: "api.test".into(),
            path: "/tmp/api".into(),
            start_command: "npm run dev".into(),
            port: 4101,
            framework: "Vite".into(),
            node_version: None,
            exposed,
            created_at: 1,
        }
    }

    fn hmr_on(port: u16) -> std::collections::HashMap<String, u16> {
        let mut ports = std::collections::HashMap::new();
        ports.insert("1".to_string(), port);
        ports
    }

    #[test]
    fn caddyfile_bridges_hmr_through_the_site_origin() {
        let settings = Settings::default();
        let file = build_caddyfile(
            &settings,
            &[vite_site(false)],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_on(24678),
        );
        // HMR no longer needs a Caddy listener on the dev server's port: Vite
        // binds that on the wildcard address, so Caddy could not take it.
        assert!(!file.contains("https://api.test:24678"));
        // The page keeps one origin; Caddy routes Vite's WebSocket protocols.
        assert!(file.contains("header_regexp nodevan_hmr Sec-WebSocket-Protocol ^vite-(hmr|ping)$"));
        assert!(file.contains("reverse_proxy @nodevan_hmr localhost:24678"));
        // The client is swapped for a shim that dials the page origin, and the
        // real client stays reachable through the `nodevan=direct` marker.
        assert!(file.contains("respond @nodevan_vite_client <<NODEVAN_HMR"));
        assert!(file.contains("path_regexp nodevan_vite_client ^(.*/)?@vite/client$"));
        assert!(file.contains("query nodevan=direct"));
        assert!(file.contains("const dial = \":24678\";"));
        assert!(file.contains("direct.searchParams.set(\"nodevan\", \"direct\");"));
        // The shim must keep exposing the client's named exports, otherwise
        // every Vite-transformed module fails on `createHotContext`.
        assert!(file.contains("export const createHotContext = real.createHotContext;"));
        assert!(file.contains("export const updateStyle = real.updateStyle;"));
        assert!(file.contains("Cache-Control \"no-cache\""));
    }

    #[test]
    fn caddyfile_leaves_same_origin_hmr_alone() {
        let settings = Settings::default();
        let file = build_caddyfile(
            &settings,
            &[vite_site(false)],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_on(4101),
        );
        assert!(!file.contains("@nodevan_hmr"));
        assert!(!file.contains("@nodevan_vite_client"));
        assert!(file.contains("reverse_proxy localhost:4101"));
    }

    #[test]
    fn caddyfile_bridges_hmr_on_the_expose_listener() {
        let settings = Settings::default();
        let file = build_caddyfile(
            &settings,
            &[vite_site(true)],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_on(24678),
        );
        let block = file
            .split("\nhttps://192.168.1.42:8090 {")
            .nth(1)
            .expect("expose listener");
        assert!(block.contains("reverse_proxy @nodevan_hmr localhost:24678"));
        assert!(block.contains("respond @nodevan_vite_client <<NODEVAN_HMR"));
    }

    #[test]
    fn caddyfile_exposes_a_site_without_the_loopback_guard() {
        let settings = Settings::default();
        let site = SiteConfig {
            id: "1".into(),
            name: "api".into(),
            domain: "api.test".into(),
            path: "/tmp/api".into(),
            start_command: "npm run dev".into(),
            port: 4101,
            framework: "Vite".into(),
            node_version: None,
            exposed: true,
            created_at: 1,
        };
        let file = build_caddyfile(
            &settings,
            &[site],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_ports(),
        );
        let block = file
            .split("\nhttps://192.168.1.42:8090 {")
            .nth(1)
            .expect("expose listener");
        assert!(block.contains("tls internal"));
        assert!(block.contains("bind 192.168.1.42"));
        assert!(block.contains("reverse_proxy localhost:4101"));
        assert!(!block.contains("@not_local"));
    }

    #[test]
    fn caddyfile_skips_the_expose_listener_when_nothing_is_exposed() {
        let settings = Settings::default();
        let site = SiteConfig {
            id: "1".into(),
            name: "api".into(),
            domain: "api.test".into(),
            path: "/tmp/api".into(),
            start_command: "npm run dev".into(),
            port: 4101,
            framework: "Vite".into(),
            node_version: None,
            exposed: false,
            created_at: 1,
        };
        let file = build_caddyfile(
            &settings,
            &[site],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_ports(),
        );
        assert!(!file.contains(":8090 {"));
        assert!(!file.contains("reverse_proxy localhost:4101\n}\n"));
    }

    #[test]
    fn caddyfile_needs_a_lan_address_to_expose() {
        let settings = Settings::default();
        let site = SiteConfig {
            id: "1".into(),
            name: "api".into(),
            domain: "api.test".into(),
            path: "/tmp/api".into(),
            start_command: "npm run dev".into(),
            port: 4101,
            framework: "Vite".into(),
            node_version: None,
            exposed: true,
            created_at: 1,
        };
        let file = build_caddyfile(
            &settings,
            &[site],
            Path::new("/tmp/caddy"),
            None,
            &hmr_ports(),
        );
        assert!(!file.contains(":8090 {"));
    }

    #[test]
    fn caddyfile_emits_only_one_expose_listener() {
        let settings = Settings::default();
        let site = |id: &str, domain: &str, port: u16| SiteConfig {
            id: id.into(),
            name: id.into(),
            domain: domain.into(),
            path: format!("/tmp/{id}"),
            start_command: "npm run dev".into(),
            port,
            framework: "Vite".into(),
            node_version: None,
            exposed: true,
            created_at: 1,
        };
        let file = build_caddyfile(
            &settings,
            &[site("1", "a.test", 4101), site("2", "b.test", 4102)],
            Path::new("/tmp/caddy"),
            Some("192.168.1.42"),
            &hmr_ports(),
        );
        assert_eq!(file.matches("\nhttps://192.168.1.42:8090 {").count(), 1);
    }

    #[test]
    fn caddyfile_without_sites_is_valid_globals_only() {
        let file = build_caddyfile(
            &Settings::default(),
            &[],
            Path::new("/tmp/caddy"),
            None,
            &hmr_ports(),
        );
        assert!(file.starts_with("{\n"));
        assert!(file.contains("admin 127.0.0.1:2019"));
        assert!(!file.contains("reverse_proxy"));
    }
}
