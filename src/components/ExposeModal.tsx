import { useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { Check, Copy, Smartphone, WifiOff } from "lucide-react";
import type { Site } from "../types";
import { Button, Modal } from "./primitives";

export function ExposeModal({
  site,
  onClose,
  onStop,
}: {
  site: Site;
  onClose: () => void;
  onStop: () => void;
}) {
  const [copied, setCopied] = useState(false);
  const url = site.exposeUrl;

  const copy = async () => {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      setCopied(false);
    }
  };

  return (
    <Modal
      title="Expose to devices in LAN"
      subtitle={`${site.domain} is served to any device on this Wi-Fi.`}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onStop} variant="danger">
            <WifiOff className="size-3" />
            Stop exposing
          </Button>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </>
      }
    >
      {url ? (
        <div className="space-y-3">
          <div className="flex justify-center">
            <div className="rounded-2xl bg-white p-3 shadow-[0_18px_40px_-18px_rgba(0,0,0,0.8)]">
              <QRCodeSVG
                value={url}
                size={168}
                marginSize={0}
                bgColor="#ffffff"
                fgColor="#0B1220"
                aria-label={`QR code for ${url}`}
                title={`Open ${site.domain}`}
              />
            </div>
          </div>

          <div className="flex items-center gap-1.5 rounded-xl border border-white/[0.07] bg-black/25 px-2 py-1.5">
            <Smartphone className="size-3 shrink-0 text-cyan-300/80" />
            <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-cyan-100/90">
              {url}
            </span>
            <Button onClick={copy} className="h-6 shrink-0 px-1.5 text-[9.5px]">
              {copied ? <Check className="size-2.5" /> : <Copy className="size-2.5" />}
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>

          <p className="text-center text-[9.5px] leading-snug text-zinc-500">
            Scan the code or open the URL on your phone. Plain HTTP on your local
            network only.
          </p>
        </div>
      ) : (
        <div className="rounded-xl border border-amber-300/20 bg-amber-400/[0.07] px-2.5 py-2 text-[10px] leading-relaxed text-amber-100/90">
          Nodevan could not find a LAN address. Connect this Mac to Wi-Fi or
          Ethernet, then try again.
        </div>
      )}
    </Modal>
  );
}
