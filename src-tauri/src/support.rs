use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use tauri::{AppHandle, Manager};

pub fn target_triple() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "unknown"
    }
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.is_file()
            && fs::metadata(path)
                .map(|meta| meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Finds a tool from (in order): an explicit setting, the app bundle, the
/// development `binaries/` directory, and finally `$PATH`.
pub fn find_binary(
    app: &AppHandle,
    configured: &Option<String>,
    names: &[&str],
) -> Option<PathBuf> {
    if let Some(raw) = configured
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        let configured_path = PathBuf::from(shellexpand(raw));
        for name in names {
            if configured_path.is_dir() {
                let candidate = configured_path.join(name);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            } else if is_executable(&configured_path) {
                return Some(configured_path);
            }
        }
    }

    let triple = target_triple();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.to_path_buf());
            if let Some(contents) = dir.parent() {
                dirs.push(contents.join("Resources"));
                dirs.push(contents.join("Resources").join("binaries"));
            }
        }
    }
    if let Ok(resources) = app.path().resource_dir() {
        dirs.push(resources.clone());
        dirs.push(resources.join("binaries"));
    }
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        dirs.push(PathBuf::from(manifest).join("binaries"));
    }
    // `cargo tauri dev` runs the binary outside the bundle. The manifest path
    // is baked in at compile time so the dev sidecars are still discoverable.
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"));

    for dir in &dirs {
        for name in names {
            for candidate in [dir.join(name), dir.join(format!("{name}-{triple}"))] {
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    for name in names {
        if let Some(found) = which(name) {
            return Some(found);
        }
    }
    None
}

#[derive(Clone, Debug)]
pub enum EditorLaunch {
    /// A CLI launcher such as `code` / `cursor`.
    Command(PathBuf),
    /// A macOS app bundle opened with `/usr/bin/open -a`.
    App(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub launch: EditorLaunch,
    pub label: String,
}

impl Editor {
    pub fn open(&self, path: &Path) -> Result<(), String> {
        let mut command = match &self.launch {
            EditorLaunch::Command(binary) => {
                let mut command = Command::new(binary);
                command.arg(path);
                command
            }
            EditorLaunch::App(app) => {
                let mut command = Command::new("/usr/bin/open");
                command.arg("-a").arg(app).arg(path);
                command
            }
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open {}: {err}", path.display()))
    }
}

/// Resolves the configured editor, or auto-detects VS Code and then VS Code
/// Insiders when nothing is configured.
pub fn resolve_editor(setting: Option<&str>) -> Option<Editor> {
    if let Some(raw) = setting.map(str::trim).filter(|value| !value.is_empty()) {
        return Some(configured_editor(raw));
    }
    for (cli, app, label) in [
        ("code", "/Applications/Visual Studio Code.app", "VS Code"),
        (
            "code-insiders",
            "/Applications/Visual Studio Code - Insiders.app",
            "VS Code Insiders",
        ),
    ] {
        if let Some(app) = existing_app(app) {
            return Some(Editor {
                launch: EditorLaunch::App(app),
                label: label.to_string(),
            });
        }
        if let Some(binary) = which(cli) {
            return Some(Editor {
                launch: EditorLaunch::Command(binary),
                label: label.to_string(),
            });
        }
    }
    None
}

fn configured_editor(raw: &str) -> Editor {
    let value = shellexpand(raw);
    let path = PathBuf::from(&value);
    if let Some(app) = existing_app(&value) {
        let label = app_label(&app);
        return Editor {
            launch: EditorLaunch::App(app),
            label,
        };
    }
    if value.contains('/') && is_executable(&path) {
        return Editor {
            label: app_label(&path),
            launch: EditorLaunch::Command(path),
        };
    }
    if let Some(binary) = which(&value) {
        return Editor {
            label: app_label(&binary),
            launch: EditorLaunch::Command(binary),
        };
    }
    Editor {
        label: app_label(&path),
        launch: EditorLaunch::Command(path),
    }
}

fn existing_app(value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(shellexpand(value));
    if path.extension().is_some_and(|ext| ext == "app") && path.is_dir() {
        return Some(path);
    }
    for dir in ["/Applications", "/System/Applications"] {
        let candidate = Path::new(dir).join(format!("{value}.app"));
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn app_label(path: &Path) -> String {
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    match name.as_str() {
        "code" | "Visual Studio Code" => "VS Code".into(),
        "code-insiders" | "Visual Studio Code - Insiders" => "VS Code Insiders".into(),
        "code - oss" | "Code - OSS" => "VS Code".into(),
        other => other.to_string(),
    }
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    // GUI apps do not inherit the login shell PATH.
    for dir in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        let candidate = Path::new(dir).join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// DBngin stores its engines under `/Users/Shared/DBngin/<engine>/<version>/bin`.
/// Prefer a MySQL engine over MariaDB when both are installed.
pub fn find_dbngin_mysql(names: &[&str]) -> Option<PathBuf> {
    find_dbngin_mysql_in(Path::new("/Users/Shared/DBngin"), names)
}

fn find_dbngin_mysql_in(root: &Path, names: &[&str]) -> Option<PathBuf> {
    for engine in ["mysql", "mariadb"] {
        let engine_dir = root.join(engine);
        let Ok(entries) = fs::read_dir(&engine_dir) else {
            continue;
        };
        let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let bin_dir = entry.path().join("bin");
            for name in names {
                let candidate = bin_dir.join(name);
                if is_executable(&candidate) {
                    let modified = fs::metadata(&candidate)
                        .and_then(|meta| meta.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    found.push((modified, candidate));
                }
            }
        }
        found.sort_by(|left, right| left.0.cmp(&right.0));
        if let Some((_, path)) = found.pop() {
            return Some(path);
        }
    }
    None
}

/// Parses the `-Fn` output of `lsof` into (address, port) pairs.
pub fn parse_lsof_ports(output: &str) -> Vec<(String, u16)> {
    let mut ports = Vec::new();
    for line in output.lines() {
        let Some(name) = line.strip_prefix('n') else {
            continue;
        };
        let Some((address, port)) = name.rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port.parse::<u16>() else {
            continue;
        };
        let address = address.trim_matches(['[', ']']).to_string();
        if !ports.contains(&(address.clone(), port)) {
            ports.push((address, port));
        }
    }
    ports
}

/// TCP ports a site's process group listens on, with the bound address.
pub fn group_listening_ports(leader_pid: u32) -> Vec<(String, u16)> {
    let Ok(ps) = Command::new("/bin/ps")
        .args(["-axo", "pid=,pgid="])
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&ps.stdout);
    let mut members: Vec<String> = Vec::new();
    let mut group = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(pgid)) = (parts.next(), parts.next()) else {
            continue;
        };
        if pgid.parse::<u32>() == Ok(leader_pid) || pid.parse::<u32>() == Ok(leader_pid) {
            group = Some(pgid.to_string());
            members.push(pid.to_string());
        }
    }
    if let Some(group) = group {
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let (Some(pid), Some(pgid)) = (parts.next(), parts.next()) else {
                continue;
            };
            if pgid == group && !members.iter().any(|member| member == pid) {
                members.push(pid.to_string());
            }
        }
    }
    if members.is_empty() {
        return Vec::new();
    }
    let Ok(lsof) = Command::new("/usr/sbin/lsof")
        .args([
            "-nP",
            "-a",
            "-p",
            &members.join(","),
            "-iTCP",
            "-sTCP:LISTEN",
            "-Fn",
        ])
        .output()
    else {
        return Vec::new();
    };
    parse_lsof_ports(&String::from_utf8_lossy(&lsof.stdout))
}

/// Best-effort LAN IPv4 for phone testing. Prefers Wi-Fi (`en0`).
pub fn lan_ip() -> Option<String> {
    let output = Command::new("/sbin/ifconfig").output().ok()?;
    parse_lan_ip(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_lan_ip(text: &str) -> Option<String> {
    let mut interface = String::new();
    let mut fallback = None;
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            interface = line.split(':').next().unwrap_or_default().to_string();
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("inet ") else {
            continue;
        };
        let ip = rest.split_whitespace().next().unwrap_or_default();
        if ip.is_empty() || ip.starts_with("127.") {
            continue;
        }
        if interface == "en0" {
            return Some(ip.to_string());
        }
        fallback.get_or_insert_with(|| ip.to_string());
    }
    fallback
}

pub fn dbngin_mysql_running() -> bool {
    // Nodevan runs DBngin's `mysqld` binary with its own data folder, so skip
    // the processes whose data dir lives under Nodevan.
    Command::new("/usr/bin/pgrep")
        .args(["-fl", "/Users/Shared/DBngin/mysql"])
        .output()
        .map(|out| {
            String::from_utf8_lossy(&out.stdout).lines().any(|line| {
                line.contains("/Users/Shared/DBngin/mysql") && !line.contains("Nodevan")
            })
        })
        .unwrap_or(false)
}

/// DBngin keeps its engine list in a plist; each entry maps a name to the
/// data folder, MySQL version and port it was created with.
pub fn dbngin_mysql_data_dir(preferred_port: u16) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let plist = PathBuf::from(&home)
        .join("Library/Application Support/com.tinyapp.DBngin/Data/DBEngines.plist");
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(&plist)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let engines: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).ok()?;
    let mut candidates: Vec<(bool, PathBuf)> = engines
        .iter()
        .filter_map(|engine| {
            let kind = engine.get("Type")?.as_str()?.to_ascii_lowercase();
            if !kind.contains("mysql") && !kind.contains("maria") {
                return None;
            }
            let path = PathBuf::from(engine.get("DBPath")?.as_str()?);
            if !path.join("mysql").is_dir() {
                return None;
            }
            let port = engine
                .get("Port")
                .and_then(|value| value.as_str())
                .and_then(|value| value.parse::<u16>().ok())
                .unwrap_or_default();
            Some((port == preferred_port, path))
        })
        .collect();
    candidates.sort_by_key(|(matches_port, _)| !*matches_port);
    candidates.into_iter().next().map(|(_, path)| path)
}

/// True when the data folder holds schemas beyond the MySQL system ones.
pub fn mysql_data_has_user_databases(dir: &Path) -> bool {
    const SYSTEM: [&str; 4] = ["mysql", "performance_schema", "sys", "test"];
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry.path().is_dir();
                is_dir && !name.starts_with('#') && !SYSTEM.contains(&name.as_str())
            })
        })
        .unwrap_or(false)
}

pub fn shellexpand(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(rest)
                .to_string_lossy()
                .into_owned();
        }
    }
    raw.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortProblem {
    InUse,
    PermissionDenied,
}

/// Checks whether `port` can be bound. Use `wildcard = true` when the listener
/// will bind `0.0.0.0` — macOS allows unprivileged processes to bind low ports
/// only on the wildcard address, not on `127.0.0.1`.
pub fn port_problem(port: u16, wildcard: bool) -> Option<PortProblem> {
    let host = if wildcard { "0.0.0.0" } else { "127.0.0.1" };
    match TcpListener::bind((host, port)) {
        Ok(_) => None,
        Err(err) => match err.kind() {
            std::io::ErrorKind::PermissionDenied => Some(PortProblem::PermissionDenied),
            _ => Some(PortProblem::InUse),
        },
    }
}

pub fn is_port_free(port: u16) -> bool {
    // On macOS a process bound to `0.0.0.0:<port>` still lets us bind
    // `127.0.0.1:<port>` (both sockets set SO_REUSEADDR), so the bind probe
    // alone says "free" while requests reach the other process. Probing the
    // loopback address catches those wildcard listeners.
    port_problem(port, false).is_none() && !port_open(port)
}

/// Checks whether something is listening on `port`. Probes both loopback
/// families: dev servers started with the default `localhost` host often bind
/// IPv6 only (`[::1]`), which an IPv4-only probe would miss.
pub fn port_open(port: u16) -> bool {
    let probe = |host: IpAddr| {
        TcpStream::connect_timeout(&SocketAddr::new(host, port), Duration::from_millis(250)).is_ok()
    };
    probe(IpAddr::V4(Ipv4Addr::LOCALHOST)) || probe(IpAddr::V6(Ipv6Addr::LOCALHOST))
}

/// Reads a path from a local dev server over plain HTTP. Probes both loopback
/// families because the server may bind `127.0.0.1`, `[::1]` or the wildcard.
/// Returns the body of a 2xx response.
pub fn http_get_local(port: u16, path: &str) -> Option<String> {
    for host in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ] {
        let Ok(mut stream) =
            TcpStream::connect_timeout(&SocketAddr::new(host, port), Duration::from_millis(300))
        else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
        );
        if stream.write_all(request.as_bytes()).is_err() {
            continue;
        }
        let mut raw = Vec::new();
        if stream.read_to_end(&mut raw).is_err() {
            continue;
        }
        if let Some(body) = http_response_body(&raw) {
            return Some(body);
        }
    }
    None
}

fn http_response_body(raw: &[u8]) -> Option<String> {
    let split = raw.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..split]).ok()?;
    let mut lines = head.split("\r\n");
    let code = lines
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if !(200..300).contains(&code) {
        return None;
    }
    let mut chunked = false;
    let mut length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        } else if name == "content-length" {
            length = value.parse::<usize>().ok();
        }
    }
    let body = &raw[split + 4..];
    if chunked {
        return decode_chunked(body).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    }
    let body = match length {
        Some(len) if len <= body.len() => &body[..len],
        _ => body,
    };
    Some(String::from_utf8_lossy(body).into_owned())
}

fn decode_chunked(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = data.windows(2).position(|window| window == b"\r\n")?;
        let size_text = std::str::from_utf8(&data[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        if data.len() < size {
            return None;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
}

pub fn normalize_domain(raw: &str) -> Result<String, String> {
    let mut domain = raw.trim().to_ascii_lowercase();
    if domain.is_empty() {
        return Err("Domain is required.".into());
    }
    for scheme in ["https://", "http://"] {
        if let Some(rest) = domain.strip_prefix(scheme) {
            domain = rest.to_string();
        }
    }
    if let Some((head, _)) = domain.split_once('/') {
        domain = head.to_string();
    }
    if let Some((head, tail)) = domain.rsplit_once(':') {
        if tail.chars().all(|c| c.is_ascii_digit()) {
            domain = head.to_string();
        }
    }
    if !domain.contains('.') {
        domain.push_str(".test");
    }
    if domain == "test" || !domain.ends_with(".test") {
        return Err("Local domains must end in .test (for example, api.test).".into());
    }
    if domain.len() > 253 {
        return Err("Domain name is too long.".into());
    }
    for label in domain.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err("Domain contains an empty or oversized label.".into());
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err("Domains may only contain a-z, 0-9, dots and dashes.".into());
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err("Domain labels cannot start or end with a dash.".into());
        }
    }
    Ok(domain)
}

pub fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "app".into()
    } else {
        out
    }
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    // CSI: consume until a final byte in the @..~ range.
                    for code in chars.by_ref() {
                        if ('@'..='~').contains(&code) {
                            break;
                        }
                    }
                }
                Some(']') => loop {
                    match chars.next() {
                        None | Some('\u{7}') => break,
                        Some('\u{1b}') => {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                                break;
                            }
                        }
                        _ => {}
                    }
                },
                _ => {}
            }
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out.chars()
        .filter(|ch| *ch == '\t' || *ch == '\n' || !ch.is_control())
        .collect()
}

pub fn open_external(target: &str) -> Result<(), String> {
    if !(target.starts_with("http://") || target.starts_with("https://")) {
        return Err("Only http(s) URLs can be opened.".into());
    }
    Command::new("/usr/bin/open")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not open {target}: {err}"))
}

pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{} does not exist.", path.display()));
    }
    Command::new("/usr/bin/open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not open {}: {err}", path.display()))
}

pub fn run_admin(script: &str) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!(
        "nodevan-admin-{}.sh",
        uuid::Uuid::new_v4().simple()
    ));
    let body = format!("#!/bin/sh\nset -e\n{script}\n");
    fs::write(&tmp, body).map_err(|err| format!("Could not write helper script: {err}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700));
    }
    let quoted = shell_quote(&tmp.to_string_lossy());
    let applescript = format!(
        "do shell script \"/bin/sh {}\" with administrator privileges",
        escape_applescript(&quoted)
    );
    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(applescript)
        .output()
        .map_err(|err| format!("Could not request administrator access: {err}"))?;
    let _ = fs::remove_file(&tmp);
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.to_ascii_lowercase().contains("cancel") {
            Err("Administrator access was cancelled.".into())
        } else {
            Err(format!(
                "Administrator command failed: {}",
                stderr.trim().replace('\n', " ")
            ))
        }
    }
}

fn escape_applescript(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn shell_quote(raw: &str) -> String {
    format!("'{}'", raw.replace('\'', "'\\''"))
}

pub fn dns_resolver_installed(dns_port: u16) -> bool {
    fs::read_to_string("/etc/resolver/test")
        .map(|body| body.contains("127.0.0.1") && body.contains(&dns_port.to_string()))
        .unwrap_or(false)
}

pub fn ca_trusted(ca: &Path) -> bool {
    if !ca.exists() {
        return false;
    }
    Command::new("/usr/bin/security")
        .args(["verify-cert", "-c"])
        .arg(ca)
        .args(["-p", "ssl"])
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

pub fn install_resolver(dns_port: u16) -> Result<(), String> {
    run_admin(&format!(
        "mkdir -p /etc/resolver\nprintf '# Generated by Nodevan\\nnameserver 127.0.0.1\\nport {dns_port}\\n' > /etc/resolver/test\nchmod 644 /etc/resolver/test"
    ))
}

pub fn remove_resolver() -> Result<(), String> {
    run_admin("rm -f /etc/resolver/test")
}

pub fn trust_ca(ca: &Path) -> Result<(), String> {
    if !ca.exists() {
        return Err(
            "The Nodevan local CA does not exist yet. Start Caddy and add a site first.".into(),
        );
    }
    run_admin(&format!(
        "/usr/bin/security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain {}",
        shell_quote(&ca.to_string_lossy())
    ))
}

/// Finds the process listening on a TCP port (first listener).
pub fn port_owner(port: u16) -> Option<(u32, String)> {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .output()
        .ok()?;
    parse_lsof_owner(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_lsof_owner(output: &str) -> Option<(u32, String)> {
    let mut pid = None;
    let mut name = None;
    for line in output.lines() {
        if let Some(value) = line.strip_prefix('p') {
            pid = value.parse::<u32>().ok();
        } else if let Some(value) = line.strip_prefix('c') {
            name = Some(value.trim().to_string());
        }
        if let (Some(pid), Some(name)) = (pid, &name) {
            return Some((pid, name.clone()));
        }
    }
    pid.map(|pid| (pid, "process".to_string()))
}

pub fn process_command_line(pid: u32) -> Option<String> {
    let output = Command::new("/bin/ps")
        .args(["-o", "command=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub fn process_cwd(pid: u32) -> Option<String> {
    let output = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix('n').map(str::to_string))
}

pub fn signal_pid(pid: u32, signal: i32) {
    unsafe {
        libc::kill(pid as i32, signal);
    }
}

pub fn signal_group(pid: u32, signal: i32) {
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

pub fn process_alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

pub async fn terminate_group(pid: u32) {
    signal_group(pid, libc::SIGTERM);
    for _ in 0..20 {
        if !process_alive(pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if process_alive(pid) {
        signal_group(pid, libc::SIGKILL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_domains() {
        assert_eq!(normalize_domain("Store-API").unwrap(), "store-api.test");
        assert_eq!(
            normalize_domain("https://store-api.test/admin").unwrap(),
            "store-api.test"
        );
        assert_eq!(
            normalize_domain("store-api.test:443").unwrap(),
            "store-api.test"
        );
        assert!(normalize_domain("example.com").is_err());
        assert!(normalize_domain("bad_domain.test").is_err());
    }

    #[test]
    fn strips_terminal_colors() {
        let input = "\u{1b}[32mINFO\u{1b}[0m ready\r\n";
        assert_eq!(strip_ansi(input), "INFO ready\n");
    }

    #[test]
    fn slugs_names() {
        assert_eq!(slugify("@acme/Store API"), "acme-store-api");
    }

    #[test]
    fn quotes_shell_arguments() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn reports_wildcard_listeners_as_busy() {
        // A listener on 0.0.0.0 still allows a loopback bind on macOS, but the
        // port must be treated as taken so sites do not silently drift.
        let listener = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(!is_port_free(port));
    }

    #[test]
    fn reports_ipv6_only_listeners_as_open() {
        // Vite (and anything else listening on `localhost`) can bind `[::1]`
        // only; that must count as up, otherwise the site stays "starting".
        let Ok(listener) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) else {
            return; // Host without IPv6 loopback.
        };
        let port = listener.local_addr().unwrap().port();
        assert!(port_open(port));
        assert!(!is_port_free(port));
    }

    #[test]
    fn finds_the_process_owning_a_port() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (pid, name) = port_owner(port).expect("listener owner");
        assert_eq!(pid, std::process::id());
        assert!(!name.is_empty());
    }

    #[test]
    fn parses_port_owner() {
        assert_eq!(
            parse_lsof_owner("p4321\ncsome-server\np9999\n"),
            Some((4321, "some-server".to_string()))
        );
        assert_eq!(parse_lsof_owner(""), None);
    }

    #[test]
    fn parses_listening_ports() {
        let output = "p1234\nfcwd\n\u{2f}\nn*:24678\np5678\nn127.0.0.1:9000\nn[::1]:9001\nnbad\n";
        assert_eq!(
            parse_lsof_ports(output),
            vec![
                ("*".to_string(), 24678),
                ("127.0.0.1".to_string(), 9000),
                ("::1".to_string(), 9001),
            ]
        );
    }

    #[test]
    fn picks_the_wifi_address_for_lan_sharing() {
        let output = "lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384\n\
\tinet 127.0.0.1 netmask 0xff000000\n\
\tinet6 ::1 prefixlen 128\n\
en5: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\
\tinet 10.0.0.9 netmask 0xffffff00 broadcast 10.0.0.255\n\
en0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\
\tinet 192.168.1.229 netmask 0xffffff00 broadcast 192.168.1.255\n";
        assert_eq!(parse_lan_ip(output), Some("192.168.1.229".to_string()));
    }

    #[test]
    fn falls_back_to_the_first_non_loopback_address() {
        let output = "lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384\n\
\tinet 127.0.0.1 netmask 0xff000000\n\
en7: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\
\tinet 192.168.50.4 netmask 0xffffff00 broadcast 192.168.50.255\n";
        assert_eq!(parse_lan_ip(output), Some("192.168.50.4".to_string()));
        assert_eq!(parse_lan_ip(""), None);
    }

    #[test]
    fn reads_http_bodies_with_and_without_length() {
        let fixed = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhelloextra";
        assert_eq!(http_response_body(fixed).as_deref(), Some("hello"));
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
        assert_eq!(http_response_body(chunked).as_deref(), Some("hello"));
        assert_eq!(http_response_body(b"HTTP/1.1 404 Not Found\r\n\r\n"), None);
    }

    #[test]
    fn detects_user_databases_in_data_folder() {
        let dir = std::env::temp_dir().join(format!(
            "nodevan-mysql-data-{}",
            uuid::Uuid::new_v4().simple()
        ));
        for schema in ["mysql", "performance_schema", "sys"] {
            fs::create_dir_all(dir.join(schema)).unwrap();
        }
        assert!(!mysql_data_has_user_databases(&dir));
        fs::create_dir_all(dir.join("store_api")).unwrap();
        assert!(mysql_data_has_user_databases(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_dbngin_engine_and_prefers_mysql() {
        let root =
            std::env::temp_dir().join(format!("nodevan-dbngin-{}", uuid::Uuid::new_v4().simple()));
        for (engine, version) in [("mariadb", "10.11"), ("mysql", "8.0.33")] {
            let bin = root.join(engine).join(version).join("bin");
            fs::create_dir_all(&bin).unwrap();
            let exe = bin.join("mysqld");
            fs::write(&exe, b"binary").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let found = find_dbngin_mysql_in(&root, &["mysqld"]).unwrap();
        assert!(found.to_string_lossy().contains("/mysql/8.0.33/bin/mysqld"));
        let _ = fs::remove_dir_all(root);
    }
}
