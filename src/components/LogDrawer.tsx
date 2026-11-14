import { useEffect, useRef, useState } from "react";
import {
  ArrowDownToLine,
  ChevronDown,
  Eraser,
  Terminal,
} from "lucide-react";
import type { LogEntry, LogSource, Service, Site } from "../types";
import { cn, formatClock } from "../lib/format";
import { IconButton, Spinner } from "./primitives";

const MIN_HEIGHT = 140;
const DEFAULT_HEIGHT = 240;
const HEIGHT_KEY = "nodevan.logs.height";

function storedHeight() {
  const value = Number(window.localStorage.getItem(HEIGHT_KEY));
  return Number.isFinite(value) && value >= MIN_HEIGHT ? value : DEFAULT_HEIGHT;
}

const serviceLabels: Record<string, string> = {
  caddy: "Caddy",
  mailpit: "Mailpit",
  mysql: "MySQL",
};

export function LogDrawer({
  sites,
  services,
  active,
  entries,
  onSelect,
  onClear,
  onClose,
}: {
  sites: Site[];
  services: Service[];
  active: LogSource | null;
  entries: LogEntry[];
  onSelect: (source: LogSource) => void;
  onClear: () => void;
  onClose: () => void;
}) {
  const [stick, setStick] = useState(true);
  const [height, setHeight] = useState(storedHeight);
  const drag = useRef<{ startY: number; startHeight: number; max: number } | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const activeKey = active ? `${active.type}:${active.id}` : "";

  // Keep the drawer usable when the window shrinks below the saved height.
  useEffect(() => {
    const clamp = () => {
      const max = Math.max(MIN_HEIGHT, window.innerHeight - 220);
      setHeight((current) => Math.min(current, max));
    };
    clamp();
    window.addEventListener("resize", clamp);
    return () => window.removeEventListener("resize", clamp);
  }, []);

  useEffect(() => {
    window.localStorage.setItem(HEIGHT_KEY, String(Math.round(height)));
  }, [height]);

  const startResize = (event: React.PointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    drag.current = {
      startY: event.clientY,
      startHeight: height,
      max: Math.max(MIN_HEIGHT, window.innerHeight - 220),
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const resize = (event: React.PointerEvent<HTMLDivElement>) => {
    const state = drag.current;
    if (!state) return;
    const next = state.startHeight + state.startY - event.clientY;
    setHeight(Math.min(state.max, Math.max(MIN_HEIGHT, next)));
  };

  const endResize = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  const sources = [
    ...sites.map((site) => ({
      type: "site" as const,
      id: site.id,
      label: site.domain,
      dot:
        site.status === "running"
          ? "bg-emerald-400"
          : site.status === "error"
            ? "bg-rose-400"
            : site.status === "starting"
              ? "bg-amber-300"
              : "bg-zinc-600",
    })),
    ...services.map((service) => ({
      type: "service" as const,
      id: service.id,
      label: serviceLabels[service.id] ?? service.id,
      dot:
        service.status === "running"
          ? "bg-emerald-400"
          : service.status === "error"
            ? "bg-rose-400"
            : service.status === "starting"
              ? "bg-amber-300"
              : "bg-zinc-600",
    })),
  ];

  useEffect(() => {
    setStick(true);
  }, [activeKey]);

  useEffect(() => {
    if (!stick) return;
    const node = scrollRef.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [entries.length, stick, activeKey]);

  const handleScroll = () => {
    const node = scrollRef.current;
    if (!node) return;
    const distance = node.scrollHeight - node.scrollTop - node.clientHeight;
    setStick(distance < 28);
  };

  const jumpToLatest = () => {
    setStick(true);
    const node = scrollRef.current;
    if (node) node.scrollTop = node.scrollHeight;
  };

  return (
    <div
      style={{ height }}
      className="flex shrink-0 animate-slide-up flex-col border-t border-white/[0.07] bg-[#0B1220]"
    >
      <div
        role="separator"
        aria-orientation="horizontal"
        aria-label="Resize logs"
        onPointerDown={startResize}
        onPointerMove={resize}
        onPointerUp={endResize}
        onPointerCancel={endResize}
        className="group flex h-2.5 shrink-0 cursor-row-resize touch-none select-none items-center justify-center"
      >
        <span className="h-[3px] w-9 rounded-full bg-white/[0.12] transition-colors group-hover:bg-emerald-400/50 group-active:bg-emerald-400/70" />
      </div>
      <div className="flex h-8 shrink-0 items-center gap-1 border-b border-white/[0.05] px-1.5">
        <div className="relative min-w-0 flex-1">
          <div className="no-scrollbar flex items-center gap-1 overflow-x-auto py-0.5 pl-1.5 pr-5">
            {sources.length === 0 ? (
              <span className="px-1 text-[9.5px] text-zinc-500">No log sources</span>
            ) : (
              sources.map((source) => {
                const selected =
                  active?.type === source.type && active.id === source.id;
                return (
                  <button
                    key={`${source.type}:${source.id}`}
                    type="button"
                    onClick={() => onSelect({ type: source.type, id: source.id })}
                    className={cn(
                      "inline-flex h-[21px] shrink-0 items-center gap-1 rounded-md px-1.5 text-[9.5px] font-medium transition-colors",
                      "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/40",
                      selected
                        ? "bg-emerald-400/[0.1] text-emerald-200 ring-1 ring-inset ring-emerald-400/20"
                        : "text-zinc-400 hover:bg-white/[0.05] hover:text-zinc-300",
                    )}
                  >
                    <span className={cn("size-1 rounded-full", source.dot)} />
                    <span className="max-w-[92px] truncate">{source.label}</span>
                  </button>
                );
              })
            )}
          </div>
          <div className="pointer-events-none absolute inset-y-0 right-0 w-5 bg-gradient-to-l from-[#0B1220] via-[#0B1220]/75 to-transparent" />
        </div>

        <div className="flex shrink-0 items-center gap-0.5 pl-1">
          <IconButton
            label="Clear logs"
            onClick={onClear}
            className="size-6"
          >
            <Eraser className="size-3" />
          </IconButton>
          <IconButton
            label={stick ? "Pause auto-scroll" : "Jump to latest"}
            onClick={stick ? () => setStick(false) : jumpToLatest}
            active={!stick}
            className="size-6"
          >
            {stick ? (
              <ArrowDownToLine className="size-3" />
            ) : (
              <span className="relative grid place-items-center">
                <ArrowDownToLine className="size-3" />
                <span className="absolute -right-1 -top-1 size-1 rounded-full bg-emerald-400" />
              </span>
            )}
          </IconButton>
          <IconButton label="Hide logs" onClick={onClose} className="size-6">
            <ChevronDown className="size-3.5" />
          </IconButton>
        </div>
      </div>

      <div
        ref={scrollRef}
        onScroll={handleScroll}
        className="select-text min-h-0 flex-1 overflow-y-auto px-2 py-1.5 font-mono text-[9.5px] leading-[1.6]"
      >
        {entries.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-1 text-zinc-500">
            {active ? (
              <>
                <Terminal className="size-4 opacity-50" />
                <span className="text-[9.5px]">Waiting for output…</span>
              </>
            ) : (
              <>
                <Spinner className="size-3.5" />
                <span className="text-[9.5px]">Loading logs…</span>
              </>
            )}
          </div>
        ) : (
          entries.map((entry) => (
            <div key={entry.seq} className="flex gap-1.5">
              <span className="shrink-0 tabular-nums text-zinc-500">
                {formatClock(entry.ts)}
              </span>
              <span
                className={cn(
                  "min-w-0 flex-1 whitespace-pre-wrap break-words",
                  entry.stream === "stderr"
                    ? "text-rose-200/90"
                    : entry.stream === "system"
                      ? "text-emerald-300/75"
                      : "text-zinc-300/90",
                )}
              >
                {entry.line || " "}
              </span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
