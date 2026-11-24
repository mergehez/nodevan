export type SiteStatus = "stopped" | "starting" | "running" | "error";
export type ServiceStatus = "stopped" | "starting" | "running" | "error";
export type ServiceId = "caddy" | "mailpit" | "mysql";

export interface Settings {
  httpPort: number;
  httpsPort: number;
  dnsPort: number;
  mailpitSmtpPort: number;
  mailpitUiPort: number;
  mysqlPort: number;
  exposePort: number;
  caddyBin: string | null;
  mailpitBin: string | null;
  mysqlBin: string | null;
  mysqlDataDir: string | null;
  editor: string | null;
  cloudflaredBin: string | null;
  autoStartServices: boolean;
  autoStartSites: boolean;
}

export interface Onboarding {
  dnsResolverInstalled: boolean;
  caExists: boolean;
  caTrusted: boolean;
  caddyInstalled: boolean;
  mailpitInstalled: boolean;
  mysqlInstalled: boolean;
}

export interface Site {
  id: string;
  name: string;
  domain: string;
  path: string;
  startCommand: string;
  port: number;
  framework: string;
  nodeVersion: string | null;
  createdAt: number;
  status: SiteStatus;
  pid: number | null;
  startedAt: number | null;
  error: string | null;
  url: string;
  exposed: boolean;
  exposeUrl: string | null;
}

export interface Service {
  id: ServiceId;
  status: ServiceStatus;
  port: number;
  secondaryPort: number | null;
  pid: number | null;
  detail: string | null;
  installed: boolean;
}

export interface DnsState {
  port: number;
  running: boolean;
  error: string | null;
}

export interface AppState {
  sites: Site[];
  services: Service[];
  settings: Settings;
  onboarding: Onboarding;
  dns: DnsState;
  dataDir: string;
  version: string;
  editorLabel: string | null;
  tunnel: TunnelState | null;
  caUrl: string | null;
}

export interface PortOwner {
  port: number;
  pid: number;
  command: string;
  cwd: string | null;
}

export interface TunnelState {
  siteId: string;
  url: string | null;
  status: "starting" | "running" | "error";
  error: string | null;
}

export interface LogEntry {
  seq: number;
  ts: number;
  stream: "stdout" | "stderr" | "system" | string;
  line: string;
}

export interface LogEvent extends LogEntry {
  sourceType: "site" | "service";
  sourceId: string;
}

export interface ProjectInfo {
  name: string;
  domain: string;
  framework: string;
  packageManager: string;
  startCommand: string;
  nodeVersion: string | null;
  hasPackageJson: boolean;
}

export type NoticeLevel = "info" | "warn" | "error";

export interface Notice {
  id: number;
  level: NoticeLevel;
  message: string;
}

export interface LogSource {
  type: "site" | "service";
  id: string;
}

export interface AddSitePayload {
  name?: string;
  domain?: string;
  path: string;
  startCommand?: string;
  port?: number;
  autoStart: boolean;
}

export interface UpdateSitePayload {
  id: string;
  name?: string;
  domain?: string;
  path?: string;
  startCommand?: string;
  port?: number;
}
