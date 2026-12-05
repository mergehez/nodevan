# Nodevan — agent notes

This project is a **Tauri v2 + React** macOS menu-bar app. The repository-level
Electrobun/Vue notes do not apply here.

## Stack

- Frontend: React 19, TypeScript, Tailwind CSS v4, Lucide icons, Vite.
- Shell: Tauri v2 (Rust), `tray-icon`, `tauri-plugin-dialog`.
- Sidecars: Caddy and Mailpit (`src-tauri/binaries/`), plus a user-provided
  MySQL/MariaDB binary.
- No Node runtime in the backend: DNS, proxying config and supervision are Rust.

## Commands

```bash
npm install
npm run fetch:sidecars       # required before `tauri dev` / bundle
npm run tauri dev
npm run build                # tsc + Vite production build
npm test                     # Vitest (frontend utilities)
cargo test                   # in src-tauri
cargo fmt                    # in src-tauri
npm run tauri build -- --debug --bundles app   # packaging check
npm run app                  # rebuild + reinstall + relaunch the app you run
```

## After every change: rebuild the app you run

The copy used day to day is the **release bundle**
`src-tauri/target/release/bundle/macos/Nodevan.app`, not `tauri dev`. Any code
change (Rust, React, sidecars) is invisible until it is rebuilt, so finish every
task by rebuilding and relaunching it — do not stop at `tauri dev`.

```bash
npm run app                 # tests -> build -> bundle -> replace install -> relaunch
npm run app -- --skip-tests # only when tests were just run
npm run app -- --install    # also create /Applications/Nodevan.app
```

`scripts/rebuild-app.mjs` quits the running app first (its Caddy/Mailpit sidecars
run from inside the bundle, and replacing a running executable can fail), runs
`npm test`, `cargo fmt`/`cargo test`, `npm run build`, then
`npm run tauri build -- --bundles app`. If a copy is installed elsewhere (e.g.
`/Applications/Nodevan.app`) it is replaced with `ditto`; otherwise the bundle is
launched in place. Pass `--debug`, `--no-install` or `--no-launch` to change that.
Build the steps by hand only when the script itself is broken.

- The CLI (`bin/nodevan.js`) needs no rebuild: `/opt/homebrew/bin/nodevan` links
  straight to the repo file, but it only talks to a **running** app.

## Rules
- after every change, rebuild and relaunch the release bundle — see “After every
  change: rebuild the app you run” above
- create tests for every new feature or bug
- commit with a clear and short message, no description unless necessary. do not batch multiple unrelated changes in one commit
- always review and test your code before pushing to the main branch
- if something is unclear, ask for clarification before proceeding
- if something seems wrong or unexpected, report it immediately


## Invariants

- Two windows share the same React UI: `main` is the 550×800 frameless,
  transparent, always-on-top popover that hides on focus loss; `app` is the
  regular 760×840 resizable window opened from Finder/Dock. The app window sets
  `data-window="app"` on `<html>` (wider dialogs via `index.css`) and runs at
  webview zoom 1.25 so the compact type stays readable.
- If you add a native picker, wrap it with `api.setSuppressHide(true/false)` so
  the popover does not disappear.
- `RunEvent::Ready`/`RunEvent::Reopen` open the `app` window; showing it switches
  the activation policy to Regular (Dock icon + Cmd+Tab), while closing or
  hiding it returns to Accessory. The menu-bar popover has an "Open window"
  button for the same action.
- `LSUIElement` lives in `src-tauri/Info.plist`; do not add a Dock icon there —
  the Dock presence is driven at runtime by the activation policy.
- Rust command arguments are camelCase on the JS side (`invoke(cmd, { siteId })`).
- Cross-boundary shapes are serialized camelCase. Keep `src/types.ts` and the
  Rust `Serialize` structs in sync.
- Logs are capped at 500 lines per source in Rust; the UI merges by monotonic
  `seq`. Do not drop the `seq` field.
- Sites run in their own process group via `/bin/zsh -lc`; always terminate the
  group, not only the shell PID. Running group PIDs are persisted to
  `site-pids.json`; boot kills leftovers whose cwd is inside the site folder,
  and `sites::start` refuses to spawn while `shutting_down`.
- The site start environment includes
  `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS=<domain>`; keep it when changing the
  process spawn so Vite accepts `.test` hosts.
- The Caddyfile is generated from running sites and reloaded through
  `http://127.0.0.1:2019/load`. Apply it after every site start/stop change.
- HMR: `sites.rs` asks the dev server itself. Once the site port answers, it
  fetches `/@vite/client` and reads `const hmrPort = …;`: `null` means HMR uses
  the page origin and Caddy already proxies it; a number means a separate HMR
  server (Vite middleware mode). Listener addresses are not used, because Vite 8
  binds that WebSocket on the **wildcard** address where Caddy cannot take the
  same port, and project APIs also sit on extra wildcard ports. `build_caddyfile`
  keeps everything on the site origin: it replaces `/@vite/client` with a shim
  that re-dials the page origin (the real client is proxied through
  `?nodevan=direct`), and routes the `vite-hmr`/`vite-ping` WebSocket protocols
  to `localhost:<hmr>`. The same routes are added to the exposed site's LAN
  listener. No extra Caddy listener or certificate is created, so HMR cannot fail
  the reload. Readiness probes both loopback families so an IPv6-only dev server
  still counts as running. DNS intentionally answers A only (no AAAA) so browsers
  use 127.0.0.1 for `.test`. Sites auto-start oldest-first for a stable port.
- All Caddy upstreams (`.test` routes, expose, HMR bridges) use `localhost:<port>`
  rather than `127.0.0.1` — Vite started with the default host listens on `[::1]`
  only, so a hard-coded IPv4 upstream answers 502.
- Mailpit and MySQL restart themselves up to three times (1–3 s backoff) when
  they exit while running; a manual start or stop resets the counter. Caddy is
  excluded and uses the cascade below.
- If Caddy exits unexpectedly, the service supervisor calls `sites::stop_all`
  so no dev server keeps running without a proxy; an explicit Caddy stop or
  restart does not cascade. Those ids are kept in `Inner.resume_sites` and
  restarted automatically once Caddy is ready again.
- One site at a time may set `exposed`; the Caddyfile then adds an HTTPS listener
  on `settings.exposePort` (site address = LAN IP, `tls internal`) without the
  loopback guard. Keep that guard on the `.test` virtual hosts. Exposing requires
  a LAN IP and a free port; `export_ca` copies the CA for phone installation.
- Public tunnels live in `tunnel.rs`: one at a time, `cloudflared` downloaded to
  `data_dir/bin` on first use, URL parsed from stderr, stopped with the site,
  the app, or a new tunnel. Keep `--http-host-header <domain>` so Vite accepts it.
- `settings.editor` holds a command, absolute path or `.app` bundle; when empty,
  `support::resolve_editor` picks VS Code and then VS Code Insiders. The resolved
  label travels as `AppState.editorLabel` and drives the site “…” menu.
- Keep the Rust core lean and the bundle small; avoid new heavyweight crates.
- The CLI (`bin/nodevan.js`) talks to `src-tauri/src/control.rs` over
  `/tmp/nodevan-<uid>.sock` (0600). Keep the JSON-line request/response
  methods and the CLI command names in sync. Agents rely on `--json` output
  being stable.
- Brand colors: purple `#554293` with lavender `#DCD9EE` lettering for the mark,
  amber `#D88300` for primary actions, muted teal `#5FA8A0` for running states,
  slate blue `#7C9CC7` for TLS/proxy. App/tray art lives in `src-tauri/icons/`;
  regenerate the tray icon with `scripts/make-tray-icons.sh`. The tray is a
  template image, so macOS controls its color — no active variant.

## Gotchas

- `tauri::async_runtime::spawn` is required when spawning from the synchronous
  setup hook. `tokio::spawn` panics without a reactor context.
- macOS allows non-root processes to bind ports < 1024 only on the wildcard
  address (`0.0.0.0`), not on `127.0.0.1`. Caddy binds wildcard and each route
  rejects non-loopback clients with a 403. Port checks for Caddy must therefore
  probe `0.0.0.0`, not loopback; other services still bind loopback.
- Sidecars left by a force-quit are reclaimed at boot by sweeping the service
  ports and killing owners whose command line contains `nodevan-mysql.sock` or
  the Nodevan bundle path. `dbngin_mysql_running` ignores our own socket so a
  Nodevan mysqld on DBngin's datadir is never reported as DBngin.
- MySQL is intentionally not bundled; resolve `mysqld`/`mariadbd` from settings,
  the app bundle, `$PATH`, or DBngin's `/Users/Shared/DBngin/mysql/*/bin`.
  `settings.mysqlDataDir` may point at DBngin's data folder; never initialize a
  custom data folder that already has data, and never run two servers on it.
- `ca_server.rs` serves only `nodevan-ca.crt` over HTTP on `expose_port + 1` so
  phones can install the CA by scanning a QR; never serve anything else.
- `/etc/resolver/test` and CA trust operations require administrator access and
  must go through `support::run_admin`.
