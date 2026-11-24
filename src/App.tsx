import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AddSiteModal } from "./components/AddSiteModal";
import { EditSiteModal } from "./components/EditSiteModal";
import { ExposeModal } from "./components/ExposeModal";
import { PortConflictModal } from "./components/PortConflictModal";
import { Header } from "./components/Header";
import { LogDrawer } from "./components/LogDrawer";
import { OnboardingBanner } from "./components/OnboardingBanner";
import { RemoveSiteModal } from "./components/RemoveSiteModal";
import { ServicesPanel } from "./components/ServicesPanel";
import { SettingsModal } from "./components/SettingsModal";
import { SitesPanel } from "./components/SitesPanel";
import { Toasts } from "./components/Toasts";
import { VMark } from "./components/VMark";
import { Spinner } from "./components/primitives";
import { sourceKey, useNodevan } from "./hooks/useNodevan";
import { api } from "./lib/api";
import { cn } from "./lib/format";
import type { AppState, PortOwner, ServiceId, Site } from "./types";

function errorText(error: unknown) {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Something went wrong.";
}

// The same UI renders in two windows: the 420×580 menu-bar popover and the
// regular resizable app window opened from the Dock.
const appWindow = (() => {
  try {
    return getCurrentWindow().label === "app";
  } catch {
    return false;
  }
})();

export default function App() {
  const nodevan = useNodevan();
  // Modals and dialogs can use more room in the regular window than in the
  // 550px menu-bar popover.
  useEffect(() => {
    document.documentElement.dataset.window = appWindow ? "app" : "popover";
  }, []);
  const {
    state,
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
    notices,
    dismissNotice,
    notify,
    applyState,
    fatal,
  } = nodevan;

  const [now, setNow] = useState(Date.now());
  const [busyService, setBusyService] = useState<string | null>(null);
  const [busySite, setBusySite] = useState<string | null>(null);
  const [removeTarget, setRemoveTarget] = useState<Site | null>(null);
  const [editTarget, setEditTarget] = useState<Site | null>(null);
  const [exposeTarget, setExposeTarget] = useState<Site | null>(null);
  const [portConflict, setPortConflict] = useState<{
    site: Site;
    owner: PortOwner;
  } | null>(null);
  const [killingPort, setKillingPort] = useState(false);
  const [removing, setRemoving] = useState(false);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 15_000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (removeTarget) {
        setRemoveTarget(null);
      } else if (addOpen) {
        setAddOpen(false);
      } else if (settingsOpen) {
        setSettingsOpen(false);
      } else if (drawerOpen) {
        setDrawerOpen(false);
      } else if (appWindow) {
        void api.hideAppWindow();
      } else {
        void api.hideWindow();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [
    removeTarget,
    addOpen,
    settingsOpen,
    drawerOpen,
    setAddOpen,
    setSettingsOpen,
    setDrawerOpen,
  ]);

  const run = async (
    key: string,
    setBusy: (value: string | null) => void,
    action: () => Promise<AppState>,
    success?: string,
  ) => {
    setBusy(key);
    try {
      const next = await action();
      applyState(next);
      if (success) notify("info", success);
      return next;
    } catch (error) {
      notify("error", errorText(error));
      try {
        applyState(await api.getState());
      } catch {
        // Keep the last known state.
      }
      return null;
    } finally {
      setBusy(null);
    }
  };

  if (fatal) {
    return (
      <div className="grid h-full w-full place-items-center bg-[#0F172A] p-1 text-center">
        <div>
          <VMark className="mx-auto h-5 w-8 text-[#DCD9EE]" />
          <p className="mt-2 text-[12px] font-medium text-zinc-200">
            Nodevan could not start
          </p>
          <p className="mt-1 max-w-[300px] text-[9.5px] leading-relaxed text-zinc-400">
            {fatal}
          </p>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="mt-3 rounded-lg bg-white/[0.08] px-3 py-1.5 text-[10px] text-zinc-200 ring-1 ring-inset ring-white/10 hover:bg-white/[0.12]"
          >
            Try again
          </button>
        </div>
      </div>
    );
  }

  if (!state) {
    return (
      <div className="grid h-full w-full place-items-center bg-transparent">
        <div className="flex flex-col items-center gap-2">
          <div className="grid size-9 place-items-center rounded-xl bg-brand-400/10 ring-1 ring-inset ring-brand-400/20">
            <VMark className="h-4 w-6 text-[#DCD9EE]" />
          </div>
          <div className="flex items-center gap-1.5 text-[10px] text-zinc-400">
            <Spinner className="size-3" />
            Starting Nodevan…
          </div>
        </div>
      </div>
    );
  }

  const runningSites = state.sites.filter((site) => site.status === "running").length;
  const caddy = state.services.find((service) => service.id === "caddy");
  const entries =
    logSource && nodevan.logs[sourceKey(logSource.type, logSource.id)]
      ? nodevan.logs[sourceKey(logSource.type, logSource.id)]
      : [];

  const startService = (id: ServiceId) =>
    void run(id, setBusyService, () => api.startService(id));

  const stopService = (id: ServiceId) =>
    void run(id, setBusyService, () => api.stopService(id));

  const restartService = (id: ServiceId) =>
    void run(id, setBusyService, () => api.restartService(id));

  const startSite = async (site: Site) => {
    setBusySite(site.id);
    try {
      const next = await api.startSite(site.id);
      applyState(next);
      const caddy = next.services.find((service) => service.id === "caddy");
      if (caddy?.installed && caddy.status !== "running") {
        try {
          applyState(await api.startService("caddy"));
        } catch (error) {
          notify("warn", `Caddy could not start: ${errorText(error)}`);
        }
      }
    } catch (error) {
      const message = errorText(error);
      try {
        applyState(await api.getState());
      } catch {
        // Keep the last known state.
      }
      if (message.toLowerCase().includes("already in use")) {
        const owner = await api.inspectPort(site.port).catch(() => null);
        if (owner) {
          setPortConflict({ site, owner });
          return;
        }
      }
      notify("error", message);
    } finally {
      setBusySite(null);
    }
  };

  const killPortOwner = async () => {
    if (!portConflict) return;
    setKillingPort(true);
    try {
      await api.killPortOwner(portConflict.owner.port, portConflict.owner.pid);
      const { site, owner } = portConflict;
      setPortConflict(null);
      notify("info", `Killed ${owner.command} (pid ${owner.pid}).`);
      await startSite(site);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setKillingPort(false);
    }
  };

  const stopSite = (site: Site) =>
    void run(site.id, setBusySite, () => api.stopSite(site.id));

  const openSite = (site: Site) => {
    void api.openSite(site.id).catch((error) => notify("error", errorText(error)));
  };

  const exposeToLan = async (site: Site) => {
    try {
      const next = await api.setSiteExposed(site.id, true);
      applyState(next);
      const updated = next.sites.find((item) => item.id === site.id);
      if (updated) setExposeTarget(updated);
    } catch (error) {
      notify("error", errorText(error));
    }
  };

  const toggleExpose = async (site: Site, exposed: boolean) => {
    try {
      const next = await api.setSiteExposed(site.id, exposed);
      applyState(next);
      if (exposed) {
        const updated = next.sites.find((item) => item.id === site.id);
        if (updated) setExposeTarget(updated);
      } else {
        notify("info", `${site.domain} is no longer exposed.`);
      }
    } catch (error) {
      notify("error", errorText(error));
    }
  };

  const startTunnel = async (site: Site) => {
    try {
      const next = await api.startTunnel(site.id);
      applyState(next);
    } catch (error) {
      notify("error", errorText(error));
    }
  };

  const stopTunnel = async () => {
    try {
      const next = await api.stopTunnel();
      applyState(next);
    } catch (error) {
      notify("error", errorText(error));
    }
  };

  const showExposeInfo = (site: Site) => {
    setExposeTarget(state.sites.find((item) => item.id === site.id) ?? site);
  };

  const openInEditor = (site: Site) => {
    void api
      .openInEditor(site.id)
      .catch((error) => notify("error", errorText(error)));
  };

  const confirmRemove = async () => {
    if (!removeTarget) return;
    setRemoving(true);
    try {
      const next = await api.removeSite(removeTarget.id);
      applyState(next);
      notify("info", `${removeTarget.domain} removed.`);
      setRemoveTarget(null);
    } catch (error) {
      notify("error", errorText(error));
    } finally {
      setRemoving(false);
    }
  };

  return (
    <div className={cn("h-full w-full", !appWindow && "p-[6px]")}>
      <div
        className={cn(
          "relative flex h-full w-full flex-col overflow-hidden bg-[#0F172A]",
          !appWindow && "rounded-[15px] border border-white/[0.09]",
        )}
      >
        <div className="pointer-events-none absolute inset-x-0 top-0 h-28 bg-[radial-gradient(70%_100%_at_50%_0%,rgba(16,185,129,0.10),transparent_72%)]" />

        <div className="relative z-10 flex h-full min-h-0 flex-col">
          <Header
            runningSites={runningSites}
            totalSites={state.sites.length}
            drawerOpen={drawerOpen}
            onToggleDrawer={() => setDrawerOpen(!drawerOpen)}
            onOpenWindow={() => void api.openWindow()}
            onSettings={() => setSettingsOpen(true)}
          />

          <OnboardingBanner
            state={state}
            onConfigure={() => setSettingsOpen(true)}
          />

          <main className="min-h-0 flex-1 overflow-y-auto">
            <ServicesPanel
              services={state.services}
              busyId={busyService}
              onStart={startService}
              onStop={stopService}
              onRestart={restartService}
              onOpen={(id) => {
                if (id === "mailpit") {
                  void api
                    .openUrl(`http://127.0.0.1:${state.settings.mailpitUiPort}`)
                    .catch((error) => notify("error", errorText(error)));
                }
              }}
              onLogs={(id) => openLogs({ type: "service", id })}
              onSetup={() => setSettingsOpen(true)}
            />

            <SitesPanel
              sites={state.sites}
              now={now}
              busyId={busySite}
              editorLabel={state.editorLabel}
              onAdd={() => setAddOpen(true)}
              onOpen={openSite}
              onLogs={(site) => openLogs({ type: "site", id: site.id })}
              onEdit={setEditTarget}
              onOpenEditor={openInEditor}
              onExpose={(site) => void exposeToLan(site)}
              onShowExpose={showExposeInfo}
              onToggleExpose={(site, exposed) => void toggleExpose(site, exposed)}
              onStart={(site) => void startSite(site)}
              onStop={stopSite}
              onRemove={setRemoveTarget}
            />
          </main>

          {!drawerOpen ? (
            <footer className="flex h-[26px] shrink-0 items-center gap-2 border-t border-white/[0.05] px-3 text-[9.5px] text-zinc-500">
              <span className="inline-flex items-center gap-1.5">
                <span
                  className={cn(
                    "size-1 rounded-full",
                    state.dns.running ? "bg-emerald-400" : "bg-rose-400",
                  )}
                />
                DNS :{state.dns.port}
              </span>
              <span className="text-zinc-800">·</span>
              <span className="inline-flex items-center gap-1.5">
                <span
                  className={cn(
                    "size-1 rounded-full",
                    caddy?.status === "running" ? "bg-cyan-400" : "bg-zinc-600",
                  )}
                />
                Caddy {state.settings.httpPort}/{state.settings.httpsPort}
              </span>
              <span className="ml-auto text-zinc-500">Esc to hide</span>
            </footer>
          ) : null}

          {drawerOpen ? (
            <div className="relative z-10">
              <LogDrawer
                sites={state.sites}
                services={state.services}
                active={logSource}
                entries={entries}
                onSelect={setLogSource}
                onClear={() => {
                  if (logSource) void clearLogs(logSource);
                }}
                onClose={() => setDrawerOpen(false)}
              />
            </div>
          ) : null}
        </div>
      </div>

      {addOpen ? (
        <AddSiteModal
          httpsPort={state.settings.httpsPort}
          onClose={() => setAddOpen(false)}
          onSaved={(next) => {
            applyState(next);
            notify("info", "Site added.");
            const latest = next.sites[next.sites.length - 1];
            if (latest) openLogs({ type: "site", id: latest.id });
          }}
        />
      ) : null}

      {settingsOpen ? (
        <SettingsModal
          state={state}
          onClose={() => setSettingsOpen(false)}
          onApply={applyState}
          onNotice={notify}
        />
      ) : null}

      {portConflict ? (
        <PortConflictModal
          site={portConflict.site}
          owner={portConflict.owner}
          busy={killingPort}
          onCancel={() => setPortConflict(null)}
          onKill={() => void killPortOwner()}
        />
      ) : null}

      {exposeTarget ? (
        <ExposeModal
          site={
            state.sites.find((site) => site.id === exposeTarget.id) ?? exposeTarget
          }
          tunnel={
            state.tunnel && state.tunnel.siteId === exposeTarget.id
              ? state.tunnel
              : null
          }
          caUrl={state.caUrl}
          onClose={() => setExposeTarget(null)}
          onToggleLan={(exposed) => void toggleExpose(exposeTarget, exposed)}
          onStartTunnel={() => void startTunnel(exposeTarget)}
          onStopTunnel={() => void stopTunnel()}
        />
      ) : null}

      {editTarget ? (
        <EditSiteModal
          site={editTarget}
          onClose={() => setEditTarget(null)}
          onSaved={(next) => {
            applyState(next);
            notify("info", "Site updated.");
          }}
        />
      ) : null}

      {removeTarget ? (
        <RemoveSiteModal
          site={removeTarget}
          busy={removing}
          onCancel={() => setRemoveTarget(null)}
          onConfirm={() => void confirmRemove()}
        />
      ) : null}

      <Toasts notices={notices} onDismiss={dismissNotice} />
    </div>
  );
}
