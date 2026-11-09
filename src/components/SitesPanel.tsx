import {
  ExternalLink,
  FolderPlus,
  Play,
  Plus,
  Square,
  Terminal,
  Trash2,
} from "lucide-react";
import type { Site } from "../types";
import { cn, formatUptime } from "../lib/format";
import { IconButton, SectionLabel, Spinner, StatusDot } from "./primitives";

function SiteCard({
  site,
  now,
  busy,
  onOpen,
  onLogs,
  onStart,
  onStop,
  onRemove,
}: {
  site: Site;
  now: number;
  busy: boolean;
  onOpen: () => void;
  onLogs: () => void;
  onStart: () => void;
  onStop: () => void;
  onRemove: () => void;
}) {
  const running = site.status === "running";
  const starting = site.status === "starting";
  const uptime = formatUptime(site.startedAt, now);

  const statusLabel = starting
    ? "starting…"
    : running
      ? uptime
        ? `up ${uptime}`
        : "running"
      : site.status === "error"
        ? "crashed"
        : "stopped";

  return (
    <div
      className={cn(
        "group relative rounded-xl border border-white/[0.06] bg-white/[0.018] px-2.5 py-2 transition-colors",
        "hover:border-white/[0.09] hover:bg-white/[0.03]",
        site.status === "error" && "border-rose-400/[0.14] bg-rose-500/[0.03]",
        running && "border-emerald-400/[0.09]",
      )}
    >
      <div className="flex items-center gap-2">
        <StatusDot status={site.status} className="ml-0.5" />

        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-1.5">
            <button
              type="button"
              onClick={onLogs}
              title="View logs"
              className="truncate text-left text-[11.5px] font-semibold tracking-[-0.01em] text-zinc-100 transition-colors hover:text-emerald-200 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/50"
            >
              {site.domain}
            </button>
            <span className="shrink-0 font-mono text-[9.5px] tabular-nums text-zinc-500">
              :{site.port}
            </span>
          </div>
          <div className="mt-0.5 flex items-center gap-1 truncate text-[9.5px] text-zinc-400">
            <span className="truncate">{site.framework}</span>
            <span className="text-zinc-600">·</span>
            <span className="shrink-0">
              Node {site.nodeVersion ? `v${site.nodeVersion}` : "—"}
            </span>
            <span className="text-zinc-600">·</span>
            <span
              className={cn(
                "shrink-0",
                running
                  ? "text-emerald-300/70"
                  : site.status === "error"
                    ? "text-rose-300/80"
                    : starting
                      ? "text-amber-200/80"
                      : "text-zinc-500",
              )}
            >
              {statusLabel}
            </span>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-0.5">
          <IconButton
            label={`Open ${site.domain}`}
            onClick={onOpen}
            disabled={!running}
            className="size-6"
          >
            <ExternalLink className="size-3" />
          </IconButton>
          <IconButton label={`${site.domain} logs`} onClick={onLogs} className="size-6">
            <Terminal className="size-3" />
          </IconButton>
          {running ? (
            <IconButton
              label={`Stop ${site.domain}`}
              onClick={onStop}
              disabled={busy}
              danger
              className="size-6"
            >
              <Square className="size-2.5 fill-current" />
            </IconButton>
          ) : (
            <IconButton
              label={`Start ${site.domain}`}
              onClick={onStart}
              disabled={busy || starting}
              className="size-6 text-emerald-300/80 hover:text-emerald-200"
            >
              {busy || starting ? (
                <Spinner className="size-3" />
              ) : (
                <Play className="size-3 fill-current" />
              )}
            </IconButton>
          )}
          <IconButton
            label={`Remove ${site.domain}`}
            onClick={onRemove}
            danger
            className="size-6 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
          >
            <Trash2 className="size-3" />
          </IconButton>
        </div>
      </div>

      {site.error ? (
        <button
          type="button"
          onClick={onLogs}
          className="mt-1 line-clamp-2 w-full text-left text-[9.5px] leading-snug text-rose-300/85 transition-colors hover:text-rose-200"
        >
          {site.error}
        </button>
      ) : null}
    </div>
  );
}

export function SitesPanel({
  sites,
  now,
  busyId,
  onAdd,
  onOpen,
  onLogs,
  onStart,
  onStop,
  onRemove,
}: {
  sites: Site[];
  now: number;
  busyId: string | null;
  onAdd: () => void;
  onOpen: (site: Site) => void;
  onLogs: (site: Site) => void;
  onStart: (site: Site) => void;
  onStop: (site: Site) => void;
  onRemove: (site: Site) => void;
}) {
  return (
    <section className="px-3 pb-3 pt-3">
      <SectionLabel
        trailing={
          <button
            type="button"
            onClick={onAdd}
            className="inline-flex h-[20px] items-center gap-0.5 rounded-md bg-brand-400/[0.12] px-1.5 text-[9.5px] font-semibold text-brand-300 ring-1 ring-inset ring-brand-400/25 transition-colors hover:bg-brand-400/[0.2] focus-visible:outline-none focus-visible:ring-brand-300/50"
          >
            <Plus className="size-2.5" strokeWidth={2.5} />
            Add
          </button>
        }
      >
        Sites{" "}
        <span className="ml-0.5 font-normal tracking-normal text-zinc-500">
          ({sites.length})
        </span>
      </SectionLabel>

      {sites.length === 0 ? (
        <div className="mt-1.5 rounded-xl border border-dashed border-white/[0.09] bg-white/[0.012] px-4 py-5 text-center">
          <div className="mx-auto grid size-8 place-items-center rounded-xl bg-brand-400/[0.1] ring-1 ring-inset ring-brand-400/20">
            <FolderPlus className="size-4 text-brand-300" strokeWidth={1.8} />
          </div>
          <p className="mt-2 text-[11px] font-medium text-zinc-200">
            No sites yet
          </p>
          <p className="mx-auto mt-0.5 max-w-[245px] text-[9.5px] leading-relaxed text-zinc-400">
            Add a Node project to give it a <span className="text-zinc-300">.test</span>{" "}
            domain, trusted HTTPS and a supervised dev server.
          </p>
          <button
            type="button"
            onClick={onAdd}
            className="mt-2.5 inline-flex h-6 items-center gap-1 rounded-lg bg-brand-400 px-2.5 text-[10px] font-semibold text-[#2a1a0c] transition-colors hover:bg-brand-300 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-brand-200"
          >
            <Plus className="size-3" strokeWidth={2.5} />
            Add your first site
          </button>
        </div>
      ) : (
        <div className="mt-1.5 space-y-1.5">
          {sites.map((site) => (
            <SiteCard
              key={site.id}
              site={site}
              now={now}
              busy={busyId === site.id}
              onOpen={() => onOpen(site)}
              onLogs={() => onLogs(site)}
              onStart={() => onStart(site)}
              onStop={() => onStop(site)}
              onRemove={() => onRemove(site)}
            />
          ))}
        </div>
      )}
    </section>
  );
}
