use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

use crate::dns;
use crate::services::{self, ServiceId};
use crate::settings::Settings;
use crate::sites::{self, ProjectInfo};
use crate::state::{AppState, AppView};
use crate::support;

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> AppView {
    state.view()
}

#[tauri::command]
pub async fn refresh_onboarding(state: State<'_, AppState>) -> Result<AppView, String> {
    state.refresh_env();
    state.emit();
    Ok(state.view())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSiteInput {
    pub name: Option<String>,
    pub domain: Option<String>,
    pub path: String,
    pub start_command: Option<String>,
    pub port: Option<u16>,
    #[serde(default)]
    pub auto_start: bool,
}

#[tauri::command]
pub async fn add_site(state: State<'_, AppState>, input: AddSiteInput) -> Result<AppView, String> {
    sites::create(
        &state,
        input.name,
        input.domain,
        input.path,
        input.start_command,
        input.port,
        input.auto_start,
    )
    .await?;
    state.emit();
    Ok(state.view())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSiteInput {
    pub id: String,
    pub name: Option<String>,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub start_command: Option<String>,
    pub port: Option<u16>,
}

#[tauri::command]
pub async fn update_site(
    state: State<'_, AppState>,
    input: UpdateSiteInput,
) -> Result<AppView, String> {
    sites::update_site(
        &state,
        &input.id,
        input.name,
        input.domain,
        input.path,
        input.start_command,
        input.port,
    )
    .await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn remove_site(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    sites::remove(&state, &id)?;
    Ok(state.view())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortOwnerView {
    pub port: u16,
    pub pid: u32,
    pub command: String,
    pub cwd: Option<String>,
}

#[tauri::command]
pub fn inspect_port(port: u16) -> Option<PortOwnerView> {
    let (pid, name) = support::port_owner(port)?;
    Some(PortOwnerView {
        port,
        pid,
        command: support::process_command_line(pid).unwrap_or(name),
        cwd: support::process_cwd(pid),
    })
}

#[tauri::command]
pub async fn kill_port_owner(port: u16, pid: u32) -> Result<(), String> {
    let Some((current, _)) = support::port_owner(port) else {
        return Ok(());
    };
    if current != pid {
        return Err("Another process is using that port now.".into());
    }
    support::signal_pid(pid, libc::SIGTERM);
    for _ in 0..30 {
        if !support::port_open(port) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    support::signal_pid(pid, libc::SIGKILL);
    for _ in 0..20 {
        if !support::port_open(port) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err(format!("Port {port} is still in use."))
}

#[tauri::command]
pub async fn start_site(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    sites::start(&state, &id).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn stop_site(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    sites::stop(&state, &id).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn restart_site(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    sites::restart(&state, &id).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn start_service(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    let service = ServiceId::parse(&id).ok_or_else(|| "Unknown service.".to_string())?;
    services::start(&state, service).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn stop_service(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    let service = ServiceId::parse(&id).ok_or_else(|| "Unknown service.".to_string())?;
    services::stop(&state, service).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn restart_service(state: State<'_, AppState>, id: String) -> Result<AppView, String> {
    let service = ServiceId::parse(&id).ok_or_else(|| "Unknown service.".to_string())?;
    services::restart(&state, service).await?;
    Ok(state.view())
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<AppView, String> {
    settings.validate()?;
    let old = {
        let mut inner = state.inner.lock();
        let old = inner.settings.clone();
        inner.settings = settings.clone();
        old
    };
    state.persist_settings(&settings)?;
    state.refresh_env();

    let caddy_ports_changed =
        old.http_port != settings.http_port || old.https_port != settings.https_port;
    if old.dns_port != settings.dns_port {
        if let Err(err) = dns::restart(&state) {
            state.notice("warn", err);
        }
    }

    if caddy_ports_changed {
        if state.service_status(ServiceId::Caddy) == Some(services::ServiceStatus::Running) {
            if let Err(err) = services::restart(&state, ServiceId::Caddy).await {
                state.notice("warn", format!("Caddy restart failed: {err}"));
            }
        } else if let Err(err) = state.write_caddyfile() {
            state.notice("warn", err);
        }
    }

    let mailpit_ports_changed = old.mailpit_smtp_port != settings.mailpit_smtp_port
        || old.mailpit_ui_port != settings.mailpit_ui_port;
    if mailpit_ports_changed
        && state.service_status(ServiceId::Mailpit) == Some(services::ServiceStatus::Running)
    {
        if let Err(err) = services::restart(&state, ServiceId::Mailpit).await {
            state.notice("warn", format!("Mailpit restart failed: {err}"));
        }
    }

    if old.mysql_port != settings.mysql_port
        && state.service_status(ServiceId::Mysql) == Some(services::ServiceStatus::Running)
    {
        if let Err(err) = services::restart(&state, ServiceId::Mysql).await {
            state.notice("warn", format!("MySQL restart failed: {err}"));
        }
    }

    state.emit();
    Ok(state.view())
}

#[tauri::command]
pub async fn inspect_project(path: String) -> Result<ProjectInfo, String> {
    let dir = PathBuf::from(support::shellexpand(path.trim()));
    sites::inspect(&dir).await
}

#[tauri::command]
pub async fn set_site_exposed(
    state: State<'_, AppState>,
    site_id: String,
    exposed: bool,
) -> Result<AppView, String> {
    sites::set_exposed(&state, &site_id, exposed)?;
    Ok(state.view())
}

#[tauri::command]
pub async fn start_tunnel(state: State<'_, AppState>, site_id: String) -> Result<AppView, String> {
    crate::tunnel::start(&state, &site_id).await?;
    state.emit();
    Ok(state.view())
}

#[tauri::command]
pub fn stop_tunnel(state: State<'_, AppState>) -> Result<AppView, String> {
    crate::tunnel::stop(&state);
    Ok(state.view())
}

#[tauri::command]
pub fn open_site_in_editor(state: State<'_, AppState>, site_id: String) -> Result<(), String> {
    let (path, editor) = {
        let inner = state.inner.lock();
        let runtime = inner
            .sites
            .get(&site_id)
            .ok_or_else(|| "Site not found.".to_string())?;
        (runtime.config.path.clone(), inner.binaries.editor.clone())
    };
    let editor =
        editor.ok_or_else(|| "No editor configured. Pick one in Settings → Editor.".to_string())?;
    editor.open(std::path::Path::new(&path))
}

#[tauri::command]
pub async fn open_site(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let url = {
        let inner = state.inner.lock();
        let runtime = inner
            .sites
            .get(&id)
            .ok_or_else(|| "Site not found.".to_string())?;
        inner.settings.site_url(&runtime.config.domain)
    };
    support::open_external(&url)
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    support::open_external(&url)
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    support::open_path(&PathBuf::from(support::shellexpand(path.trim())))
}

#[tauri::command]
pub fn open_data_dir(state: State<'_, AppState>) -> Result<(), String> {
    support::open_path(&state.paths.data_dir)
}

#[tauri::command]
pub fn get_logs(
    state: State<'_, AppState>,
    source_type: String,
    source_id: String,
) -> Vec<crate::logbuf::LogEntry> {
    state.get_logs(&source_type, &source_id)
}

#[tauri::command]
pub fn clear_logs(state: State<'_, AppState>, source_type: String, source_id: String) {
    state.clear_logs(&source_type, &source_id);
    state.emit();
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn set_suppress_hide(state: State<'_, AppState>, suppress: bool) {
    state
        .suppress_hide
        .store(suppress, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub fn show_window(app: AppHandle) {
    crate::tray::show_popover(&app, None);
}

#[tauri::command]
pub fn show_app_window(app: AppHandle) {
    crate::tray::show_app_window(&app);
}

#[tauri::command]
pub fn hide_app_window(app: AppHandle) {
    crate::tray::hide_app_window(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub async fn install_dns_resolver(state: State<'_, AppState>) -> Result<AppView, String> {
    let port = state.inner.lock().settings.dns_port;
    support::install_resolver(port)?;
    let dns_result = dns::restart(&state);
    state.refresh_env();
    state.emit();
    if let Err(err) = dns_result {
        return Err(format!(
            "Resolver installed, but the DNS server failed: {err}"
        ));
    }
    Ok(state.view())
}

#[tauri::command]
pub async fn remove_dns_resolver(state: State<'_, AppState>) -> Result<AppView, String> {
    support::remove_resolver()?;
    state.refresh_env();
    state.emit();
    Ok(state.view())
}

#[tauri::command]
pub fn export_ca(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let source = state.paths.ca_root();
    std::fs::copy(&source, &path)
        .map(|_| ())
        .map_err(|err| format!("Could not save the CA certificate: {err}"))
}

#[tauri::command]
pub async fn trust_ca(state: State<'_, AppState>) -> Result<AppView, String> {
    support::trust_ca(&state.paths.ca_root())?;
    state.refresh_env();
    state.emit();
    Ok(state.view())
}

#[tauri::command]
pub async fn restart_dns(state: State<'_, AppState>) -> Result<AppView, String> {
    dns::restart(&state)?;
    state.emit();
    Ok(state.view())
}

/// Starts the DNS responder and kicks off auto-start services shortly after
/// launch so the UI can paint first.
pub fn bootstrap(app: AppHandle) {
    let state = app.state::<AppState>().inner().clone();
    crate::control::start(app.clone());
    crate::sites::cleanup_stale_pids(&state);
    crate::services::cleanup_stale_processes(&state);
    tauri::async_runtime::spawn(crate::ca_server::start(state.clone()));
    if let Err(err) = dns::start(&state) {
        state.notice("warn", err);
    }
    state.refresh_env();
    state.emit();

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(600)).await;
        let (auto_services, auto_sites, site_ids) = {
            let inner = state.inner.lock();
            // Oldest first: Vite's HMR server uses a fixed port, so a stable
            // start order keeps the bridge on the same site across launches.
            let mut ordered: Vec<(i64, String)> = inner
                .sites
                .values()
                .map(|runtime| (runtime.config.created_at, runtime.config.id.clone()))
                .collect();
            ordered.sort_by_key(|(created, _)| *created);
            (
                inner.settings.auto_start_services,
                inner.settings.auto_start_sites,
                ordered.into_iter().map(|(_, id)| id).collect::<Vec<_>>(),
            )
        };

        if auto_services {
            for id in [ServiceId::Caddy, ServiceId::Mailpit] {
                let installed = state.inner.lock().binaries.has(id);
                if installed {
                    if let Err(err) = services::start(&state, id).await {
                        state.notice("warn", format!("{}: {err}", id.as_str()));
                    }
                }
            }
        }
        if auto_sites {
            for id in site_ids {
                if let Err(err) = sites::start(&state, &id).await {
                    state.notice("warn", err);
                }
                // Start sites one at a time so a fixed HMR port is claimed in
                // the same order every launch (oldest site first).
                for _ in 0..40 {
                    let status = state
                        .inner
                        .lock()
                        .sites
                        .get(&id)
                        .map(|runtime| runtime.status);
                    if matches!(
                        status,
                        Some(crate::sites::SiteStatus::Running | crate::sites::SiteStatus::Error)
                    ) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
        state.refresh_env();
        state.emit();
    });
}
