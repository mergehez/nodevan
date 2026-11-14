import { useState } from "react";
import { FolderOpen, Save } from "lucide-react";
import type { AppState, Site } from "../types";
import { api, pickDirectory } from "../lib/api";
import { cn } from "../lib/format";
import { Button, Field, Modal, Spinner, inputClass } from "./primitives";

export function EditSiteModal({
  site,
  onClose,
  onSaved,
}: {
  site: Site;
  onClose: () => void;
  onSaved: (state: AppState) => void;
}) {
  const [path, setPath] = useState(site.path);
  const [name, setName] = useState(site.name);
  const [domain, setDomain] = useState(site.domain);
  const [command, setCommand] = useState(site.startCommand);
  const [port, setPort] = useState(String(site.port));
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const running = site.status === "running" || site.status === "starting";

  const browse = async () => {
    try {
      const picked = await pickDirectory("Choose a project folder");
      if (picked) setPath(picked);
    } catch (err) {
      setError(String(err));
    }
  };

  const submit = async () => {
    setError(null);
    const parsedPort = Number(port);
    if (!Number.isInteger(parsedPort) || parsedPort < 1024 || parsedPort > 65535) {
      setError("Port must be a whole number between 1024 and 65535.");
      return;
    }
    setSaving(true);
    try {
      const next = await api.updateSite({
        id: site.id,
        name: name.trim() || undefined,
        domain: domain.trim() || undefined,
        path: path.trim() || undefined,
        startCommand: command.trim() || undefined,
        port: parsedPort,
      });
      onSaved(next);
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : "Could not update the site.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      title="Edit site"
      subtitle={
        running
          ? "Save will stop and restart the dev server."
          : "Update the domain, port, folder, or start command."
      }
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button variant="primary" onClick={submit} disabled={saving}>
            {saving ? <Spinner className="size-3" /> : <Save className="size-3" />}
            Save changes
          </Button>
        </>
      }
    >
      <div className="space-y-2.5">
        <Field label="Project folder">
          <div className="flex gap-1.5">
            <input
              value={path}
              onChange={(event) => setPath(event.target.value)}
              spellCheck={false}
              className={cn(inputClass, "flex-1 font-mono text-[10px]")}
            />
            <Button onClick={browse} className="h-8 shrink-0">
              <FolderOpen className="size-3" />
              Browse
            </Button>
          </div>
        </Field>

        <div className="grid grid-cols-[1fr_88px] gap-2">
          <Field label="Domain">
            <input
              value={domain}
              onChange={(event) => setDomain(event.target.value)}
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
              inputMode="numeric"
              className={cn(inputClass, "font-mono text-[10px]")}
            />
          </Field>
        </div>

        <Field label="Display name" hint="optional">
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            className={inputClass}
          />
        </Field>

        <Field label="Start command" hint="{port} is replaced automatically">
          <input
            value={command}
            onChange={(event) => setCommand(event.target.value)}
            spellCheck={false}
            className={cn(inputClass, "font-mono text-[10px]")}
          />
        </Field>

        <div className="flex items-center justify-between rounded-lg bg-black/25 px-2 py-1.5 ring-1 ring-inset ring-white/[0.04]">
          <span className="text-[9px] text-zinc-500">Framework</span>
          <span className="text-[9.5px] text-zinc-300">
            {site.framework}
            {site.nodeVersion ? ` · Node v${site.nodeVersion}` : ""}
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
