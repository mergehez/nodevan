import { Trash2 } from "lucide-react";
import type { Site } from "../types";
import { Button, Modal, Spinner } from "./primitives";

export function RemoveSiteModal({
  site,
  busy,
  onCancel,
  onConfirm,
}: {
  site: Site;
  busy: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Modal
      title={`Remove ${site.domain}?`}
      subtitle="The dev server is stopped and its config, Caddy route and logs are removed."
      onClose={onCancel}
      widthClass="max-w-[360px]"
      footer={
        <>
          <Button onClick={onCancel} disabled={busy}>
            Cancel
          </Button>
          <Button variant="danger" onClick={onConfirm} disabled={busy}>
            {busy ? <Spinner className="size-3" /> : <Trash2 className="size-3" />}
            Remove site
          </Button>
        </>
      }
    >
      <p className="text-[10px] leading-relaxed text-zinc-400">
        Files in{" "}
        <span className="font-mono text-[9.5px] text-zinc-300">{site.path}</span>{" "}
        are not deleted.
      </p>
    </Modal>
  );
}
