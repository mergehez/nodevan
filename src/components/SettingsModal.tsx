import { useState } from "react";
import {
  Database,
  FolderOpen,
  Globe2,
  LockKeyhole,
  LogOut,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import type { AppState, Settings } from "../types";
import { api, pickBinary, pickDirectory } from "../lib/api";
import { cn, shortenPath } from "../lib/format";
import {
  Badge,
  Button,
  Field,
  IconButton,
  Modal,
  Spinner,
  Toggle,
  inputClass,
} from "./primitives";

type PortKey = "http" | "https" | "dns" | "smtp" | "ui" | "mysql" | "expose";
type BinKey = "caddy" | "mailpit" | "mysql" | "cloudflared";

function parsePort(value: string, label: string) {
  const port = Number(value);
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new Error(`${label} must be between 1 and 65535.`);
  }
  return port;
}

function SetupRow({
  icon,
  title,
  subtitle,
  status,
  tone,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  subtitle: string;
  status: string;
  tone: "neutral" | "green" | "amber" | "rose";
  children?: React.ReactNode;
}) {
  return (
    <div className="flex items-start gap-2 px-2.5 py-2">
      <div className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-md bg-white/[0.035] ring-1 ring-inset ring-white/[0.05] text-zinc-400">
        {icon}
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="text-[10.5px] font-medium text-zinc-200">{title}</span>
          <Badge tone={tone}>{status}</Badge>
        </div>
        <p className="mt-0.5 text-[9.5px] leading-snug text-zinc-400">{subtitle}</p>
      </div>
      {children ? (
        <div className="flex shrink-0 items-center gap-1">{children}</div>
      ) : null}
    </div>
  );
}

export function SettingsModal({
  state,
  onClose,
  onApply,
  onNotice,
}: {
  state: AppState;
  onClose: () => void;
  onApply: (state: AppState) => void;
  onNotice: (level: "info" | "warn" | "error", message: string) => void;
}) {
  const { settings, onboarding, dns } = state;
  const [ports, setPorts] = useState<Record<PortKey, string>>({
    http: String(settings.httpPort),
    https: String(settings.httpsPort),
    dns: String(settings.dnsPort),
    smtp: String(settings.mailpitSmtpPort),
    ui: String(settings.mailpitUiPort),
    mysql: String(settings.mysqlPort),
    expose: String(settings.exposePort),
  });
  const [bins, setBins] = useState<Record<BinKey, string>>({
    caddy: settings.caddyBin ?? "",
    mailpit: settings.mailpitBin ?? "",
    mysql: settings.mysqlBin ?? "",
    cloudflared: settings.cloudflaredBin ?? "",
  });
  const [mysqlDataDir, setMysqlDataDir] = useState(settings.mysqlDataDir ?? "");
  const [editor, setEditor] = useState(settings.editor ?? "");
  const [autoServices, setAutoServices] = useState(settings.autoStartServices);
  const [autoSites, setAutoSites] = useState(settings.autoStartSites);
  const [saving, setSaving] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = async (
    key: string,
    action: () => Promise<AppState>,
    success: string,
    admin = false,
  ) => {
    setBusy(key);
    setError(null);
    if (admin) await api.setSuppressHide(true);
    try {
      const next = await action();
      onApply(next);
      onNotice("info", success);
    } catch (err) {
      setError(typeof err === "string" ? err : "Action failed.");
    } finally {
      if (admin) await api.setSuppressHide(false);
      setBusy(null);
    }
  };

  const browseBinary = async (key: BinKey) => {
    try {
      const picked = await pickBinary(`Choose the ${key} binary`);
      if (picked) setBins((current) => ({ ...current, [key]: picked }));
    } catch (err) {
      setError(String(err));
    }
  };

  const save = async () => {
    setError(null);
    let nextSettings: Settings;
    try {
      nextSettings = {
        httpPort: parsePort(ports.http, "HTTP port"),
        httpsPort: parsePort(ports.https, "HTTPS port"),
        dnsPort: parsePort(ports.dns, "DNS port"),
        mailpitSmtpPort: parsePort(ports.smtp, "Mailpit SMTP port"),
        mailpitUiPort: parsePort(ports.ui, "Mailpit UI port"),
        mysqlPort: parsePort(ports.mysql, "MySQL port"),
        exposePort: parsePort(ports.expose, "Expose port"),
        caddyBin: bins.caddy.trim() || null,
        mailpitBin: bins.mailpit.trim() || null,
        mysqlBin: bins.mysql.trim() || null,
        mysqlDataDir: mysqlDataDir.trim() || null,
        editor: editor.trim() || null,
        cloudflaredBin: bins.cloudflared.trim() || null,
        autoStartServices: autoServices,
        autoStartSites: autoSites,
      };
      if (nextSettings.httpPort === nextSettings.httpsPort) {
        throw new Error("HTTP and HTTPS ports must be different.");
      }
      if (nextSettings.mailpitSmtpPort === nextSettings.mailpitUiPort) {
        throw new Error("Mailpit SMTP and UI ports must be different.");
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      return;
    }

    setSaving(true);
    try {
      const next = await api.saveSettings(nextSettings);
      onApply(next);
      onNotice("info", "Settings saved.");
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Could not save settings.");
    } finally {
      setSaving(false);
    }
  };

  const dnsTone = onboarding.dnsResolverInstalled
    ? dns.running
      ? "green"
      : "amber"
    : "neutral";

  return (
    <Modal
      title="Settings"
      subtitle="Services, ports, trusted HTTPS and startup behavior."
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button variant="primary" onClick={save} disabled={saving}>
            {saving ? <Spinner className="size-3" /> : <ShieldCheck className="size-3" />}
            Save settings
          </Button>
        </>
      }
    >
      <div className="space-y-3.5">
        <section>
          <p className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
            Ports
          </p>
          <div className="grid grid-cols-2 gap-2">
            {(
              [
                ["http", "HTTP"],
                ["https", "HTTPS"],
                ["dns", "Local DNS"],
                ["mysql", "MySQL"],
                ["expose", "Expose (LAN)"],
                ["smtp", "Mailpit SMTP"],
                ["ui", "Mailpit UI"],
              ] as Array<[PortKey, string]>
            ).map(([key, label]) => (
              <Field key={key} label={label}>
                <input
                  value={ports[key]}
                  onChange={(event) =>
                    setPorts((current) => ({
                      ...current,
                      [key]: event.target.value.replace(/[^0-9]/g, ""),
                    }))
                  }
                  inputMode="numeric"
                  className={cn(inputClass, "h-7 font-mono text-[10px]")}
                />
              </Field>
            ))}
          </div>
          <p className="mt-1 text-[9.5px] leading-snug text-zinc-500">
            Ports 80/443 give you clean <span className="text-zinc-400">.test</span>{" "}
            URLs. Other ports are appended to the URL.
          </p>
        </section>

        <section>
          <p className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
            Local development
          </p>
          <div className="divide-y divide-white/[0.05] overflow-hidden rounded-xl border border-white/[0.06] bg-white/[0.018]">
            <SetupRow
              icon={<Globe2 className="size-3" />}
              title="Local DNS responder"
              subtitle={
                dns.error
                  ? dns.error
                  : `Answers *.test with 127.0.0.1 on port ${dns.port}.`
              }
              tone={dnsTone}
              status={
                !onboarding.dnsResolverInstalled
                  ? "Not set up"
                  : dns.running
                    ? "Running"
                    : "Offline"
              }
            >
              {onboarding.dnsResolverInstalled ? (
                <Button
                  variant="ghost"
                  onClick={() =>
                    run("dns-restart", api.restartDns, "DNS responder restarted.")
                  }
                  disabled={busy !== null}
                  className="h-6 px-1.5"
                  title="Restart DNS responder"
                >
                  <RefreshCw className="size-3" />
                </Button>
              ) : null}
              <Button
                variant={onboarding.dnsResolverInstalled ? "secondary" : "primary"}
                onClick={() =>
                  run(
                    "dns-install",
                    api.installDnsResolver,
                    "Resolver installed. Resolution may take a moment.",
                    true,
                  )
                }
                disabled={busy !== null}
                className="h-6"
              >
                {busy === "dns-install" ? (
                  <Spinner className="size-2.5" />
                ) : onboarding.dnsResolverInstalled ? (
                  "Reinstall"
                ) : (
                  "Install"
                )}
              </Button>
              {onboarding.dnsResolverInstalled ? (
                <IconButton
                  label="Remove resolver"
                  onClick={() =>
                    run("dns-remove", api.removeDnsResolver, "Resolver removed.", true)
                  }
                  disabled={busy !== null}
                  danger
                  className="size-6"
                >
                  <Trash2 className="size-3" />
                </IconButton>
              ) : null}
            </SetupRow>

            <SetupRow
              icon={<LockKeyhole className="size-3 text-cyan-300" />}
              title="HTTPS certificate"
              subtitle={
                onboarding.caTrusted
                  ? "Caddy's local root CA is trusted by macOS."
                  : onboarding.caExists
                    ? "Trust the Caddy local CA to remove browser warnings."
                    : "Start Caddy and add a site to generate the local CA."
              }
              tone={onboarding.caTrusted ? "green" : onboarding.caExists ? "amber" : "neutral"}
              status={
                onboarding.caTrusted
                  ? "Trusted"
                  : onboarding.caExists
                    ? "Untrusted"
                    : "No CA yet"
              }
            >
              {onboarding.caExists && !onboarding.caTrusted ? (
                <Button
                  variant="cyan"
                  onClick={() => run("trust-ca", api.trustCa, "CA trusted.", true)}
                  disabled={busy !== null}
                  className="h-6"
                >
                  {busy === "trust-ca" ? (
                    <Spinner className="size-2.5" />
                  ) : (
                    <LockKeyhole className="size-2.5" />
                  )}
                  Trust
                </Button>
              ) : null}
            </SetupRow>
          </div>
        </section>

        <section>
          <p className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
            Tools
          </p>
          <div className="space-y-2 rounded-xl border border-white/[0.06] bg-white/[0.018] p-2.5">
            {(
              [
                ["caddy", "Caddy", onboarding.caddyInstalled],
                ["mailpit", "Mailpit", onboarding.mailpitInstalled],
                ["mysql", "MySQL", onboarding.mysqlInstalled],
              ] as Array<[BinKey, string, boolean]>
            ).map(([key, label, installed]) => (
              <Field
                key={key}
                label={label}
                hint={
                  installed ? (
                    <span className="text-emerald-300/70">detected</span>
                  ) : (
                    <span className="text-amber-200/70">not found</span>
                  )
                }
              >
                <div className="flex gap-1">
                  <input
                    value={bins[key]}
                    onChange={(event) =>
                      setBins((current) => ({ ...current, [key]: event.target.value }))
                    }
                    placeholder="Auto-detect from PATH"
                    spellCheck={false}
                    className={cn(inputClass, "h-7 flex-1 font-mono text-[9.5px]")}
                  />
                  <IconButton
                    label={`Choose ${label} binary`}
                    onClick={() => browseBinary(key)}
                    className="size-7"
                  >
                    <FolderOpen className="size-3" />
                  </IconButton>
                </div>
              </Field>
            ))}
            <Field
              label="MySQL data folder"
              hint={
                mysqlDataDir ? (
                  <span className="text-cyan-200/70">shared</span>
                ) : (
                  "Nodevan's own"
                )
              }
            >
              <div className="flex gap-1">
                <input
                  value={mysqlDataDir}
                  onChange={(event) => setMysqlDataDir(event.target.value)}
                  placeholder="Nodevan's own mysql-data folder"
                  spellCheck={false}
                  className={cn(inputClass, "h-7 flex-1 font-mono text-[9.5px]")}
                />
                <IconButton
                  label="Choose MySQL data folder"
                  onClick={async () => {
                    try {
                      const picked = await pickDirectory("Choose a MySQL data folder");
                      if (picked) setMysqlDataDir(picked);
                    } catch (err) {
                      setError(String(err));
                    }
                  }}
                  className="size-7"
                >
                  <FolderOpen className="size-3" />
                </IconButton>
                {mysqlDataDir ? (
                  <IconButton
                    label="Use Nodevan's own data folder"
                    onClick={() => setMysqlDataDir("")}
                    danger
                    className="size-7"
                  >
                    <Trash2 className="size-3" />
                  </IconButton>
                ) : null}
              </div>
            </Field>
            <p className="text-[9.5px] leading-snug text-zinc-500">
              Point this at DBngin's data folder to keep your existing databases. Stop the
              other MySQL before starting Nodevan's.
            </p>
            <Field
              label="cloudflared"
              hint={<span className="text-zinc-500">public tunnels</span>}
            >
              <div className="flex gap-1">
                <input
                  value={bins.cloudflared}
                  onChange={(event) =>
                    setBins((current) => ({ ...current, cloudflared: event.target.value }))
                  }
                  placeholder="Auto-download on first use"
                  spellCheck={false}
                  className={cn(inputClass, "h-7 flex-1 font-mono text-[9.5px]")}
                />
                <IconButton
                  label="Choose cloudflared binary"
                  onClick={() => browseBinary("cloudflared")}
                  className="size-7"
                >
                  <FolderOpen className="size-3" />
                </IconButton>
                {bins.cloudflared ? (
                  <IconButton
                    label="Clear cloudflared path"
                    onClick={() =>
                      setBins((current) => ({ ...current, cloudflared: "" }))
                    }
                    danger
                    className="size-7"
                  >
                    <Trash2 className="size-3" />
                  </IconButton>
                ) : null}
              </div>
            </Field>
            {!onboarding.mysqlInstalled ? (
              <p className="text-[9.5px] leading-snug text-zinc-400">
                Install MySQL with <span className="font-mono text-zinc-300">brew install mysql</span>{" "}
                use DBngin, or point to an existing server binary.
              </p>
            ) : null}
          </div>
        </section>

        <section>
          <p className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
            Editor
          </p>
          <div className="space-y-2 rounded-xl border border-white/[0.06] bg-white/[0.018] p-2.5">
            <Field
              label="Editor"
              hint={
                state.editorLabel ? (
                  <span className="text-emerald-300/70">detected: {state.editorLabel}</span>
                ) : (
                  <span className="text-amber-200/70">not found</span>
                )
              }
            >
              <div className="flex gap-1">
                <input
                  value={editor}
                  onChange={(event) => setEditor(event.target.value)}
                  placeholder="Auto-detect VS Code, then VS Code Insiders"
                  spellCheck={false}
                  className={cn(inputClass, "h-7 flex-1 font-mono text-[9.5px]")}
                />
                <IconButton
                  label="Choose editor"
                  onClick={async () => {
                    try {
                      const picked = await pickBinary("Choose an editor binary or app");
                      if (picked) setEditor(picked);
                    } catch (err) {
                      setError(String(err));
                    }
                  }}
                  className="size-7"
                >
                  <FolderOpen className="size-3" />
                </IconButton>
                {editor ? (
                  <IconButton
                    label="Clear editor"
                    onClick={() => setEditor("")}
                    danger
                    className="size-7"
                  >
                    <Trash2 className="size-3" />
                  </IconButton>
                ) : null}
              </div>
            </Field>
            <p className="text-[9.5px] leading-snug text-zinc-500">
              Used by the site menu to open a project folder. Leave empty to use VS Code or
              VS Code Insiders when installed.
            </p>
          </div>
        </section>

        <section>
          <p className="mb-1.5 text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
            Startup
          </p>
          <div className="divide-y divide-white/[0.05] overflow-hidden rounded-xl border border-white/[0.06] bg-white/[0.018]">
            <div className="flex items-center gap-3 px-2.5 py-2">
              <div className="min-w-0 flex-1">
                <p className="text-[10.5px] text-zinc-200">Start services on launch</p>
                <p className="text-[9.5px] text-zinc-400">Caddy and Mailpit</p>
              </div>
              <Toggle
                checked={autoServices}
                onChange={setAutoServices}
                label="Start services on launch"
              />
            </div>
            <div className="flex items-center gap-3 px-2.5 py-2">
              <div className="min-w-0 flex-1">
                <p className="text-[10.5px] text-zinc-200">Start sites on launch</p>
                <p className="text-[9.5px] text-zinc-400">Only sites that are stopped</p>
              </div>
              <Toggle
                checked={autoSites}
                onChange={setAutoSites}
                label="Start sites on launch"
              />
            </div>
          </div>
        </section>

        <section className="rounded-xl border border-white/[0.06] bg-white/[0.018] px-2.5 py-2">
          <div className="flex items-center gap-2">
            <Database className="size-3 shrink-0 text-zinc-400" />
            <div className="min-w-0 flex-1">
              <p className="text-[9.5px] text-zinc-400">Data folder</p>
              <p className="truncate font-mono text-[9.5px] text-zinc-400" title={state.dataDir}>
                {shortenPath(state.dataDir, 44)}
              </p>
            </div>
            <IconButton
              label="Open data folder"
              onClick={() => api.openDataDir().catch(() => undefined)}
              className="size-6"
            >
              <FolderOpen className="size-3" />
            </IconButton>
          </div>
        </section>

        {error ? (
          <p className="rounded-lg border border-rose-400/15 bg-rose-500/[0.07] px-2 py-1.5 text-[9.5px] leading-snug text-rose-200">
            {error}
          </p>
        ) : null}

        <div className="flex items-center justify-between pt-0.5">
          <span className="text-[9.5px] text-zinc-500">Nodevan v{state.version}</span>
          <button
            type="button"
            onClick={() => api.quit().catch(() => undefined)}
            className="inline-flex items-center gap-1 rounded-md px-1.5 py-1 text-[9.5px] text-zinc-500 transition-colors hover:bg-white/[0.04] hover:text-zinc-400 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/20"
          >
            <LogOut className="size-2.5" />
            Quit
          </button>
        </div>
      </div>
    </Modal>
  );
}
