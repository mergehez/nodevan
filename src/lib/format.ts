import type { LogEntry, SiteStatus, ServiceStatus } from "../types";

export function cn(...values: Array<string | false | null | undefined>) {
  return values.filter(Boolean).join(" ");
}

export function statusColor(status: SiteStatus | ServiceStatus) {
  switch (status) {
    case "running":
      return "bg-emerald-400";
    case "starting":
      return "bg-amber-300";
    case "error":
      return "bg-rose-400";
    default:
      return "bg-zinc-600";
  }
}

export function statusText(status: SiteStatus | ServiceStatus) {
  switch (status) {
    case "running":
      return "Running";
    case "starting":
      return "Starting";
    case "error":
      return "Error";
    default:
      return "Stopped";
  }
}

export function formatClock(ts: number) {
  const date = new Date(ts);
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

export function formatUptime(startedAt: number | null, now: number) {
  if (startedAt == null) return null;
  const seconds = Math.max(0, Math.floor((now - startedAt) / 1000));
  if (seconds < 10) return "just now";
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  const remainder = minutes % 60;
  return remainder ? `${hours}h ${remainder}m` : `${hours}h`;
}

export function mergeLogs(existing: LogEntry[], incoming: LogEntry[], limit = 500) {
  if (incoming.length === 0) return existing;
  const bySeq = new Map<number, LogEntry>();
  for (const entry of existing) bySeq.set(entry.seq, entry);
  for (const entry of incoming) bySeq.set(entry.seq, entry);
  return [...bySeq.values()]
    .sort((a, b) => a.seq - b.seq)
    .slice(-limit);
}

export function portLabel(port: number, secondary: number | null) {
  return secondary ? `${port} → ${secondary}` : `${port}`;
}

export function shortenPath(path: string, max = 42) {
  if (path.length <= max) return path;
  const parts = path.split("/");
  const tail = parts.slice(-2).join("/");
  return `…/${tail.length > max ? tail.slice(-max) : tail}`;
}
