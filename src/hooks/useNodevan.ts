import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { mergeLogs } from "../lib/format";
import type {
  AppState,
  LogEntry,
  LogEvent,
  LogSource,
  Notice,
  NoticeLevel,
} from "../types";

let noticeSequence = 0;

export function sourceKey(type: string, id: string) {
  return `${type}:${id}`;
}

export function useNodevan() {
  const [state, setState] = useState<AppState | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [logs, setLogs] = useState<Record<string, LogEntry[]>>({});
  const [notices, setNotices] = useState<Notice[]>([]);
  const [addOpen, setAddOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [logSource, setLogSource] = useState<LogSource | null>(null);

  const notify = useCallback((level: NoticeLevel, message: string) => {
    const id = ++noticeSequence;
    setNotices((current) => [...current.slice(-2), { id, level, message }]);
  }, []);

  const dismissNotice = useCallback((id: number) => {
    setNotices((current) => current.filter((notice) => notice.id !== id));
  }, []);

  const loadLogs = useCallback(async (source: LogSource) => {
    try {
      const entries = await api.getLogs(source.type, source.id);
      const key = sourceKey(source.type, source.id);
      setLogs((current) => ({
        ...current,
        [key]: mergeLogs(current[key] ?? [], entries),
      }));
    } catch {
      // The source may have been removed while opening the drawer.
    }
  }, []);

  const clearLogs = useCallback(async (source: LogSource) => {
    const key = sourceKey(source.type, source.id);
    setLogs((current) => ({ ...current, [key]: [] }));
    try {
      await api.clearLogs(source.type, source.id);
    } catch {
      // Ignore: the ring buffer will repopulate on the next line.
    }
  }, []);

  const openLogs = useCallback(
    (source: LogSource) => {
      setLogSource(source);
      setDrawerOpen(true);
      void loadLogs(source);
    },
    [loadLogs],
  );

  useEffect(() => {
    let disposed = false;
    api
      .getState()
      .then((next) => {
        if (!disposed) setState(next);
      })
      .catch((error) => {
        if (!disposed) setFatal(String(error));
      });

    const unlisteners = [
      listen<AppState>("state-changed", (event) => {
        if (!disposed) setState(event.payload);
      }),
      listen<{ level: NoticeLevel; message: string }>("notice", (event) => {
        if (!disposed) notify(event.payload.level, event.payload.message);
      }),
      listen<LogEvent>("log-line", (event) => {
        if (disposed) return;
        const { sourceType, sourceId, ...entry } = event.payload;
        const key = sourceKey(sourceType, sourceId);
        setLogs((current) => {
          const existing = current[key] ?? [];
          const next =
            existing.length === 0 || entry.seq > existing[existing.length - 1].seq
              ? [...existing, entry].slice(-500)
              : mergeLogs(existing, [entry]);
          return { ...current, [key]: next };
        });
      }),
      listen("open-add-site", () => {
        if (!disposed) setAddOpen(true);
      }),
    ];

    return () => {
      disposed = true;
      for (const pending of unlisteners) {
        void pending.then((unlisten) => unlisten());
      }
    };
  }, [notify]);

  useEffect(() => {
    if (!state) return;
    if (!logSource) {
      const firstSite = state.sites[0];
      if (firstSite) {
        setLogSource({ type: "site", id: firstSite.id });
      } else {
        setLogSource({ type: "service", id: "caddy" });
      }
      return;
    }
    const stillExists =
      logSource.type === "site"
        ? state.sites.some((site) => site.id === logSource.id)
        : state.services.some((service) => service.id === logSource.id);
    if (!stillExists) {
      const fallback = state.sites[0]
        ? { type: "site" as const, id: state.sites[0].id }
        : { type: "service" as const, id: "caddy" };
      setLogSource(fallback);
    }
  }, [state, logSource]);

  useEffect(() => {
    if (drawerOpen && logSource) {
      void loadLogs(logSource);
    }
  }, [drawerOpen, logSource, loadLogs]);

  return {
    state,
    fatal,
    logs,
    notices,
    addOpen,
    setAddOpen,
    settingsOpen,
    setSettingsOpen,
    drawerOpen,
    setDrawerOpen,
    logSource,
    setLogSource,
    openLogs,
    clearLogs,
    notify,
    dismissNotice,
    applyState: setState,
  };
}

export type Nodevan = ReturnType<typeof useNodevan>;
