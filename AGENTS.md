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

## Invariants

- The popover is 420×580, frameless, transparent, always-on-top and hidden on
  focus loss. If you add a native picker, wrap it with
  `api.setSuppressHide(true/false)` so the window does not disappear.
- `LSUIElement` lives in `src-tauri/Info.plist`; do not add a Dock icon.
- Rust command arguments are camelCase on the JS side (`invoke(cmd, { siteId })`).
- Cross-boundary shapes are serialized camelCase. Keep `src/types.ts` and the
  Rust `Serialize` structs in sync.
- Logs are capped at 500 lines per source in Rust; the UI merges by monotonic
  `seq`. Do not drop the `seq` field.
- Sites run in their own process group via `/bin/zsh -lc`; always terminate the
  group, not only the shell PID.
- The Caddyfile is generated from running sites and reloaded through
  `http://127.0.0.1:2019/load`. Apply it after every site start/stop change.
- Keep the Rust core lean and the bundle small; avoid new heavyweight crates.
- The CLI (`bin/nodevan.js`) talks to `src-tauri/src/control.rs` over
  `/tmp/nodevan-<uid>.sock` (0600). Keep the JSON-line request/response
  methods and the CLI command names in sync. Agents rely on `--json` output
  being stable.
- Brand colors: amber `#D88300` for primary/brand, muted teal `#5FA8A0` for
  running states, slate blue `#7C9CC7` for TLS/proxy. App/tray art lives in
  `src-tauri/icons/`; regenerate tray icons with `scripts/make-tray-icons.sh`.
  The active tray icon uses the lighter amber `#EEA033`.

## Gotchas

- `tauri::async_runtime::spawn` is required when spawning from the synchronous
  setup hook. `tokio::spawn` panics without a reactor context.
- macOS allows non-root processes to bind ports < 1024 only on the wildcard
  address (`0.0.0.0`), not on `127.0.0.1`. Caddy binds wildcard and each route
  rejects non-loopback clients with a 403. Port checks for Caddy must therefore
  probe `0.0.0.0`, not loopback; other services still bind loopback.
- MySQL is intentionally not bundled; resolve `mysqld`/`mariadbd` from settings,
  the app bundle, `$PATH`, or DBngin's `/Users/Shared/DBngin/mysql/*/bin`.
- `/etc/resolver/test` and CA trust operations require administrator access and
  must go through `support::run_admin`.
