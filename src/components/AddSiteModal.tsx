import { useEffect, useRef, useState } from "react";
import {
  Check,
  FolderOpen,
  Package,
  Plus,
  TriangleAlert,
} from "lucide-react";
import type { AppState, ProjectInfo } from "../types";
import { api, pickDirectory } from "../lib/api";
import { cn } from "../lib/format";
import { Button, Field, Modal, Spinner, inputClass } from "./primitives";

export function AddSiteModal({
  httpsPort,
  onClose,
  onSaved,
}: {
  httpsPort: number;
  onClose: () => void;
  onSaved: (state: AppState) => void;
}) {
  const [path, setPath] = useState("");
  const [domain, setDomain] = useState("");
  const [command, setCommand] = useState("");
  const [port, setPort] = useState("");
  const [autoStart, setAutoStart] = useState(true);
  const [info, setInfo] = useState<ProjectInfo | null>(null);
  const [inspecting, setInspecting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const autoRef = useRef({ domain: "", command: "" });

  useEffect(() => {
    const trimmed = path.trim();
    if (!trimmed) {
      setInfo(null);
      return;
    }
    let cancelled = false;
    setInspecting(true);
    const timer = window.setTimeout(async () => {
      try {
        const result = await api.inspectProject(trimmed);
        if (cancelled) return;
        setInfo(result);
        setDomain((current) =>
          !current || current === autoRef.current.domain ? result.domain : current,
        );
        setCommand((current) =>
          !current || current === autoRef.current.command
            ? result.startCommand
            : current,
        );
        autoRef.current = {
          domain: result.domain,
          command: result.startCommand,
        };
      } catch {
        if (!cancelled) setInfo(null);
      } finally {
        if (!cancelled) setInspecting(false);
      }
    }, 380);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [path]);

  const browse = async () => {
    try {
      const picked = await pickDirectory("Choose a Node project folder");
      if (picked) setPath(picked);
    } catch (err) {
      setError(String(err));
    }
  };

  const previewDomain = (domain.trim() || info?.domain || "app.test").replace(
    /^https?:\/\//,
    "",
  );
  const preview = `https://${previewDomain}${
    httpsPort === 443 ? "" : `:${httpsPort}`
  }`;

  const submit = async () => {
    setError(null);
    if (!path.trim()) {
      setError("Choose a project folder first.");
      return;
    }
    const parsedPort = port.trim() ? Number(port.trim()) : undefined;
    if (
      parsedPort !== undefined &&
      (!Number.isInteger(parsedPort) || parsedPort < 1024 || parsedPort > 65535)
    ) {
      setError("Port must be a whole number between 1024 and 65535.");
      return;
    }
    setSaving(true);
    try {
      const next = await api.addSite({
        path: path.trim(),
        domain: domain.trim() || undefined,
        startCommand: command.trim() || undefined,
        port: parsedPort,
        autoStart,
      });
      onSaved(next);
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Could not add the site.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      title="Add a site"
      subtitle="Point Nodevan at a Node project. It gets a .test domain and HTTPS."
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button variant="primary" onClick={submit} disabled={saving}>
            {saving ? <Spinner className="size-3" /> : <Plus className="size-3" />}
            Add site
          </Button>
        </>
      }
    >
      <div className="space-y-2.5">
        <Field label="Project folder">
          <div className="flex gap-1.5">
            <input
              autoFocus
              value={path}
              onChange={(event) => setPath(event.target.value)}
              placeholder="/Users/you/code/store-api"
              spellCheck={false}
              className={cn(inputClass, "flex-1 font-mono text-[10px]")}
            />
            <Button onClick={browse} className="h-8 shrink-0">
              <FolderOpen className="size-3" />
              Browse
            </Button>
          </div>
        </Field>

        {inspecting ? (
          <div className="flex items-center gap-1.5 rounded-lg border border-white/[0.06] bg-white/[0.02] px-2 py-1.5 text-[9.5px] text-zinc-400">
            <Spinner className="size-3" />
            Inspecting project…
          </div>
        ) : info ? (
          <div className="rounded-lg border border-white/[0.06] bg-white/[0.02] px-2 py-1.5">
            <div className="flex flex-wrap items-center gap-1">
              <span className="inline-flex items-center gap-1 rounded-md bg-emerald-400/[0.08] px-1.5 py-0.5 text-[9.5px] font-medium text-emerald-300 ring-1 ring-inset ring-emerald-400/15">
                <Check className="size-2.5" />
                {info.framework}
              </span>
              <span className="inline-flex items-center gap-1 rounded-md bg-white/[0.05] px-1.5 py-0.5 text-[9.5px] text-zinc-400 ring-1 ring-inset ring-white/[0.06]">
                <Package className="size-2.5" />
                {info.packageManager}
              </span>
              {info.nodeVersion ? (
                <span className="inline-flex items-center rounded-md bg-white/[0.05] px-1.5 py-0.5 text-[9.5px] text-zinc-400 ring-1 ring-inset ring-white/[0.06]">
                  Node v{info.nodeVersion}
                </span>
              ) : null}
            </div>
            {!info.hasPackageJson ? (
              <p className="mt-1 flex items-start gap-1 text-[9.5px] leading-snug text-amber-200/75">
                <TriangleAlert className="mt-px size-2.5 shrink-0" />
                No package.json found. Edit the start command if this is not a
                plain Node app.
              </p>
            ) : null}
          </div>
        ) : null}

        <div className="grid grid-cols-[1fr_88px] gap-2">
          <Field label="Domain">
            <input
              value={domain}
              onChange={(event) => setDomain(event.target.value)}
              placeholder="store-api.test"
              spellCheck={false}
              className={cn(inputClass, "font-mono text-[10px]")}
            />
          </Field>
          <Field label="Port">
            <input
              value={port}
              onChange={(event) =>
                setPort(event.target.value.replace(/[^0-9]/g, ""))
              }
              placeholder="4100"
              inputMode="numeric"
              className={cn(inputClass, "font-mono text-[10px]")}
            />
          </Field>
        </div>

        <Field label="Start command" hint="{port} is replaced automatically">
          <input
            value={command}
            onChange={(event) => setCommand(event.target.value)}
            placeholder="npm run dev -- --port {port}"
            spellCheck={false}
            className={cn(inputClass, "font-mono text-[10px]")}
          />
        </Field>

        <div className="flex items-center justify-between rounded-lg border border-white/[0.06] bg-white/[0.02] px-2.5 py-1.5">
          <div>
            <p className="text-[10px] font-medium text-zinc-300">Start now</p>
            <p className="text-[9.5px] text-zinc-400">
              Launch the dev server after adding
            </p>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={autoStart}
            onClick={() => setAutoStart((value) => !value)}
            className={cn(
              "relative h-[18px] w-[30px] rounded-full border transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/60",
              autoStart
                ? "border-emerald-400/40 bg-emerald-400/25"
                : "border-white/10 bg-white/[0.06]",
            )}
          >
            <span
              className={cn(
                "absolute top-[2px] size-3 rounded-full transition-all",
                autoStart ? "left-[14px] bg-emerald-300" : "left-[2px] bg-zinc-500",
              )}
            />
          </button>
        </div>

        <div className="flex items-center justify-between gap-2 rounded-lg bg-black/25 px-2 py-1.5 ring-1 ring-inset ring-white/[0.04]">
          <span className="text-[9.5px] text-zinc-400">Local URL</span>
          <span className="truncate font-mono text-[9.5px] text-emerald-300/80">
            {preview}
          </span>
        </div>

        {error ? (
          <p className="rounded-lg border border-rose-400/15 bg-rose-500/[0.07] px-2 py-1.5 text-[9.5px] leading-snug text-rose-200">
            {error}
          </p>
        ) : null}
      </div>
    </Modal>
  );
}
