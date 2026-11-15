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
```

## Rules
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
  group, not only the shell PID.
- The site start environment includes
  `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS=<domain>`; keep it when changing the
  process spawn so Vite accepts `.test` hosts.
- The Caddyfile is generated from running sites and reloaded through
  `http://127.0.0.1:2019/load`. Apply it after every site start/stop change.
- HMR: `sites.rs` detects the extra listening port in the site's process group
  and `build_caddyfile` adds an HTTPS listener on `https://<domain>:<hmr>` bound
  to 127.0.0.1 and, for the exposed site, on `https://<lan-ip>:<hmr>` bound to the
  LAN IP. Both proxy to `[::1]:<hmr>` (the dev server's wildcard). Because the
  dev server keeps ::1, DNS intentionally answers A only (no AAAA) so browsers
  use 127.0.0.1 for `.test`. Sites auto-start oldest-first for a stable port.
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
- MySQL is intentionally not bundled; resolve `mysqld`/`mariadbd` from settings,
  the app bundle, `$PATH`, or DBngin's `/Users/Shared/DBngin/mysql/*/bin`.
  `settings.mysqlDataDir` may point at DBngin's data folder; never initialize a
  custom data folder that already has data, and never run two servers on it.
- `ca_server.rs` serves only `nodevan-ca.crt` over HTTP on `expose_port + 1` so
  phones can install the CA by scanning a QR; never serve anything else.
- `/etc/resolver/test` and CA trust operations require administrator access and
  must go through `support::run_admin`.
