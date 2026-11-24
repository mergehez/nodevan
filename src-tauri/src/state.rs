use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::dns::DnsRuntime;
use crate::logbuf::{LogEntry, LogEvent, RingBuffer, LOG_CAPACITY};
use crate::paths::AppPaths;
use crate::services::{Binaries, ServiceId, ServiceRuntime, ServiceStatus, ServiceView};
use crate::settings::{self, Settings};
use crate::sites::{self, SiteConfig, SiteRuntime, SiteView};
use crate::support;

#[derive(Clone)]
pub struct AppState {
    pub app: AppHandle,
    pub paths: Arc<AppPaths>,
    pub inner: Arc<Mutex<Inner>>,
    pub suppress_hide: Arc<AtomicBool>,
    shutting_down: Arc<AtomicBool>,
}

pub struct Inner {
    pub settings: Settings,
    pub sites: BTreeMap<String, SiteRuntime>,
    pub services: BTreeMap<ServiceId, ServiceRuntime>,
    pub site_logs: HashMap<String, RingBuffer>,
    pub service_logs: HashMap<ServiceId, RingBuffer>,
    pub binaries: Binaries,
    pub onboarding: Onboarding,
    pub dns: DnsRuntime,
    pub tunnel: Option<crate::tunnel::TunnelRuntime>,
    pub ca_port: Option<u16>,
    /// Sites stopped by the Caddy-exit cascade; restarted once Caddy is back.
    pub resume_sites: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Onboarding {
    pub dns_resolver_installed: bool,
    pub ca_exists: bool,
    pub ca_trusted: bool,
    pub caddy_installed: bool,
    pub mailpit_installed: bool,
    pub mysql_installed: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsView {
    pub port: u16,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppView {
    pub sites: Vec<SiteView>,
    pub services: Vec<ServiceView>,
    pub settings: Settings,
    pub onboarding: Onboarding,
    pub dns: DnsView,
    pub data_dir: String,
    pub version: String,
    /// Resolved editor name for "Open in …" actions.
    pub editor_label: Option<String>,
    pub tunnel: Option<crate::tunnel::TunnelView>,
    pub ca_url: Option<String>,
}

impl AppState {
    pub fn load(app: AppHandle) -> Result<Self, String> {
        let paths =
            AppPaths::resolve(&app).map_err(|err| format!("Could not create app data: {err}"))?;
        let mut settings = settings::load(&paths.settings_file);
        // First run with DBngin around: keep using its databases instead of
        // starting MySQL on an empty private data folder.
        if settings.mysql_data_dir.is_none()
            && !support::mysql_data_has_user_databases(&paths.mysql_data)
        {
            if let Some(dbngin) = support::dbngin_mysql_data_dir(settings.mysql_port) {
                settings.mysql_data_dir = Some(dbngin.display().to_string());
                let _ = settings::save(&paths.settings_file, &settings);
            }
        }
        let dns_port = settings.dns_port;
        let configs = sites::load(&paths)?;

        let mut site_map = BTreeMap::new();
        let mut site_logs = HashMap::new();
        for config in configs {
            site_logs.insert(config.id.clone(), RingBuffer::new(LOG_CAPACITY));
            site_map.insert(config.id.clone(), SiteRuntime::new(config));
        }

        let mut services = BTreeMap::new();
        let mut service_logs = HashMap::new();
        for id in ServiceId::all() {
            services.insert(id, ServiceRuntime::new());
            service_logs.insert(id, RingBuffer::new(LOG_CAPACITY));
        }

        let state = Self {
            app,
            paths: Arc::new(paths),
            inner: Arc::new(Mutex::new(Inner {
                settings,
                sites: site_map,
                services,
                site_logs,
                service_logs,
                binaries: Binaries::default(),
                onboarding: Onboarding::default(),
                tunnel: None,
                ca_port: None,
                resume_sites: Vec::new(),
                dns: DnsRuntime {
                    port: dns_port,
                    ..DnsRuntime::default()
                },
            })),
            suppress_hide: Arc::new(AtomicBool::new(false)),
            shutting_down: Arc::new(AtomicBool::new(false)),
        };
        state.refresh_env();
        Ok(state)
    }

    pub fn refresh_env(&self) {
        let settings = self.inner.lock().settings.clone();
        let binaries = Binaries::resolve(&self.app, &settings);
        self.paths.sync_ca_aliases();
        let ca_exists = self.paths.ca_exists();
        let ca = self.paths.ca_root();

        let onboarding = Onboarding {
            dns_resolver_installed: support::dns_resolver_installed(settings.dns_port),
            ca_exists,
            ca_trusted: ca_exists && support::ca_trusted(&ca),
            caddy_installed: binaries.caddy.is_some(),
            mailpit_installed: binaries.mailpit.is_some(),
            mysql_installed: binaries.mysql_server.is_some(),
        };

        let mut inner = self.inner.lock();
        inner.binaries = binaries;
        inner.onboarding = onboarding;
    }

    pub fn view(&self) -> AppView {
        let inner = self.inner.lock();
        let settings = inner.settings.clone();
        let mut site_list: Vec<&SiteRuntime> = inner.sites.values().collect();
        site_list.sort_by_key(|runtime| runtime.config.created_at);
        let sites = site_list
            .into_iter()
            .map(|runtime| runtime.view(&settings))
            .collect();

        let services = ServiceId::all()
            .into_iter()
            .filter_map(|id| {
                inner.services.get(&id).map(|runtime| {
                    let mut view = runtime.view(id, inner.binaries.has(id), &settings);
                    if id == ServiceId::Mysql
                        && runtime.status == ServiceStatus::Stopped
                        && view.detail.is_none()
                        && support::port_open(settings.mysql_port)
                    {
                        view.detail = Some(if support::dbngin_mysql_running() {
                            format!("DBngin MySQL is running on :{}", settings.mysql_port)
                        } else {
                            format!("MySQL is already running on :{}", settings.mysql_port)
                        });
                    }
                    view
                })
            })
            .collect();

        AppView {
            sites,
            services,
            settings,
            onboarding: inner.onboarding.clone(),
            editor_label: inner
                .binaries
                .editor
                .as_ref()
                .map(|editor| editor.label.clone()),
            tunnel: inner.tunnel.as_ref().map(|tunnel| tunnel.view()),
            ca_url: inner
                .ca_port
                .zip(support::lan_ip())
                .map(|(port, ip)| format!("http://{ip}:{port}{}", crate::ca_server::CA_PATH)),
            dns: DnsView {
                port: inner.dns.port,
                running: inner.dns.running,
                error: inner.dns.error.clone(),
            },
            data_dir: self.paths.data_dir.display().to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    pub fn emit(&self) {
        let view = self.view();
        let _ = self.app.emit("state-changed", view);
    }

    pub fn notice(&self, level: &str, message: impl Into<String>) {
        let _ = self.app.emit(
            "notice",
            serde_json::json!({ "level": level, "message": message.into() }),
        );
    }

    pub fn push_site_log(&self, site_id: &str, stream: &str, line: impl Into<String>) {
        let event = {
            let mut inner = self.inner.lock();
            let Some(buffer) = inner.site_logs.get_mut(site_id) else {
                return;
            };
            LogEvent {
                source_type: "site".into(),
                source_id: site_id.to_string(),
                entry: buffer.push(stream, line),
            }
        };
        let _ = self.app.emit("log-line", event);
    }

    pub fn push_service_log(&self, id: ServiceId, stream: &str, line: impl Into<String>) {
        let event = {
            let mut inner = self.inner.lock();
            let Some(buffer) = inner.service_logs.get_mut(&id) else {
                return;
            };
            LogEvent {
                source_type: "service".into(),
                source_id: id.as_str().to_string(),
                entry: buffer.push(stream, line),
            }
        };
        let _ = self.app.emit("log-line", event);
    }

    pub fn get_logs(&self, source_type: &str, source_id: &str) -> Vec<LogEntry> {
        let inner = self.inner.lock();
        match source_type {
            "site" => inner
                .site_logs
                .get(source_id)
                .map(RingBuffer::snapshot)
                .unwrap_or_default(),
            "service" => ServiceId::parse(source_id)
                .and_then(|id| inner.service_logs.get(&id))
                .map(RingBuffer::snapshot)
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    pub fn clear_logs(&self, source_type: &str, source_id: &str) {
        let mut inner = self.inner.lock();
        match source_type {
            "site" => {
                if let Some(buffer) = inner.site_logs.get_mut(source_id) {
                    buffer.clear();
                }
            }
            "service" => {
                if let Some(id) = ServiceId::parse(source_id) {
                    if let Some(buffer) = inner.service_logs.get_mut(&id) {
                        buffer.clear();
                    }
                }
            }
            _ => {}
        }
    }

    pub fn persist_sites(&self) -> Result<(), String> {
        let configs: Vec<SiteConfig> = {
            let inner = self.inner.lock();
            inner
                .sites
                .values()
                .map(|runtime| runtime.config.clone())
                .collect()
        };
        sites::save(&self.paths, &configs)
    }

    pub fn persist_settings(&self, settings: &Settings) -> Result<(), String> {
        settings::save(&self.paths.settings_file, settings)
            .map_err(|err| format!("Could not save settings: {err}"))
    }

    pub fn service_status(&self, id: ServiceId) -> Option<ServiceStatus> {
        self.inner
            .lock()
            .services
            .get(&id)
            .map(|runtime| runtime.status)
    }

    pub fn last_service_line(&self, id: ServiceId) -> Option<String> {
        let inner = self.inner.lock();
        inner
            .service_logs
            .get(&id)
            .and_then(|buffer| buffer.last())
            .map(|entry| entry.line.clone())
    }

    pub fn shutting_down(&self) -> bool {
        self.shutting_down
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn shutdown(&self) {
        self.shutting_down
            .store(true, std::sync::atomic::Ordering::Relaxed);
        crate::control::cleanup();
        let mut inner = self.inner.lock();
        if let Some(handle) = inner.dns.handle.take() {
            handle.abort();
        }
        inner.dns.running = false;

        let mut pids: Vec<u32> = Vec::new();
        if let Some(mut tunnel) = inner.tunnel.take() {
            tunnel.generation = tunnel.generation.wrapping_add(1);
            if let Some(pid) = tunnel.pid {
                pids.push(pid);
            }
        }
        for runtime in inner.sites.values_mut() {
            runtime.generation = runtime.generation.wrapping_add(1);
            if let Some(pid) = runtime.pid.take() {
                pids.push(pid);
            }
            runtime.child.take();
        }
        for runtime in inner.services.values_mut() {
            runtime.generation = runtime.generation.wrapping_add(1);
            if let Some(pid) = runtime.pid.take() {
                pids.push(pid);
            }
            runtime.child.take();
        }
        drop(inner);

        for pid in &pids {
            support::signal_group(*pid, libc::SIGTERM);
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        for pid in pids {
            support::signal_group(pid, libc::SIGKILL);
        }
    }
}
