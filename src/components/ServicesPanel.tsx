import {
  Database,
  ExternalLink,
  Globe2,
  Mail,
  Play,
  RotateCw,
  Settings2,
  Square,
  Terminal,
} from "lucide-react";
import type { Service, ServiceId } from "../types";
import { cn } from "../lib/format";
import { IconButton, SectionLabel, Spinner, StatusDot } from "./primitives";

function ServiceIcon({ id }: { id: ServiceId }) {
  const className =
    id === "caddy" ? "size-3.5 text-cyan-400" : "size-3.5 text-zinc-400";
  switch (id) {
    case "caddy":
      return <Globe2 className={className} />;
    case "mailpit":
      return <Mail className={className} />;
    default:
      return <Database className={className} />;
  }
}

const labels: Record<ServiceId, string> = {
  caddy: "Caddy Proxy",
  mailpit: "Mailpit",
  mysql: "MySQL",
};

function portText(service: Service) {
  if (service.secondaryPort) {
    if (service.id === "mailpit") {
      return `${service.port} → ${service.secondaryPort}`;
    }
    return `${service.port} / ${service.secondaryPort}`;
  }
  return `${service.port}`;
}

function statusLine(service: Service) {
  if (!service.installed) return "Not installed";
  switch (service.status) {
    case "starting":
      return "Starting…";
    case "error":
      return service.detail || "Failed to start";
    case "running":
      return service.detail || "Running";
    default:
      return service.detail || "Stopped";
  }
}

export function ServicesPanel({
  services,
  busyId,
  onStart,
  onStop,
  onRestart,
  onOpen,
  onLogs,
  onSetup,
}: {
  services: Service[];
  busyId: string | null;
  onStart: (id: ServiceId) => void;
  onStop: (id: ServiceId) => void;
  onRestart: (id: ServiceId) => void;
  onOpen: (id: ServiceId) => void;
  onLogs: (id: ServiceId) => void;
  onSetup: () => void;
}) {
  return (
    <section className="px-3 pt-3">
      <SectionLabel
        trailing={
          <span className="text-[9.5px] tabular-nums text-zinc-500">
            {services.filter((service) => service.status === "running").length}/
            {services.length} up
          </span>
        }
      >
        Global services
      </SectionLabel>

      <div className="mt-1.5 divide-y divide-white/[0.05] overflow-hidden rounded-xl border border-white/[0.06] bg-white/[0.018]">
        {services.map((service) => {
          const busy = busyId === service.id;
          const active =
            service.status === "running" || service.status === "starting";
          const line = statusLine(service);
          return (
            <div
              key={service.id}
              className={cn(
                "flex h-[46px] items-center gap-2 px-2.5",
                service.status === "error" && "bg-rose-500/[0.035]",
              )}
            >
              <div
                className={cn(
                  "grid size-6 shrink-0 place-items-center rounded-md bg-white/[0.035] ring-1 ring-inset ring-white/[0.05]",
                  service.id === "caddy" && "bg-cyan-400/[0.06] ring-cyan-400/20",
                )}
              >
                <ServiceIcon id={service.id} />
              </div>
              <StatusDot
                status={service.status}
                className={cn(
                  "ml-0.5",
                  service.id === "caddy" &&
                    service.status === "running" &&
                    "!bg-cyan-400",
                )}
              />

              <div className="min-w-0 flex-1">
                <div className="flex items-baseline gap-1.5">
                  <span className="text-[11px] font-medium text-zinc-200">
                    {labels[service.id]}
                  </span>
                  <span className="font-mono text-[9.5px] tabular-nums text-zinc-500">
                    {portText(service)}
                  </span>
                </div>
                <p
                  className={cn(
                    "truncate text-[9.5px] leading-tight",
                    service.status === "error"
                      ? "text-rose-300/90"
                      : service.status === "starting"
                        ? "text-amber-200/80"
                        : "text-zinc-400",
                  )}
                  title={line}
                >
                  {line}
                </p>
              </div>

              <div className="flex shrink-0 items-center gap-0.5">
                {!service.installed ? (
                  <button
                    type="button"
                    onClick={onSetup}
                    className="inline-flex h-[22px] items-center gap-1 rounded-md bg-white/[0.06] px-2 text-[9.5px] font-medium text-zinc-300 ring-1 ring-inset ring-white/[0.08] transition-colors hover:bg-white/[0.1] focus-visible:outline-none focus-visible:ring-emerald-400/50"
                  >
                    <Settings2 className="size-2.5" />
                    Set up
                  </button>
                ) : (
                  <>
                    <IconButton
                      label={`${labels[service.id]} logs`}
                      onClick={() => onLogs(service.id)}
                      className="size-6"
                    >
                      <Terminal className="size-3" />
                    </IconButton>

                    {service.id === "mailpit" && service.status === "running" ? (
                      <IconButton
                        label="Open Mailpit"
                        onClick={() => onOpen(service.id)}
                        className="size-6"
                      >
                        <ExternalLink className="size-3" />
                      </IconButton>
                    ) : null}

                    {service.status === "running" ? (
                      <>
                        <IconButton
                          label={`Restart ${labels[service.id]}`}
                          onClick={() => onRestart(service.id)}
                          disabled={busy}
                          className="size-6"
                        >
                          <RotateCw className="size-3" />
                        </IconButton>
                        <IconButton
                          label={`Stop ${labels[service.id]}`}
                          onClick={() => onStop(service.id)}
                          disabled={busy}
                          danger
                          className="size-6"
                        >
                          <Square className="size-2.5 fill-current" />
                        </IconButton>
                      </>
                    ) : (
                      <IconButton
                        label={`Start ${labels[service.id]}`}
                        onClick={() => onStart(service.id)}
                        disabled={busy || active}
                        className="size-6 text-emerald-300/80 hover:text-emerald-200"
                      >
                        {busy || service.status === "starting" ? (
                          <Spinner className="size-3" />
                        ) : (
                          <Play className="size-3 fill-current" />
                        )}
                      </IconButton>
                    )}
                  </>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
