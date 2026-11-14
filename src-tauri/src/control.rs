use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use crate::services::{self, ServiceId};
use crate::sites;
use crate::state::AppState;
use crate::support;

const MAX_REQUEST_BYTES: usize = 512 * 1024;

#[derive(Debug, Deserialize)]
struct Request {
    #[serde(default)]
    id: Value,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug)]
struct ControlError {
    code: &'static str,
    message: String,
}

impl ControlError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_argument", message)
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self::new("not_found", message)
    }

    fn failed(message: impl Into<String>) -> Self {
        Self::new("operation_failed", message)
    }

    fn unsupported(message: impl Into<String>) -> Self {
        Self::new("unsupported", message)
    }
}

pub fn socket_path() -> PathBuf {
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/nodevan-{uid}.sock"))
}

pub fn start(app: AppHandle) {
    let state = app.state::<AppState>().inner().clone();
    let path = socket_path();
    let _ = fs::remove_file(&path);

    tauri::async_runtime::spawn(async move {
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(err) => {
                eprintln!("[control] could not bind {}: {err}", path.display());
                state.notice("warn", format!("CLI control socket unavailable: {err}"));
                return;
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }

        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let state = state.clone();
                    let app = app.clone();
                    tokio::spawn(async move {
                        handle_connection(stream, state, app).await;
                    });
                }
                Err(err) => {
                    eprintln!("[control] accept error: {err}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
        }
    });
}

pub fn cleanup() {
    let _ = fs::remove_file(socket_path());
}

async fn handle_connection(stream: UnixStream, state: AppState, app: AppHandle) {
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader);
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        if line.len() > MAX_REQUEST_BYTES {
            let response = json!({
                "id": Value::Null,
                "ok": false,
                "error": { "code": "request_too_large", "message": "Request exceeds 512 KiB." }
            });
            if write_response(&mut writer, &response).await.is_err() {
                break;
            }
            continue;
        }

        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => {
                let id = request.id.clone();
                match dispatch(request, &state, &app).await {
                    Ok(result) => json!({ "id": id, "ok": true, "result": result }),
                    Err(err) => json!({
                        "id": id,
                        "ok": false,
                        "error": { "code": err.code, "message": err.message }
                    }),
                }
            }
            Err(err) => json!({
                "id": Value::Null,
                "ok": false,
                "error": { "code": "invalid_json", "message": err.to_string() }
            }),
        };

        if write_response(&mut writer, &response).await.is_err() {
            break;
        }
    }
}

async fn write_response(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    response: &Value,
) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(response).map_err(std::io::Error::other)?;
    bytes.push(b'\n');
    writer.write_all(&bytes).await
}

async fn dispatch(
    request: Request,
    state: &AppState,
    app: &AppHandle,
) -> Result<Value, ControlError> {
    match request.method.as_str() {
        "ping" => Ok(json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "pid": std::process::id(),
            "socket": socket_path().display().to_string(),
        })),
        "status" => Ok(serde_json::to_value(state.view())
            .map_err(|err| ControlError::failed(err.to_string()))?),
        "doctor" => doctor(state),
        "sites.list" | "list" => {
            let view = state.view();
            Ok(serde_json::to_value(view.sites)
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "sites.add" => {
            let path = param_str(&request.params, "path")?;
            let name = param_opt_str(&request.params, "name");
            let domain = param_opt_str(&request.params, "domain");
            let command = param_opt_str(&request.params, "startCommand");
            let port = param_u16(&request.params, "port");
            let auto_start = param_bool(&request.params, "autoStart").unwrap_or(false);
            let created = sites::create(state, name, domain, path, command, port, auto_start)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            let site = site_by_id(state, &created.id)?;
            Ok(json!({ "site": site }))
        }
        "sites.remove" | "unpark" => {
            let key = param_str(&request.params, "id")
                .or_else(|_| param_str(&request.params, "name"))
                .or_else(|_| param_str(&request.params, "path"))?;
            let site = resolve_site(state, &key)?;
            sites::remove(state, &site.config.id)
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "removed": site.config.id, "domain": site.config.domain }))
        }
        "sites.expose" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            let enabled = param_bool(&request.params, "enabled").unwrap_or(true);
            sites::set_exposed(state, &site.config.id, enabled)
                .map_err(|err| ControlError::failed(err.to_string()))?;
            let view = site_by_id(state, &site.config.id)?;
            Ok(json!({
                "site": view,
                "exposed": enabled,
                "url": view.expose_url,
            }))
        }
        "sites.tunnel" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            let enabled = param_bool(&request.params, "enabled").unwrap_or(true);
            if enabled {
                crate::tunnel::start(state, &site.config.id)
                    .await
                    .map_err(|err| ControlError::failed(err.to_string()))?;
            } else {
                crate::tunnel::stop(state);
            }
            Ok(json!({
                "site": site_by_id(state, &site.config.id)?,
                "tunnel": state.view().tunnel,
            }))
        }
        "sites.start" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            sites::start(state, &site.config.id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "site": site_by_id(state, &site.config.id)? }))
        }
        "sites.stop" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            sites::stop(state, &site.config.id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "site": site_by_id(state, &site.config.id)? }))
        }
        "sites.update" | "edit" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            let params = &request.params;
            sites::update_site(
                state,
                &site.config.id,
                param_opt_str(params, "name"),
                param_opt_str(params, "domain"),
                param_opt_str(params, "path"),
                param_opt_str(params, "startCommand"),
                param_u16(params, "port"),
            )
            .await
            .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "site": site_by_id(state, &site.config.id)? }))
        }
        "sites.restart" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            sites::restart(state, &site.config.id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "site": site_by_id(state, &site.config.id)? }))
        }
        "sites.inspect" => {
            let path = param_str(&request.params, "path")?;
            let info = sites::inspect(std::path::Path::new(&support::shellexpand(&path)))
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(serde_json::to_value(info).map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "services.list" => {
            let view = state.view();
            Ok(serde_json::to_value(view.services)
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "services.start" => {
            let id = service_id(&request.params)?;
            services::start(state, id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(service_value(state, id)?)
        }
        "services.stop" => {
            let id = service_id(&request.params)?;
            services::stop(state, id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(service_value(state, id)?)
        }
        "services.restart" => {
            let id = service_id(&request.params)?;
            services::restart(state, id)
                .await
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(service_value(state, id)?)
        }
        "logs" | "sites.logs" | "services.logs" => {
            let source = match request.method.as_str() {
                "sites.logs" => "site".to_string(),
                "services.logs" => "service".to_string(),
                _ => param_str(&request.params, "source")?,
            };
            let raw_id = param_str(&request.params, "id")?;
            let id = if source == "site" {
                resolve_site(state, &raw_id)?.config.id
            } else {
                service_id(&request.params)?.as_str().to_string()
            };
            let since = param_u64(&request.params, "since").unwrap_or(0);
            let limit = param_u64(&request.params, "limit").unwrap_or(200).min(500) as usize;
            let mut entries: Vec<_> = state
                .get_logs(&source, &id)
                .into_iter()
                .filter(|entry| entry.seq > since)
                .collect();
            if entries.len() > limit {
                entries = entries.split_off(entries.len() - limit);
            }
            Ok(serde_json::to_value(entries)
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "open.editor" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            let editor = state.inner.lock().binaries.editor.clone();
            let editor = editor.ok_or_else(|| {
                ControlError::failed(
                    "No editor configured. Pick one in Settings → Editor.".to_string(),
                )
            })?;
            editor
                .open(std::path::Path::new(&site.config.path))
                .map_err(ControlError::failed)?;
            Ok(json!({ "opened": site.config.path, "editor": editor.label }))
        }
        "open.site" => {
            let site = resolve_site(state, &site_key(&request.params)?)?;
            support::open_external(&site.url)
                .map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "opened": site.url }))
        }
        "open.mailpit" => {
            let settings = state.inner.lock().settings.clone();
            let url = crate::settings::url_with_port("http", "127.0.0.1", settings.mailpit_ui_port);
            support::open_external(&url).map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "opened": url }))
        }
        "open.url" => {
            let url = param_str(&request.params, "url")?;
            support::open_external(&url).map_err(|err| ControlError::failed(err.to_string()))?;
            Ok(json!({ "opened": url }))
        }
        "app.show" => {
            crate::tray::show_popover(app, None);
            Ok(json!({ "shown": true }))
        }
        "app.quit" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                app.exit(0);
            });
            Ok(json!({ "quitting": true }))
        }
        "onboarding.trust" => {
            state.paths.sync_ca_aliases();
            support::trust_ca(&state.paths.ca_root())?;
            state.refresh_env();
            state.emit();
            Ok(serde_json::to_value(state.view())
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "onboarding.install_dns" => {
            let port = state.inner.lock().settings.dns_port;
            support::install_resolver(port).map_err(|err| ControlError::failed(err.to_string()))?;
            crate::dns::restart(state).map_err(|err| ControlError::failed(err.to_string()))?;
            state.refresh_env();
            state.emit();
            Ok(serde_json::to_value(state.view())
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "onboarding.remove_dns" => {
            support::remove_resolver().map_err(|err| ControlError::failed(err.to_string()))?;
            state.refresh_env();
            state.emit();
            Ok(serde_json::to_value(state.view())
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "onboarding.restart_dns" => {
            crate::dns::restart(state).map_err(|err| ControlError::failed(err.to_string()))?;
            state.emit();
            Ok(serde_json::to_value(state.view())
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "settings.get" => {
            let settings = state.inner.lock().settings.clone();
            Ok(serde_json::to_value(settings)
                .map_err(|err| ControlError::failed(err.to_string()))?)
        }
        "secure" | "unsecure" | "isolate" | "use" => Err(ControlError::unsupported(
            "This command is not implemented yet in the Nodevan backend.",
        )),
        other => Err(ControlError::not_found(format!(
            "Unknown method '{other}'."
        ))),
    }
}

fn site_key(params: &Value) -> Result<String, ControlError> {
    param_str(params, "id")
        .or_else(|_| param_str(params, "name"))
        .or_else(|_| param_str(params, "domain"))
        .or_else(|_| param_str(params, "path"))
}

fn resolve_site(state: &AppState, key: &str) -> Result<crate::sites::SiteView, ControlError> {
    let normalized = key.to_ascii_lowercase();
    state
        .view()
        .sites
        .into_iter()
        .find(|site| {
            site.config.id == key
                || site.config.domain.eq_ignore_ascii_case(&normalized)
                || site.config.name.eq_ignore_ascii_case(&normalized)
                || site.config.path == key
        })
        .ok_or_else(|| ControlError::not_found(format!("No site matches '{key}'.")))
}

fn site_by_id(state: &AppState, id: &str) -> Result<crate::sites::SiteView, ControlError> {
    state
        .view()
        .sites
        .into_iter()
        .find(|site| site.config.id == id)
        .ok_or_else(|| ControlError::not_found("Site disappeared from the registry."))
}

fn service_id(params: &Value) -> Result<ServiceId, ControlError> {
    let raw = param_str(params, "id")
        .or_else(|_| param_str(params, "service"))
        .or_else(|_| param_str(params, "name"))?;
    ServiceId::parse(&raw.to_ascii_lowercase())
        .ok_or_else(|| ControlError::not_found(format!("Unknown service '{raw}'.")))
}

fn service_value(state: &AppState, id: ServiceId) -> Result<Value, ControlError> {
    let service = state
        .view()
        .services
        .into_iter()
        .find(|service| service.id == id)
        .ok_or_else(|| ControlError::not_found("Service disappeared."))?;
    serde_json::to_value(service).map_err(|err| ControlError::failed(err.to_string()))
}

fn doctor(state: &AppState) -> Result<Value, ControlError> {
    let view = state.view();
    let (binaries, settings) = {
        let inner = state.inner.lock();
        (
            json!({
                "caddy": inner.binaries.caddy.as_ref().map(|p| p.display().to_string()),
                "mailpit": inner.binaries.mailpit.as_ref().map(|p| p.display().to_string()),
                "mysql": inner.binaries.mysql_server.as_ref().map(|p| p.display().to_string()),
                "mysqlInstall": inner.binaries.mysql_install.as_ref().map(|p| p.display().to_string()),
            }),
            inner.settings.clone(),
        )
    };
    let ports = json!({
        "http": { "port": settings.http_port, "problem": support::port_problem(settings.http_port, true).map(|p| format!("{p:?}")) },
        "https": { "port": settings.https_port, "problem": support::port_problem(settings.https_port, true).map(|p| format!("{p:?}")) },
        "dns": { "port": settings.dns_port, "problem": udp_problem(settings.dns_port) },
        "mysql": { "port": settings.mysql_port, "problem": support::port_problem(settings.mysql_port, false).map(|p| format!("{p:?}")) },
        "mailpitSmtp": { "port": settings.mailpit_smtp_port, "problem": support::port_problem(settings.mailpit_smtp_port, false).map(|p| format!("{p:?}")) },
        "mailpitUi": { "port": settings.mailpit_ui_port, "problem": support::port_problem(settings.mailpit_ui_port, false).map(|p| format!("{p:?}")) },
    });

    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "socket": socket_path().display().to_string(),
        "dataDir": view.data_dir,
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "onboarding": view.onboarding,
        "dns": view.dns,
        "settings": settings,
        "services": view.services,
        "sites": view.sites,
        "binaries": binaries,
        "ports": ports,
    }))
}

fn udp_problem(port: u16) -> Option<&'static str> {
    std::net::UdpSocket::bind(("127.0.0.1", port))
        .err()
        .map(|err| {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                "PermissionDenied"
            } else {
                "InUse"
            }
        })
}

fn param_str(params: &Value, key: &str) -> Result<String, ControlError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ControlError::invalid(format!("Missing '{key}'.")))
}

fn param_opt_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn param_u64(params: &Value, key: &str) -> Option<u64> {
    params.get(key).and_then(Value::as_u64)
}

fn param_u16(params: &Value, key: &str) -> Option<u16> {
    params
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
}

fn param_bool(params: &Value, key: &str) -> Option<bool> {
    params.get(key).and_then(Value::as_bool)
}

impl From<String> for ControlError {
    fn from(value: String) -> Self {
        ControlError::failed(value)
    }
}
