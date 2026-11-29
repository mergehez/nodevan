# Nodevan

```text
  _   _           _                     
 | \ | | ___   __| | _____   ____ _ _ __
 |  \| |/ _ \ / _` |/ _ \ \ / / _` | '_ \
 | |\  | (_) | (_| |  __/\ V / (_| | | | |
 |_| \_|\___/ \__,_|\___| \_/ \__,_|_| |_|
  Local Node.js Development Environment
```

A compact macOS menu-bar dev suite for Node.js, inspired by Laravel Herd. Nodevan gives local projects `.test` domains with HTTPS, runs Caddy / Mailpit / MySQL, supervises dev servers, and streams their logs — all from a 550×800 popover plus a roomier 760×840 app window.

> Migrating from the working title? On first launch Nodevan renames
> `~/Library/Application Support/NodeHerd` to `.../Nodevan`, preserving settings,
> sites, certificates and databases.

```
menu bar icon → 550×800 popover → Tauri IPC → Rust core
                                                ├─ Caddy sidecar + admin API
                                                ├─ Mailpit sidecar
                                                ├─ MySQL server
                                                ├─ local DNS (UDP :1053)
                                                ├─ Node dev-server supervisor
                                                └─ 500-line log ring buffers
```

## Features

- **Menu-bar first.** `LSUIElement` hides the app from the Dock and App Switcher. Left-click the tray icon to toggle the popover; it hides when it loses focus. Right-click for a quick menu.
- **`.test` domains.** A tiny UDP DNS responder answers every `*.test` A/AAAA query with `127.0.0.1`; a one-click onboarding action installs `/etc/resolver/test`.
- **Trusted local HTTPS.** Caddy issues certificates with `tls internal`; the app can install Caddy's root CA into the system keychain.
- **Dynamic routing.** Every start/stop rewrites the Caddyfile and reloads Caddy through its admin API at `127.0.0.1:2019`.
- **Service control.** Start, stop and restart Caddy and Mailpit; MySQL can be started when a server binary is available.
- **Site registry.** Per-folder config in `sites.json`, automatic framework detection, port assignment in the 4100–4200 range, and a deterministic start command with `{port}` substitution.
- **Live logs.** stdout/stderr are read line-by-line, ANSI-stripped, retained in a 500-line ring buffer, and streamed to the UI with Tauri events.
- **Compact dark UI.** React + Tailwind CSS + Lucide icons, with a collapsible, drag-resizable terminal drawer.

## Requirements

- macOS 11 or newer (Apple Silicon or Intel)
- Node.js 20+
- Rust stable + Xcode Command Line Tools
- Optional: `brew install mysql` for the database service

## Brand palette

| Role | Color |
| --- | --- |
| Brand | Purple `#554293` (mark `#DCD9EE`) |
| Primary actions | Amber `#D88300` |
| Running / success | Muted teal `#5FA8A0` |
| TLS / proxy | Slate blue `#7C9CC7` |
| Base | Slate ink `#0F172A` |
| Warnings / plain HTTP | Signal amber `#F59E0B` |

The app icon is a purple squircle with the hand-drawn `nv` mark in lavender; the
tray uses a template image so macOS picks the menu-bar color.

## Getting started

```bash
npm install
npm run fetch:sidecars     # downloads Caddy + Mailpit for the current arch
npm run tauri dev
```

`fetch:sidecars` downloads the latest GitHub release for your architecture and writes:

```
src-tauri/binaries/caddy-aarch64-apple-darwin
src-tauri/binaries/mailpit-aarch64-apple-darwin
```

Use `npm run fetch:sidecars -- --force` to refresh them.

### First-run onboarding

Open **Settings → Local development**:

1. **Install the DNS resolver** (asks for your macOS password once).
   It writes `/etc/resolver/test` pointing at `127.0.0.1:1053`.
2. **Trust the HTTPS certificate** after Caddy has issued its first certificate
   (start Caddy and add a site first). Without this, browsers show a warning.

Caddy and Mailpit start automatically on launch by default. Membership in the
system Keychain is only needed for trusting the local CA; Nodevan itself runs
as your user.

> **Low ports on macOS:** non-root processes may only bind ports below 1024 on
> the wildcard address. Caddy therefore listens on `0.0.0.0` for 80/443, and
> every generated route rejects non-loopback clients with a 403. macOS may ask
> whether Caddy can accept incoming connections; denying is safe because only
> loopback clients are served.

> Laravel Herd also owns `.test` and port 1053. Run one local dev suite at a
> time, or give Nodevan different ports in Settings.

## Adding a site

Click **Add**, choose a project folder, and Nodevan inspects it:

- framework (`Next.js`, `Nuxt`, `Vite + React`, `Astro`, `SvelteKit`, …)
- package manager from lockfiles (`npm`, `pnpm`, `yarn`, `bun`)
- a start command with a `{port}` placeholder
- Node version from the login shell

Detected commands:

| Project      | Command                                  |
| ------------ | ---------------------------------------- |
| Next.js      | `<pm> run dev -- -p {port}`              |
| Nuxt         | `<pm> run dev -- --port {port}`          |
| Vite / Astro | `<pm> run dev -- --port {port} --strictPort` |
| Remix        | `<pm> run dev -- --port {port}`          |
| Generic      | `<pm> run dev` (with `PORT` env var set) |
| No package.json | `node --watch .`                      |

The process is launched through `/bin/zsh -lc` in its own process group so
`npm`/`pnpm` child trees can be terminated reliably. A supervisor marks the site
running once the assigned port accepts connections, and flags crashes or
60-second readiness timeouts. Stopping a site removes its Caddy route.

## Vite and `.test` hosts

Nodevan injects `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS=<site-domain>` into every
dev-server process. Vite 6+/8 therefore accepts the `.test` Host header without
editing `vite.config.ts`. Restart a site once after upgrading so its process gets
the variable.

## Services

| Service   | Default ports | Notes |
| --------- | ------------- | ----- |
| Caddy     | 80 / 443 (configurable) | Admin API on `127.0.0.1:2019`; local CA stored in app data |
| Mailpit   | SMTP 1025, UI 8025 | Web UI opens from the service row |
| MySQL     | 3306 | Initialized with `mysqld --initialize-insecure` (or `mariadb-install-db`); socket at `/tmp/nodevan-mysql.sock` |
| Local DNS | UDP 1053 | Answers A/AAAA for `*.test`; other names return NXDOMAIN |

MySQL is not bundled. Nodevan auto-detects DBngin engines
(`/Users/Shared/DBngin/mysql/*/bin`), Homebrew/`$PATH`, or a custom binary in
**Settings → Tools → MySQL**. Data lives in
`~/Library/Application Support/Nodevan/mysql-data` unless you point **MySQL data
folder** at another datadir.

The managed server listens only on `127.0.0.1` and is initialized with a local
development account: **user `root`, empty password**. If DBngin's MySQL is
already running on 3306, Nodevan shows that in the service row; stop it in
DBngin first or change Nodevan's MySQL port.

## Hot reload

Vite's HMR server listens on its own port (24678 in AdonisJS-style setups).
Nodevan detects that listener inside the site's process group and publishes the
same domain on that port through Caddy — loopback bound, internal TLS, proxying
to the HMR server — so the browser's `wss://<domain>:<port>` connection is
accepted. HMR works on `.test` domains without editing `vite.config.ts`.

Only one site at a time can own a fixed HMR port, so sites are started
oldest-first and the same site keeps it across launches.

Phones get HMR too: when a site is exposed, Nodevan also bridges the HMR port on
the LAN address (`https://<lan-ip>:<hmr-port>`). The websocket only succeeds once
the phone trusts Nodevan's CA, so install it from the QR in the share dialog.
Tunnel URLs still have no HMR (Cloudflare routes only 443).

### Testing on your phone (LAN)

Open a running site's “…” menu and choose **Expose to devices in LAN**. Caddy
adds an HTTPS listener on the expose port (**Settings → Ports → Expose**, default
8090) at `https://<lan-ip>:8090`, signed by Nodevan's internal CA, with the
loopback-only guard removed. A dialog shows the URL and a QR code so you can scan
it from a phone; **Copy LAN URL** in the menu puts it on the clipboard.

Only one site is exposed at a time; exposing another site moves it. The public
`.test` routes keep rejecting non-loopback clients, and exposure survives
restarts until you turn it off.

Because the listener is HTTPS, the page is a **secure context**, so
`crypto.randomUUID`, service workers and similar APIs work. The certificate is
signed by Nodevan's local CA, so the browser shows a warning. Installing the CA
is optional: either tap **Advanced → Proceed**, or scan the **HTTPS certificate**
QR in the share dialog, which downloads `nodevan-ca.crt` over the LAN from a
tiny HTTP endpoint (port `expose_port + 1`, serving only that file). Install it
under *Settings → Security → Encryption & credentials → Install a certificate →
CA certificate* (iOS: install the profile, then enable it under *General → About
→ Certificate Trust Settings*). With the CA installed the page is warning-free
and phone hot reload works.

### Public tunnels (cloudflared)

The share dialog can also open a Cloudflare quick tunnel, which gives you a
public `https://….trycloudflare.com` URL that works on any network, including
cellular. Nodevan downloads the official `cloudflared` build into
`~/Library/Application Support/Nodevan/bin/` on first use (no Cloudflare account
needed) and manages the process for you. Override the binary in
**Settings → Tools → cloudflared`.

Quick tunnels are public while running, get a new URL on every start, and are
meant for short testing sessions. Requests are forwarded to the site with its
`.test` Host header, so Vite accepts them; app-generated absolute URLs still come
from your own `APP_URL`, so set that to the tunnel URL if your framework
redirects.

### Editor integration

Each site's “…” menu can open the project folder in an editor. Nodevan
auto-detects VS Code, then VS Code Insiders (app bundle or CLI) and uses the
first one found. Set **Settings → Editor** to any command on `PATH`, an absolute
binary path, or an `.app` bundle. When no editor is configured the menu entry is
hidden.

### Reusing DBngin's databases

Nodevan reads DBngin's engine list
(`~/Library/Application Support/com.tinyapp.DBngin/Data/DBEngines.plist`). When
Nodevan's own `mysql-data` folder has no databases yet, it adopts the DBngin data
folder for the matching port on first launch, so existing databases keep working.
You can change or clear that folder in **Settings → Tools → MySQL data folder**.
Only one server may use a data folder at a time: stop DBngin's MySQL before
starting Nodevan's, and vice versa.

## Where things live

```
~/Library/Application Support/Nodevan/
├── settings.json      ports, binary overrides, startup behavior
├── sites.json         registered sites (config only)
├── Caddyfile          generated on every route change
├── nodevan-root-ca.pem / nodevan-root-ca.key   branded CA aliases
├── caddy/             Caddy storage + local CA (CN: Nodevan Local Development CA)
├── mailpit/           Mailpit database
└── mysql-data/        MySQL data directory (unless a shared folder is set)
```

Logs are memory-only and reset when the app quits.

## CLI for agents

Nodevan ships a CLI that talks to the running app over a local Unix socket, so AI
agents get real state and actions instead of editing JSON files.

```bash
npm link
# If your shell cannot find the commands:
# export PATH="$(npm prefix -g)/bin:$PATH"

nodevan --version
nvan --version
nodevan help
```

The socket is `/tmp/nodevan-<uid>.sock` with mode `0600`; both commands point to
the same client.

### Common commands

```bash
nodevan app start                 # launch the app and wait for the socket
nodevan status --json             # full app / services / sites state
nodevan doctor --json             # diagnostics for support and agents

nodevan park ~/code/store-api --start
nodevan list --json
nodevan logs store-api.test --json --follow
nodevan edit store-api.test --port 4200 --domain store-api.test
nodevan editor store-api.test     # open the project folder in your editor
nodevan tunnel store-api.test     # public cloudflared URL
nodevan sites stop store-api.test
nodevan sites remove store-api.test

nodevan services restart caddy
nodevan services logs mailpit --follow

nodevan open store-api.test       # open https://store-api.test
nodevan open                      # show the popover
nodevan trust                     # install the local CA
nodevan app quit
```

Aliases: `p` → `park`, `l` → `link`, `ls` → `list`, `o` → `open`, plus
`unpark`/`unlink`.

Every command has its own help page, so agents can inspect one command without
reading the whole overview:

```bash
nodevan help
nodevan help sites add
nodevan list --help
nodevan sites add --help
```

`--help` works before or after the command and never contacts the app. Unknown
commands and actions exit `2` and suggest the closest match.

### JSON and exit codes

`--json` prints the command result directly on stdout and errors as:

```json
{"ok":false,"error":{"code":"not_found","message":"No site matches 'api'."}}
```

Exit codes: `0` success, `2` usage, `3` app unreachable, `4` not found, `5`
operation failed, `6` unsupported. `logs --follow --json` emits one JSON object
per line (NDJSON).

The control protocol is newline-delimited JSON over the Unix socket:
`{"id":1,"method":"status","params":{}}` →
`{"id":1,"ok":true,"result":{...}}`. `secure`/`unsecure` and `isolate`/`use`
currently return `unsupported` until those backend features exist.

## Build

```bash
npm run build            # typecheck + Vite production build
npm run tauri build      # .app + .dmg in src-tauri/target/release/bundle
```

Sidecars must exist for the target triple before bundling. The release profile
uses LTO, size optimization and symbol stripping to keep the binary compact.

## Troubleshooting

**`https://api.test` does not resolve**
```bash
cat /etc/resolver/test
dscacheutil -q host -a name api.test
scutil --dns | grep -A2 test
```
The resolver file should contain `nameserver 127.0.0.1` and `port 1053`. Reinstall
it from Settings if the DNS port changed.

**Caddy cannot bind 80/443**
macOS can deny loopback binds to low ports. Nodevan binds the wildcard
address for Caddy, so this usually means the port is genuinely occupied (for
example by Laravel Herd or another web server). Quit that server or switch to
high ports (8080/8443) in Settings; URLs then include the port suffix.

**Browser warns about the certificate**
Trust the Caddy CA from Settings. If "No CA yet" is shown, start Caddy and add a
site first, then revisit Settings.

**Port already in use**
Each site records its port in `sites.json`. Stop the conflicting process or edit
the site after stopping it. MySQL may already be running from Homebrew or
DBngin (DBngin's server is detected and called out in the error message).

**A dev server survives after quitting**
Processes are started in new process groups and receive SIGTERM then SIGKILL on
quit. If a third-party wrapper detaches itself, find it with
`lsof -nP -iTCP:<port> -sTCP:LISTEN`.

## Project layout

```
src/                      React + Tailwind UI
  components/             Header, services, sites, log drawer, modals
  hooks/useNodevan.ts        Tauri events, app state, log fan-in
  lib/api.ts              typed invoke() bridge
src-tauri/src/
  lib.rs                  builders, window behavior, command registration
  tray.rs                 tray icon, menu, popover positioning
  state.rs                shared state, persistence views, shutdown
  sites.rs                registry, port allocation, supervisor, detection
  services.rs             Caddy/Mailpit/MySQL lifecycle + Caddyfile builder
  dns.rs                  dependency-free DNS responder
  settings.rs, paths.rs   config + app-data layout
  support.rs              binary discovery, admin helpers, ANSI stripping
  logbuf.rs               500-line ring buffers
scripts/fetch-sidecars.mjs
```

## Known limitations

- Caddy listens on the wildcard address so it can use 80/443 as a non-root
  process on macOS; generated routes reject non-loopback clients with a 403.
  Full LAN access is intentionally not supported.
- Crashed dev servers are reported but not auto-restarted.
- MySQL initialization is orchestrated, not bundled.
- There is no site-edit UI yet (`update_site` exists in the backend).
