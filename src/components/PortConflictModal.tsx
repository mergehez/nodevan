import { Skull, TriangleAlert } from "lucide-react";
import type { PortOwner, Site } from "../types";
import { Button, Modal, Spinner } from "./primitives";

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex gap-2">
      <span className="w-14 shrink-0 text-[9px] uppercase tracking-[0.08em] text-zinc-500">
        {label}
      </span>
      <span className="min-w-0 flex-1 break-words font-mono text-[9.5px] text-zinc-300">
        {children}
      </span>
    </div>
  );
}

export function PortConflictModal({
  site,
  owner,
  busy,
  onCancel,
  onKill,
}: {
  site: Site;
  owner: PortOwner;
  busy: boolean;
  onCancel: () => void;
  onKill: () => void;
}) {
  return (
    <Modal
      title={`Port ${owner.port} is in use`}
      subtitle={`${site.domain} could not start. Another process still owns its port.`}
      onClose={onCancel}
      footer={
        <>
          <Button onClick={onCancel} disabled={busy}>
            Cancel
          </Button>
          <Button variant="danger" onClick={onKill} disabled={busy}>
            {busy ? <Spinner className="size-3" /> : <Skull className="size-3" />}
            {busy ? "Killing…" : "Kill process"}
          </Button>
        </>
      }
    >
      <div className="space-y-2.5">
        <div className="flex gap-2 rounded-xl border border-amber-300/20 bg-amber-400/[0.07] px-2.5 py-2 text-[9.5px] leading-relaxed text-amber-100/90">
          <TriangleAlert className="mt-0.5 size-3 shrink-0" />
          <span>
            The dev server stopped without releasing the port. Killing this process frees
            it, and Nodevan will try starting the site again.
          </span>
        </div>

        <div className="space-y-1.5 rounded-xl border border-white/[0.07] bg-black/25 px-2.5 py-2">
          <Row label="Process">{owner.command}</Row>
          <Row label="PID">{owner.pid}</Row>
          <Row label="Folder">{owner.cwd ?? "unknown"}</Row>
        </div>
      </div>
    </Modal>
  );
}
