import { useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { save } from "@tauri-apps/plugin-dialog";
import { Check, Cloud, Copy, Loader2, ShieldCheck, Smartphone, Wifi, WifiOff } from "lucide-react";
import type { Site, TunnelState } from "../types";
import { api } from "../lib/api";
import { Button, Modal } from "./primitives";

function QrBlock({ url, label }: { url: string; label: string }) {
  return (
    <div className="flex justify-center">
      <div className="rounded-2xl bg-white p-2.5 shadow-[0_18px_40px_-18px_rgba(0,0,0,0.8)]">
        <QRCodeSVG
          value={url}
          size={132}
          marginSize={0}
          bgColor="#ffffff"
          fgColor="#0B1220"
          aria-label={`${label} QR code`}
          title={label}
        />
      </div>
    </div>
  );
}

function UrlRow({
  url,
  icon,
  copied,
  onCopy,
}: {
  url: string;
  icon: React.ReactNode;
  copied: boolean;
  onCopy: () => void;
}) {
  return (
    <div className="flex items-center gap-1.5 rounded-xl border border-white/[0.07] bg-black/25 px-2 py-1.5">
      {icon}
      <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-zinc-200">
        {url}
      </span>
      <Button onClick={onCopy} className="h-6 shrink-0 px-1.5 text-[9.5px]">
        {copied ? <Check className="size-2.5" /> : <Copy className="size-2.5" />}
        {copied ? "Copied" : "Copy"}
      </Button>
    </div>
  );
}

export function ExposeModal({
  site,
  tunnel,
  caUrl,
  onClose,
  onToggleLan,
  onStartTunnel,
  onStopTunnel,
}: {
  site: Site;
  tunnel: TunnelState | null;
  caUrl: string | null;
  onClose: () => void;
  onToggleLan: (exposed: boolean) => void;
  onStartTunnel: () => void;
  onStopTunnel: () => void;
}) {
  const [copied, setCopied] = useState<string | null>(null);
  const [caStatus, setCaStatus] = useState<string | null>(null);
  const lanUrl = site.exposeUrl;
  const tunnelUrl = tunnel?.status === "running" ? tunnel.url : null;
  const tunnelStarting = tunnel?.status === "starting";
  const tunnelError = tunnel?.status === "error" ? tunnel.error : null;

  const saveCa = async () => {
    try {
      await api.setSuppressHide(true);
      const path = await save({
        defaultPath: "nodevan-ca.crt",
        filters: [{ name: "Certificate", extensions: ["crt", "pem"] }],
      });
      if (!path) return;
      await api.exportCa(path);
      setCaStatus("Certificate saved. Transfer it to your phone and install it.");
    } catch (error) {
      setCaStatus(typeof error === "string" ? error : "Could not save the certificate.");
    } finally {
      await api.setSuppressHide(false);
    }
  };

  const copy = async (key: string, url: string) => {
    try {
      await navigator.clipboard.writeText(url);
      setCopied(key);
      window.setTimeout(() => setCopied((value) => (value === key ? null : value)), 1600);
    } catch {
      setCopied(null);
    }
  };

  return (
    <Modal
      title="Share with other devices"
      subtitle={`${site.domain} · port ${site.port}`}
      onClose={onClose}
      footer={
        <Button variant="primary" onClick={onClose}>
          Done
        </Button>
      }
    >
      <div className="space-y-3">
        <section className="rounded-xl border border-white/[0.07] bg-white/[0.018] p-2.5">
          <div className="flex items-center gap-2">
            <Wifi className="size-3.5 text-emerald-300/80" />
            <p className="flex-1 text-[11px] font-medium text-zinc-200">On your network</p>
            <span className="text-[9px] text-zinc-500">
              {site.exposed ? "sharing" : "off"}
            </span>
          </div>

          <div className="mt-2 space-y-2">
            {lanUrl ? (
              <>
                <QrBlock url={lanUrl} label={`${site.domain} on your network`} />
                <UrlRow
                  url={lanUrl}
                  icon={<Smartphone className="size-3 shrink-0 text-emerald-300/80" />}
                  copied={copied === "lan"}
                  onCopy={() => void copy("lan", lanUrl)}
                />
                <Button
                  onClick={() => onToggleLan(false)}
                  variant="ghost"
                  className="h-6 w-full text-[9.5px]"
                >
                  <WifiOff className="size-2.5" />
                  Stop sharing on LAN
                </Button>
              </>
            ) : site.exposed ? (
              <p className="rounded-lg border border-amber-300/20 bg-amber-400/[0.07] px-2 py-1.5 text-[9.5px] leading-relaxed text-amber-100/90">
                No LAN address found. Connect this Mac to Wi-Fi or Ethernet and try again.
              </p>
            ) : (
              <Button
                onClick={() => onToggleLan(true)}
                variant="secondary"
                className="h-7 w-full text-[10px]"
              >
                <Wifi className="size-3" />
                Expose on LAN
              </Button>
            )}
          </div>
        </section>

        {caUrl ? (
          <section className="rounded-xl border border-white/[0.07] bg-white/[0.018] p-2.5">
            <div className="flex items-center gap-2">
              <ShieldCheck className="size-3.5 text-amber-200/80" />
              <p className="flex-1 text-[11px] font-medium text-zinc-200">
                HTTPS certificate
              </p>
              <span className="text-[9px] text-zinc-500">optional</span>
            </div>
            <div className="mt-2 flex items-center gap-2.5">
              <div className="shrink-0 rounded-lg bg-white p-1.5">
                <QRCodeSVG
                  value={caUrl}
                  size={84}
                  marginSize={0}
                  bgColor="#ffffff"
                  fgColor="#0B1220"
                  aria-label="CA certificate QR code"
                  title="Nodevan CA certificate"
                />
              </div>
              <div className="min-w-0 flex-1 space-y-1">
                <p className="text-[9.5px] leading-relaxed text-zinc-400">
                  Scan on your phone to install the CA. Needed to hide the HTTPS warning
                  and for hot reload.
                </p>
                <span className="block truncate font-mono text-[9px] text-zinc-500">
                  {caUrl}
                </span>
                <Button
                  onClick={() => void saveCa()}
                  variant="ghost"
                  className="h-6 px-1.5 text-[9px]"
                >
                  <ShieldCheck className="size-2.5" />
                  Save file instead
                </Button>
                {caStatus ? (
                  <p className="rounded-lg border border-white/[0.07] bg-black/25 px-2 py-1 text-[9px] leading-relaxed text-zinc-400">
                    {caStatus}
                  </p>
                ) : null}
              </div>
            </div>
          </section>
        ) : null}

        <section className="rounded-xl border border-white/[0.07] bg-white/[0.018] p-2.5">
          <div className="flex items-center gap-2">
            <Cloud className="size-3.5 text-cyan-300/80" />
            <p className="flex-1 text-[11px] font-medium text-zinc-200">Public link</p>
            <span className="text-[9px] text-zinc-500">
              {tunnelUrl ? "live" : tunnelStarting ? "starting" : "off"}
            </span>
          </div>

          <div className="mt-2 space-y-2">
            {tunnelUrl ? (
              <>
                <QrBlock url={tunnelUrl} label={`${site.domain} public link`} />
                <UrlRow
                  url={tunnelUrl}
                  icon={<Cloud className="size-3 shrink-0 text-cyan-300/80" />}
                  copied={copied === "tunnel"}
                  onCopy={() => void copy("tunnel", tunnelUrl)}
                />
                <Button
                  onClick={onStopTunnel}
                  variant="ghost"
                  className="h-6 w-full text-[9.5px]"
                >
                  <WifiOff className="size-2.5" />
                  Stop tunnel
                </Button>
              </>
            ) : tunnelStarting ? (
              <div className="flex items-center justify-center gap-2 py-4 text-[10px] text-zinc-400">
                <Loader2 className="size-3.5 animate-spin" />
                Starting tunnel… the first run downloads cloudflared.
              </div>
            ) : (
              <>
                <p className="text-[9.5px] leading-relaxed text-zinc-500">
                  Opens an <span className="text-zinc-300">https://….trycloudflare.com</span>{" "}
                  address that works on any network, including cellular.
                </p>
                {tunnelError ? (
                  <p className="rounded-lg border border-rose-400/15 bg-rose-500/[0.07] px-2 py-1.5 text-[9.5px] leading-relaxed text-rose-200">
                    {tunnelError}
                  </p>
                ) : null}
                <Button
                  onClick={onStartTunnel}
                  variant="cyan"
                  className="h-7 w-full text-[10px]"
                >
                  <Cloud className="size-3" />
                  {tunnelError ? "Try again" : "Start public tunnel"}
                </Button>
              </>
            )}
          </div>
        </section>

        <p className="text-center text-[9px] leading-snug text-zinc-500">
          Quick tunnels are public while running and get a new URL each time.
        </p>
      </div>
    </Modal>
  );
}
