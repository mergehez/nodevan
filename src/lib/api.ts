import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AddSitePayload,
  AppState,
  LogEntry,
  PortOwner,
  ProjectInfo,
  Settings,
  UpdateSitePayload,
} from "../types";

export const api = {
  getState: () => invoke<AppState>("get_state"),
  refreshOnboarding: () => invoke<AppState>("refresh_onboarding"),

  addSite: (input: AddSitePayload) => invoke<AppState>("add_site", { input }),
  updateSite: (input: UpdateSitePayload) =>
    invoke<AppState>("update_site", { input }),
  removeSite: (id: string) => invoke<AppState>("remove_site", { id }),
  startSite: (id: string) => invoke<AppState>("start_site", { id }),
  inspectPort: (port: number) =>
    invoke<PortOwner | null>("inspect_port", { port }),
  killPortOwner: (port: number, pid: number) =>
    invoke<void>("kill_port_owner", { port, pid }),
  stopSite: (id: string) => invoke<AppState>("stop_site", { id }),
  restartSite: (id: string) => invoke<AppState>("restart_site", { id }),

  startService: (id: string) => invoke<AppState>("start_service", { id }),
  stopService: (id: string) => invoke<AppState>("stop_service", { id }),
  restartService: (id: string) => invoke<AppState>("restart_service", { id }),

  saveSettings: (settings: Settings) =>
    invoke<AppState>("save_settings", { settings }),
  inspectProject: (path: string) =>
    invoke<ProjectInfo>("inspect_project", { path }),

  openSite: (id: string) => invoke<void>("open_site", { id }),
  setSiteExposed: (siteId: string, exposed: boolean) =>
    invoke<AppState>("set_site_exposed", { siteId, exposed }),
  startTunnel: (siteId: string) =>
    invoke<AppState>("start_tunnel", { siteId }),
  stopTunnel: () => invoke<AppState>("stop_tunnel"),
  openInEditor: (siteId: string) =>
    invoke<void>("open_site_in_editor", { siteId }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  openDataDir: () => invoke<void>("open_data_dir"),

  getLogs: (sourceType: string, sourceId: string) =>
    invoke<LogEntry[]>("get_logs", { sourceType, sourceId }),
  clearLogs: (sourceType: string, sourceId: string) =>
    invoke<void>("clear_logs", { sourceType, sourceId }),

  hideWindow: () => invoke<void>("hide_window"),
  openWindow: () => invoke<void>("show_app_window"),
  hideAppWindow: () => invoke<void>("hide_app_window"),
  quit: () => invoke<void>("quit_app"),
  setSuppressHide: (suppress: boolean) =>
    invoke<void>("set_suppress_hide", { suppress }),

  installDnsResolver: () => invoke<AppState>("install_dns_resolver"),
  removeDnsResolver: () => invoke<AppState>("remove_dns_resolver"),
  trustCa: () => invoke<AppState>("trust_ca"),
  exportCa: (path: string) => invoke<void>("export_ca", { path }),
  restartDns: () => invoke<AppState>("restart_dns"),
};

export async function pickDirectory(title = "Choose a project folder") {
  await api.setSuppressHide(true);
  try {
    const picked = await open({ directory: true, multiple: false, title });
    return typeof picked === "string" ? picked : null;
  } finally {
    await api.setSuppressHide(false);
  }
}

export async function pickBinary(title = "Choose a binary") {
  await api.setSuppressHide(true);
  try {
    const picked = await open({ directory: false, multiple: false, title });
    return typeof picked === "string" ? picked : null;
  } finally {
    await api.setSuppressHide(false);
  }
}
