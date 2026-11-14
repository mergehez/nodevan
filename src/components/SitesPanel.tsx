import { useState } from "react";
import {
  Code2,
  Copy,
  ExternalLink,
  FolderPlus,
  MoreHorizontal,
  Pencil,
  Play,
  Plus,
  Smartphone,
  Square,
  Terminal,
  Trash2,
  WifiOff,
  X,
} from "lucide-react";
import type { Site } from "../types";
import { cn, formatUptime } from "../lib/format";
import { IconButton, SectionLabel, Spinner, StatusDot } from "./primitives";

function MenuItem({
  icon,
  label,
  danger,
  onClick,
}: {
  icon: React.ReactNode;
  label: string;
  danger?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      onClick={onClick}
      className={cn(
        "flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[10px] transition-colors",
        "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-emerald-400/40",
        danger
          ? "text-rose-200/90 hover:bg-rose-500/[0.12] hover:text-rose-100"
          : "text-zinc-300 hover:bg-white/[0.06] hover:text-zinc-100",
      )}
    >
      {icon}
      <span className="truncate">{label}</span>
    </button>
  );
}

function SiteCard({
  site,
  now,
  busy,
  onOpen,
  onLogs,
  onMenu,
  onStart,
  onStop,
}: {
  site: Site;
  now: number;
  busy: boolean;
  onOpen: () => void;
  onLogs: () => void;
  onMenu: (anchor: DOMRect) => void;
  onStart: () => void;
  onStop: () => void;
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
          {site.exposeUrl ? (
            <div className="mt-0.5 flex items-center gap-1 text-[9.5px] text-cyan-300/80">
              <Smartphone className="size-2.5 shrink-0" />
              <span className="truncate font-mono">{site.exposeUrl}</span>
            </div>
          ) : null}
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
          ) : starting || busy ? (
            <IconButton
              label="Cancel"
              onClick={onStop}
              className="group/cancel size-6 text-amber-200/80 hover:bg-rose-500/10 hover:text-rose-300"
            >
              <span className="relative grid place-items-center">
                <Spinner className="size-3 transition-opacity group-hover/cancel:opacity-0" />
                <X className="absolute size-3 opacity-0 transition-opacity group-hover/cancel:opacity-100" />
              </span>
            </IconButton>
          ) : (
            <IconButton
              label={`Start ${site.domain}`}
              onClick={onStart}
              className="size-6 text-emerald-300/80 hover:text-emerald-200"
            >
              <Play className="size-3 fill-current" />
            </IconButton>
          )}
          <IconButton
            label={`More actions for ${site.domain}`}
            onClick={(event) => onMenu(event.currentTarget.getBoundingClientRect())}
            className="size-6"
          >
            <MoreHorizontal className="size-3" />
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
  editorLabel,
  onAdd,
  onOpen,
  onLogs,
  onEdit,
  onOpenEditor,
  onExpose,
  onToggleExpose,
  onNotice,
  onStart,
  onStop,
  onRemove,
}: {
  sites: Site[];
  now: number;
  busyId: string | null;
  editorLabel: string | null;
  onAdd: () => void;
  onOpen: (site: Site) => void;
  onLogs: (site: Site) => void;
  onEdit: (site: Site) => void;
  onOpenEditor: (site: Site) => void;
  onExpose: (site: Site) => void;
  onToggleExpose: (site: Site, exposed: boolean) => void;
  onNotice: (message: string) => void;
  onStart: (site: Site) => void;
  onStop: (site: Site) => void;
  onRemove: (site: Site) => void;
}) {
  const [menu, setMenu] = useState<{ site: Site; x: number; y: number } | null>(
    null,
  );

  const closeMenu = () => setMenu(null);

  const openMenu = (site: Site, anchor: DOMRect) => {
    setMenu({
      site,
      x: Math.max(8, Math.min(anchor.right - 176, window.innerWidth - 184)),
      y: Math.min(anchor.bottom + 4, window.innerHeight - 116),
    });
  };

  return (
    <>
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
              onMenu={(anchor) => openMenu(site, anchor)}
              onStart={() => onStart(site)}
              onStop={() => onStop(site)}
            />
          ))}
        </div>
      )}
    </section>

      {menu ? (
        <>
          <div
            className="fixed inset-0 z-40"
            onPointerDown={closeMenu}
            onContextMenu={(event) => {
              event.preventDefault();
              closeMenu();
            }}
          />
          <div
            role="menu"
            style={{ top: menu.y, left: menu.x }}
            className="fixed z-50 w-44 overflow-hidden rounded-xl border border-white/[0.09] bg-[#141c30] py-1 shadow-[0_18px_40px_-12px_rgba(0,0,0,0.85)]"
          >
            <MenuItem
              icon={<Pencil className="size-3 text-zinc-500" />}
              label="Edit"
              onClick={() => {
                closeMenu();
                onEdit(menu.site);
              }}
            />
            <MenuItem
              icon={<Trash2 className="size-3 text-rose-300/80" />}
              label="Delete"
              danger
              onClick={() => {
                closeMenu();
                onRemove(menu.site);
              }}
            />
            {editorLabel ? (
              <MenuItem
                icon={<Code2 className="size-3 text-cyan-300/80" />}
                label={`Open in ${editorLabel}`}
                onClick={() => {
                  closeMenu();
                  onOpenEditor(menu.site);
                }}
              />
            ) : null}
            <div className="my-1 h-px bg-white/[0.06]" />
            {menu.site.exposed ? (
              <>
                {menu.site.exposeUrl ? (
                  <MenuItem
                    icon={<Copy className="size-3 text-cyan-300/80" />}
                    label="Copy LAN URL"
                    onClick={() => {
                      const url = menu.site.exposeUrl ?? "";
                      closeMenu();
                      void navigator.clipboard.writeText(url);
                      onNotice("Phone URL copied.");
                    }}
                  />
                ) : null}
                <MenuItem
                  icon={<WifiOff className="size-3 text-zinc-500" />}
                  label="Stop exposing"
                  onClick={() => {
                    closeMenu();
                    onToggleExpose(menu.site, false);
                  }}
                />
              </>
            ) : (
              menu.site.status === "running" ? (
                <MenuItem
                  icon={<Smartphone className="size-3 text-cyan-300/80" />}
                  label="Expose to devices in LAN"
                  onClick={() => {
                    closeMenu();
                    onExpose(menu.site);
                  }}
                />
              ) : null
            )}
          </div>
        </>
      ) : null}
    </>
  );
}
