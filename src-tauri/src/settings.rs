use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub http_port: u16,
    pub https_port: u16,
    pub dns_port: u16,
    pub mailpit_smtp_port: u16,
    pub mailpit_ui_port: u16,
    pub mysql_port: u16,
    /// Port used by the LAN "expose" listener (one exposed site at a time).
    pub expose_port: u16,
    pub caddy_bin: Option<String>,
    pub mailpit_bin: Option<String>,
    pub mysql_bin: Option<String>,
    /// Editor command or app bundle. Empty auto-detects VS Code / Insiders.
    pub editor: Option<String>,
    /// cloudflared binary. Empty uses the downloaded copy or `$PATH`.
    pub cloudflared_bin: Option<String>,
    /// Optional MySQL data folder. Empty means Nodevan's own `mysql-data`.
    pub mysql_data_dir: Option<String>,
    pub auto_start_services: bool,
    pub auto_start_sites: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            http_port: 80,
            https_port: 443,
            dns_port: 1053,
            mailpit_smtp_port: 1025,
            mailpit_ui_port: 8025,
            mysql_port: 3306,
            expose_port: 8090,
            caddy_bin: None,
            mailpit_bin: None,
            mysql_bin: None,
            editor: None,
            cloudflared_bin: None,
            mysql_data_dir: None,
            auto_start_services: true,
            auto_start_sites: false,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        let ports = [
            ("HTTP port", self.http_port),
            ("HTTPS port", self.https_port),
            ("DNS port", self.dns_port),
            ("Mailpit SMTP port", self.mailpit_smtp_port),
            ("Mailpit UI port", self.mailpit_ui_port),
            ("MySQL port", self.mysql_port),
            ("Expose port", self.expose_port),
        ];
        for (label, port) in ports {
            if port == 0 {
                return Err(format!("{label} must be between 1 and 65535."));
            }
        }
        if self.http_port == self.https_port {
            return Err("HTTP and HTTPS ports must be different.".into());
        }
        if self.mailpit_smtp_port == self.mailpit_ui_port {
            return Err("Mailpit SMTP and UI ports must be different.".into());
        }
        let unique = [
            ("HTTP", self.http_port),
            ("HTTPS", self.https_port),
            ("DNS", self.dns_port),
            ("Mailpit SMTP", self.mailpit_smtp_port),
            ("Mailpit UI", self.mailpit_ui_port),
            ("MySQL", self.mysql_port),
            ("Expose", self.expose_port),
        ];
        for (index, (label, port)) in unique.iter().enumerate() {
            if unique[index + 1..].iter().any(|(_, other)| other == port) {
                return Err(format!("{label} port {port} is used twice."));
            }
        }
        Ok(())
    }

    pub fn site_url(&self, domain: &str) -> String {
        url_with_port("https", domain, self.https_port)
    }
}

pub fn url_with_port(scheme: &str, host: &str, port: u16) -> String {
    let default = match scheme {
        "https" => 443,
        _ => 80,
    };
    if port == default {
        format!("{scheme}://{host}")
    } else {
        format!("{scheme}://{host}:{port}")
    }
}

pub fn load(path: &Path) -> Settings {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|err| {
            eprintln!("[settings] could not parse {}: {err}", path.display());
            Settings::default()
        }),
        Err(_) => Settings::default(),
    }
}

pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    let raw = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, raw)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_omits_default_ports() {
        let mut settings = Settings::default();
        assert_eq!(settings.site_url("api.test"), "https://api.test");
        settings.https_port = 8443;
        assert_eq!(settings.site_url("api.test"), "https://api.test:8443");
    }

    #[test]
    fn rejects_duplicate_ports() {
        let mut settings = Settings::default();
        settings.https_port = settings.http_port;
        assert!(settings.validate().is_err());
    }
}
