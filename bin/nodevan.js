#!/usr/bin/env node
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PKG = JSON.parse(fs.readFileSync(path.join(HERE, "..", "package.json"), "utf8"));
const VERSION = PKG.version;
const APP_ID = "dev.nodevan.desktop";
const DEFAULT_SOCKET = `/tmp/nodevan-${process.getuid()}.sock`;

const VALUE_FLAGS = new Set([
  "socket",
  "timeout",
  "app",
  "domain",
  "name",
  "port",
  "command",
  "since",
  "limit",
]);

class CliError extends Error {
  constructor(code, message, exitCode) {
    super(message);
    this.code = code;
    this.exitCode = exitCode ?? exitCodeFor(code);
  }
}

function exitCodeFor(code) {
  switch (code) {
    case "usage":
    case "invalid_argument":
      return 2;
    case "app_unavailable":
    case "app_not_running":
    case "timeout":
      return 3;
    case "not_found":
      return 4;
    case "unsupported":
      return 6;
    case "operation_failed":
      return 5;
    default:
      return 1;
  }
}

function parse(argv) {
  const flags = { json: false, follow: false, start: false };
  const options = {};
  const positional = [];
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--json") flags.json = true;
    else if (arg === "--follow" || arg === "-f") flags.follow = true;
    else if (arg === "--start") flags.start = true;
    else if (arg === "--help" || arg === "-h") flags.help = true;
    else if (arg === "--version" || arg === "-v") flags.version = true;
    else if (arg.startsWith("--")) {
      const [rawKey, inline] = arg.slice(2).split("=", 2);
      const key = rawKey.replace(/-([a-z])/g, (_, ch) => ch.toUpperCase());
      if (VALUE_FLAGS.has(key)) {
        options[key] = inline ?? argv[++i];
      } else {
        flags[key] = true;
      }
    } else {
      positional.push(arg);
    }
  }
  return { flags, options, positional };
}

const { flags, options, positional } = parse(process.argv.slice(2));
const socketPath = options.socket ?? process.env.NODEVAN_SOCKET ?? DEFAULT_SOCKET;
const timeout = Number(options.timeout ?? (flags.json ? 15000 : 15000));
const color =
  !flags.json && process.stdout.isTTY && !process.env.NO_COLOR && process.env.TERM !== "dumb";
const c = {
  dim: (s) => (color ? `\x1b[2m${s}\x1b[0m` : s),
  bold: (s) => (color ? `\x1b[1m${s}\x1b[0m` : s),
  green: (s) => (color ? `\x1b[32m${s}\x1b[0m` : s),
  red: (s) => (color ? `\x1b[31m${s}\x1b[0m` : s),
  yellow: (s) => (color ? `\x1b[33m${s}\x1b[0m` : s),
  cyan: (s) => (color ? `\x1b[36m${s}\x1b[0m` : s),
  magenta: (s) => (color ? `\x1b[35m${s}\x1b[0m` : s),
};

const HELP_BANNER = `
  _   _           _
 | \\ | | ___   __| | _____   ____ _ _ __
 |  \\| |/ _ \\ / _\` |/ _ \\ \\ / / _\` | '_ \\
 | |\\  | (_) | (_| |  __/\\ V / (_| | | | |
 |_| \\_|\\___/ \\__,_|\\___| \\_/ \\__,_|_| |_|
  Local Node.js Development Environment
`;

const JSON_OPTION = ["--json", "Machine-readable output (stable schema)"];

const COMMAND_SPECS = {
  status: {
    summary: "Full app, service and site state",
    usage: "nodevan status [--json]",
    options: [JSON_OPTION],
    examples: ["nodevan status", "nodevan status --json"],
  },
  list: {
    aliases: ["ls"],
    summary: "List registered sites",
    usage: "nodevan list [--json]",
    options: [JSON_OPTION],
    examples: ["nodevan list", "nodevan list --json"],
  },
  park: {
    aliases: ["p"],
    summary: "Register a project folder",
    usage: "nodevan park [path] [options]",
    details: [
      "Defaults to the current folder. Nodevan inspects package.json to detect the framework, package manager and start command.",
    ],
    arguments: [["path", "Project folder (default: current directory)"]],
    options: [
      ["--domain <name>", "Use a custom .test domain"],
      ["--name <name>", "Override the site name"],
      ["--port <n>", "Pin the dev server port"],
      ["--command <cmd>", "Override the start command"],
      ["--start", "Start the dev server after parking"],
      JSON_OPTION,
    ],
    examples: ["nodevan park ~/code/api --start", "nodevan park --domain shop.test"],
  },
  unpark: {
    summary: "Remove a site",
    usage: "nodevan unpark [path|name]",
    details: ["Accepts a folder path, domain or site name. Defaults to the current folder."],
    arguments: [["path|name", "Site to remove"]],
    examples: ["nodevan unpark api.test"],
  },
  link: {
    aliases: ["l"],
    summary: "Park the current folder",
    usage: "nodevan link [name]",
    details: ["Shorthand for `nodevan park` on the current directory."],
    arguments: [["name", "Optional custom site name"]],
    examples: ["nodevan link", "nodevan link store-api"],
  },
  unlink: {
    summary: "Remove a site",
    usage: "nodevan unlink [path|name]",
    details: ["Shorthand for `nodevan unpark`."],
    arguments: [["path|name", "Site to remove (default: current folder)"]],
  },
  start: {
    summary: "Start a site's dev server",
    usage: "nodevan start <name>",
    arguments: [["name", "Site domain or name"]],
    examples: ["nodevan start api.test"],
  },
  stop: {
    summary: "Stop a site's dev server",
    usage: "nodevan stop <name>",
    arguments: [["name", "Site domain or name"]],
    examples: ["nodevan stop api.test"],
  },
  restart: {
    summary: "Restart a site's dev server",
    usage: "nodevan restart <name>",
    arguments: [["name", "Site domain or name"]],
    examples: ["nodevan restart api.test"],
  },
  edit: {
    summary: "Change domain, port, name or command",
    usage: "nodevan edit <name> [options]",
    details: ["At least one of the options below is required."],
    arguments: [["name", "Site domain or name"]],
    options: [
      ["--domain <name>", "New .test domain"],
      ["--name <name>", "New site name"],
      ["--port <n>", "New dev server port"],
      ["--command <cmd>", "New start command"],
    ],
    examples: ["nodevan edit api.test --port 4200"],
  },
  editor: {
    summary: "Open a site folder in your editor",
    usage: "nodevan editor <name>",
    arguments: [["name", "Site domain or name"]],
    details: ["Uses settings.editor, falling back to VS Code and then VS Code Insiders."],
    examples: ["nodevan editor api.test"],
  },
  expose: {
    summary: "Share a site on your LAN",
    usage: "nodevan expose <name>",
    arguments: [["name", "Site domain or name"]],
    details: [
      "Adds an HTTPS listener on the LAN address for phone testing. Requires a LAN IP and a free expose port.",
    ],
    examples: ["nodevan expose api.test"],
  },
  unexpose: {
    summary: "Stop sharing a site on your LAN",
    usage: "nodevan unexpose <name>",
    arguments: [["name", "Site domain or name"]],
  },
  tunnel: {
    summary: "Open a public cloudflared quick tunnel",
    usage: "nodevan tunnel <name>",
    arguments: [["name", "Site domain or name"]],
    details: [
      "Downloads cloudflared on first use and waits for the public URL. Only one tunnel runs at a time.",
    ],
    examples: ["nodevan tunnel api.test"],
  },
  untunnel: {
    summary: "Close a site's public tunnel",
    usage: "nodevan untunnel <name>",
    arguments: [["name", "Site domain or name"]],
  },
  logs: {
    summary: "Stream or read site and service logs",
    usage: "nodevan logs [name] [--follow] [--since <n>] [--limit <n>] [--json]",
    arguments: [["name", "Site domain/name or service id (default: the only site)"]],
    options: [
      ["--follow, -f", "Keep printing new lines until interrupted"],
      ["--since <n>", "Start after a log sequence number"],
      ["--limit <n>", "Lines per page (default 200)"],
      ["--json", "JSON entries (NDJSON with --follow)"],
    ],
    examples: ["nodevan logs api.test", "nodevan logs mailpit --follow"],
  },
  open: {
    aliases: ["o"],
    summary: "Show the app or open a site",
    usage: "nodevan open [name]",
    arguments: [["name", "Site to open in the browser (omit to show the popover)"]],
    examples: ["nodevan open", "nodevan open api.test"],
  },
  sites: {
    summary: "Grouped site commands",
    usage: "nodevan sites <action> [options]",
    details: ["Each action mirrors a top-level command, e.g. `nodevan sites add` == `nodevan park`."],
    actions: {
      list: { use: "list", aliases: ["ls"], usage: "nodevan sites list [--json]" },
      add: {
        use: "park",
        summary: "Register a project folder",
        usage: "nodevan sites add [path] [options]",
        examples: ["nodevan sites add ~/code/api --start"],
      },
      remove: {
        use: "unpark",
        aliases: ["rm"],
        summary: "Remove a site",
        usage: "nodevan sites remove [path|name]",
        examples: ["nodevan sites remove api.test"],
      },
      edit: {
        use: "edit",
        aliases: ["update"],
        usage: "nodevan sites edit <name> [options]",
        examples: ["nodevan sites edit api.test --port 4200"],
      },
      editor: { use: "editor", usage: "nodevan sites editor <name>" },
      start: { use: "start", usage: "nodevan sites start <name>" },
      stop: { use: "stop", usage: "nodevan sites stop <name>" },
      restart: { use: "restart", usage: "nodevan sites restart <name>" },
      logs: { use: "logs", usage: "nodevan sites logs <name> [--follow]" },
      inspect: {
        summary: "Inspect a folder without registering it",
        usage: "nodevan sites inspect [path]",
        details: ["Detects name, framework, package manager and suggested domain."],
        arguments: [["path", "Project folder (default: current directory)"]],
        options: [JSON_OPTION],
        examples: ["nodevan sites inspect ~/code/api"],
      },
    },
  },
  doctor: {
    summary: "Diagnostics for agents and support",
    usage: "nodevan doctor [--json]",
    options: [JSON_OPTION],
    details: ["Reports the socket, data folder, binaries, DNS responder and port availability. Works while the app is closed."],
    examples: ["nodevan doctor --json"],
  },
  trust: {
    summary: "Install the local CA in the keychain",
    usage: "nodevan trust",
    details: ["May prompt for administrator access."],
  },
  dns: {
    summary: "Manage /etc/resolver/test",
    usage: "nodevan dns <install|remove|restart>",
    actions: {
      install: { summary: "Install the .test resolver", usage: "nodevan dns install" },
      remove: { summary: "Remove the .test resolver", usage: "nodevan dns remove" },
      restart: { summary: "Restart the DNS responder", usage: "nodevan dns restart" },
    },
  },
  app: {
    summary: "Control the app itself",
    usage: "nodevan app <action>",
    actions: {
      status: { summary: "Report whether the app is running", usage: "nodevan app status [--json]" },
      start: { summary: "Launch the app and wait for the socket", usage: "nodevan app start" },
      stop: { summary: "Quit the app", usage: "nodevan app stop" },
      restart: { summary: "Restart the app", usage: "nodevan app restart" },
      show: { summary: "Show the popover", usage: "nodevan app show" },
      quit: { summary: "Ask the app to quit", usage: "nodevan app quit" },
    },
  },
  services: {
    summary: "Control Caddy, Mailpit and MySQL",
    usage: "nodevan services <action>",
    actions: {
      list: { aliases: ["ls"], summary: "List service status", usage: "nodevan services list [--json]", options: [JSON_OPTION] },
      start: {
        summary: "Start a service",
        usage: "nodevan services start <id>",
        arguments: [["id", "caddy, mailpit or mysql"]],
      },
      stop: {
        summary: "Stop a service",
        usage: "nodevan services stop <id>",
        arguments: [["id", "caddy, mailpit or mysql"]],
      },
      restart: {
        summary: "Restart a service",
        usage: "nodevan services restart <id>",
        arguments: [["id", "caddy, mailpit or mysql"]],
      },
      logs: {
        use: "logs",
        summary: "Read or follow service logs",
        usage: "nodevan services logs <id> [--follow]",
        arguments: [["id", "caddy, mailpit or mysql"]],
        details: ["Fails when the name belongs to a site; use `nodevan logs <site>` instead."],
      },
    },
  },
  secure: {
    summary: "Not implemented yet (secure)",
    usage: "nodevan secure [name]",
    details: ["Returns an `unsupported` error (exit 6) until the backend feature exists."],
  },
  unsecure: {
    summary: "Not implemented yet (unsecure)",
    usage: "nodevan unsecure [name]",
    details: ["Returns an `unsupported` error (exit 6) until the backend feature exists."],
  },
  isolate: {
    summary: "Not implemented yet (isolate)",
    usage: "nodevan isolate [name]",
    details: ["Returns an `unsupported` error (exit 6) until the backend feature exists."],
  },
  use: {
    summary: "Not implemented yet (use)",
    usage: "nodevan use <version>",
    details: ["Returns an `unsupported` error (exit 6) until the backend feature exists."],
  },
  version: {
    summary: "Print the version",
    usage: "nodevan version",
    details: ["`nodevan --version` prints the bare version number."],
  },
  help: {
    summary: "Show help for a command",
    usage: "nodevan help [command]",
    arguments: [["command", "Command or group, e.g. `sites add`"]],
    details: ["`nodevan <command> --help` prints the same output."],
    examples: ["nodevan help", "nodevan help sites add", "nodevan logs --help"],
  },
};

function row(label, summary) {
  console.log(`  ${label.padEnd(34)}${summary}`);
}

function printOverview() {
  console.log(HELP_BANNER);
  console.log(`${c.bold("Usage")}  nodevan <command> [options]`);
  console.log(`${c.dim("Alias")}  nvan`);
  console.log("");
  console.log(c.bold("Sites"));
  row("list, ls", "List registered sites");
  row("park, p [path]", "Register a project folder");
  row("unpark [path|name]", "Remove a site");
  row("link, l [name]", "Park the current folder");
  row("unlink [name]", "Remove a site");
  row("start <name>", "Start a dev server");
  row("stop <name>", "Stop a dev server");
  row("restart <name>", "Restart a dev server");
  row("edit <name>", "Change domain, port, name or command");
  row("editor <name>", "Open a site folder in your editor");
  row("expose|unexpose <name>", "Share a site on your LAN (phone testing)");
  row("tunnel|untunnel <name>", "Open a public cloudflared quick tunnel");
  row("logs <name> [--follow]", "Stream or read site logs");
  row("open, o [name]", "Show the app or open a site");
  row("sites <action>", "Grouped site commands (sites list, sites add, …)");
  console.log("");
  console.log(c.bold("Services"));
  row("status [--json]", "Full app, service and site state");
  row("services list [--json]", "List Caddy, Mailpit and MySQL");
  row("services start|stop|restart <id>", "Control a service");
  row("services logs <id> [--follow]", "Read or follow service logs");
  console.log("");
  console.log(c.bold("App & environment"));
  row("doctor [--json]", "Diagnostics for agents and support");
  row("trust", "Install the local CA in the keychain");
  row("dns install|remove|restart", "Manage /etc/resolver/test");
  row("app start|stop|restart|show|quit", "Control the app itself");
  row("version", "Print the version");
  row("help [command]", "Show help for a command");
  console.log("");
  console.log(c.bold("Options"));
  row("--json", "Machine-readable output (stable schema)");
  row("--follow, -f", "Follow logs");
  row("--start", "Start a site after parking it");
  row("--port <n> --domain <name> --name <name> --command <cmd>", "");
  row("--socket <path>", "Override the control socket");
  row("--timeout <ms>", "Request timeout");
  console.log("");
  console.log(c.dim("Run `nodevan <command> --help` or `nodevan help <command>` for details."));
  console.log(c.dim("Exit codes: 0 ok · 2 usage · 3 app unreachable · 4 not found · 5 operation failed · 6 unsupported"));
}

function specOf(spec) {
  if (!spec.use) return spec;
  const { aliases: _aliases, examples: _examples, ...base } = COMMAND_SPECS[spec.use];
  return { ...base, ...spec };
}

function printCommandHelp(spec, path) {
  const resolved = specOf(spec);
  const name = `nodevan ${path.join(" ")}`;
  console.log(c.bold(name));
  if (resolved.summary) console.log(`  ${resolved.summary}`);
  console.log("");
  console.log(c.bold("Usage"));
  console.log(`  ${resolved.usage ?? name}`);
  for (const line of resolved.details ?? []) {
    console.log("");
    console.log(`  ${c.dim(line)}`);
  }
  if (resolved.arguments?.length) {
    console.log("");
    console.log(c.bold("Arguments"));
    for (const [label, text] of resolved.arguments) console.log(`  ${label.padEnd(18)}${text}`);
  }
  if (resolved.options?.length) {
    console.log("");
    console.log(c.bold("Options"));
    for (const [label, text] of resolved.options) console.log(`  ${label.padEnd(18)}${text}`);
  }
  if (resolved.actions) {
    console.log("");
    console.log(c.bold("Actions"));
    for (const [key, action] of Object.entries(resolved.actions)) {
      const merged = specOf(action);
      const label = [key, ...(merged.aliases ?? [])].join(", ");
      console.log(`  ${label.padEnd(18)}${merged.summary ?? ""}`);
    }
    console.log("");
    console.log(c.dim(`Run \`nodevan ${path.join(" ")} <action> --help\` for details about one action.`));
  }
  if (resolved.examples?.length) {
    console.log("");
    console.log(c.bold("Examples"));
    for (const example of resolved.examples) console.log(`  ${example}`);
  }
  if (!resolved.actions) {
    console.log("");
    console.log(c.dim("Global options: --json --socket <path> --timeout <ms>"));
    console.log(c.dim("Run `nodevan help` for all commands."));
  }
}

function editDistance(a, b) {
  const rows = Array.from({ length: a.length + 1 }, (_, index) => [index]);
  for (let j = 1; j <= b.length; j += 1) rows[0][j] = j;
  for (let i = 1; i <= a.length; i += 1) {
    for (let j = 1; j <= b.length; j += 1) {
      rows[i][j] = Math.min(
        rows[i - 1][j] + 1,
        rows[i][j - 1] + 1,
        rows[i - 1][j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1),
      );
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        rows[i][j] = Math.min(rows[i][j], rows[i - 2][j - 2] + 1);
      }
    }
  }
  return rows[a.length][b.length];
}

function suggestSuffix(word, candidates) {
  let best = null;
  let bestScore = word.length <= 4 ? 2 : 3;
  for (const candidate of candidates) {
    const score = editDistance(word.toLowerCase(), candidate.toLowerCase());
    if (score < bestScore) {
      best = candidate;
      bestScore = score;
    }
  }
  return best ? ` Did you mean '${best}'?` : "";
}

function resolveSpec(tokens) {
  let table = COMMAND_SPECS;
  let spec = null;
  const matched = [];
  for (const token of tokens) {
    const key = Object.keys(table).find(
      (candidate) => candidate === token || (table[candidate].aliases ?? []).includes(token),
    );
    if (!key) break;
    spec = table[key];
    matched.push(key);
    if (!spec.actions) break;
    table = spec.actions;
  }
  return { spec, matched };
}

function printHelp(tokens) {
  if (tokens.length === 0) {
    printOverview();
    return;
  }
  const { spec, matched } = resolveSpec(tokens);
  const path = matched.join(" ");
  if (!spec) {
    throw new CliError(
      "usage",
      `Unknown command '${tokens[0]}'.${suggestSuffix(tokens[0], Object.keys(COMMAND_SPECS))} Run \`nodevan help\` for the command list.`,
      2,
    );
  }
  const extra = tokens.slice(matched.length);
  if (extra.length > 0 && spec.actions) {
    throw new CliError(
      "usage",
      `Unknown ${path} action '${extra[0]}'.${suggestSuffix(extra[0], Object.keys(spec.actions))} Run \`nodevan ${path} --help\`.`,
      2,
    );
  }
  printCommandHelp(spec, matched);
}

function appCandidates() {
  return [
    options.app,
    process.env.NODEVAN_APP,
    path.resolve(HERE, "..", "src-tauri", "target", "release", "bundle", "macos", "Nodevan.app"),
    path.resolve(HERE, "..", "src-tauri", "target", "debug", "bundle", "macos", "Nodevan.app"),
    "/Applications/Nodevan.app",
    path.join(os.homedir(), "Applications", "Nodevan.app"),
  ].filter(Boolean);
}

function findApp() {
  const found = appCandidates().find((candidate) => fs.existsSync(candidate));
  if (!found) {
    throw new CliError(
      "app_not_found",
      "Cannot find Nodevan.app. Set NODEVAN_APP or pass --app <path>.",
      3,
    );
  }
  return found;
}

function request(method, params = {}, requestTimeout = timeout) {
  return new Promise((resolve, reject) => {
    const socket = net.createConnection(socketPath);
    let buffer = "";
    let settled = false;
    const finish = (fn, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.destroy();
      fn(value);
    };
    const timer = setTimeout(() => {
      finish(reject, new CliError("timeout", `Nodevan did not answer within ${requestTimeout}ms.`, 3));
    }, requestTimeout);

    socket.on("connect", () => {
      socket.write(`${JSON.stringify({ id: 1, method, params })}\n`);
    });
    socket.on("data", (chunk) => {
      buffer += chunk;
      const newline = buffer.indexOf("\n");
      if (newline === -1) return;
      const line = buffer.slice(0, newline);
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        finish(reject, new CliError("protocol_error", "Invalid response from Nodevan.", 1));
        return;
      }
      if (message.ok) finish(resolve, message.result);
      else {
        const error = message.error ?? {};
        finish(reject, new CliError(error.code ?? "operation_failed", error.message ?? "Command failed."));
      }
    });
    socket.on("error", (error) => {
      if (settled) return;
      const message =
        error.code === "ENOENT" || error.code === "ECONNREFUSED"
          ? `Nodevan is not running at ${socketPath}. Start it with \`nodevan app start\`.`
          : `Cannot reach Nodevan: ${error.message}`;
      finish(reject, new CliError("app_not_running", message, 3));
    });
  });
}

async function isRunning() {
  try {
    await request("ping", {}, 800);
    return true;
  } catch {
    return false;
  }
}

async function waitForApp(milliseconds = 25000) {
  const started = Date.now();
  while (Date.now() - started < milliseconds) {
    if (await isRunning()) return true;
    await new Promise((resolve) => setTimeout(resolve, 220));
  }
  return false;
}

function launchApp() {
  const app = findApp();
  const result = spawnSync("/usr/bin/open", [app], { stdio: "ignore" });
  if (result.status !== 0) {
    throw new CliError("app_not_found", `Could not open ${app}.`, 3);
  }
}

function stopApp() {
  spawnSync("/usr/bin/osascript", [
    "-e",
    `tell application id "${APP_ID}" to quit`,
  ], { stdio: "ignore" });
}

async function waitForStop(milliseconds = 15000) {
  const started = Date.now();
  while (Date.now() - started < milliseconds) {
    if (!(await isRunning())) return true;
    await new Promise((resolve) => setTimeout(resolve, 220));
  }
  return false;
}

function printJson(value) {
  console.log(JSON.stringify(value, null, 2));
}

function check(value, message, topic) {
  if (!value) {
    const hint = topic ? ` Run \`nodevan ${topic} --help\` for usage.` : "";
    throw new CliError("usage", `${message}${hint}`, 2);
  }
  return value;
}

const statusDot = (status) => {
  if (status === "running") return c.green("●");
  if (status === "starting") return c.yellow("◐");
  if (status === "error") return c.red("●");
  return c.dim("○");
};

function printStatus(view) {
  console.log(`${c.bold("Nodevan")} ${view.version}  ${c.dim(view.dataDir)}`);
  console.log(`socket ${c.dim(socketPath)}`);
  console.log("");
  console.log(c.bold("Services"));
  for (const service of view.services) {
    const ports = service.secondaryPort
      ? `${service.port}/${service.secondaryPort}`
      : `${service.port}`;
    console.log(
      `  ${statusDot(service.status)} ${service.id.padEnd(9)} ${service.status.padEnd(9)} ${c.dim(ports)} ${
        service.detail && service.status !== "running" ? c.dim(service.detail) : ""
      }`,
    );
  }
  console.log("");
  console.log(`${c.bold("Sites")} ${c.dim(`(${view.sites.length})`)}`);
  if (view.sites.length === 0) {
    console.log(c.dim("  No sites registered. Use `nodevan park <path>`."));
  }
  for (const site of view.sites) {
    console.log(
      `  ${statusDot(site.status)} ${site.domain.padEnd(26)} ${site.status.padEnd(9)} ${c.dim(`:${site.port}`)} ${c.dim(site.framework)}`,
    );
  }
  if (!view.dns.running) {
    console.log("");
    console.log(c.yellow(`DNS responder is offline${view.dns.error ? `: ${view.dns.error}` : ""}`));
  }
}

function printSiteList(sites) {
  if (sites.length === 0) {
    console.log(c.dim("No sites registered."));
    return;
  }
  for (const site of sites) {
    console.log(
      `${statusDot(site.status)} ${site.domain.padEnd(26)} ${site.status.padEnd(9)} ${c.dim(`:${site.port}`)} ${site.framework}  ${c.dim(site.path)}`,
    );
  }
}

function printServiceList(services) {
  for (const service of services) {
    const ports = service.secondaryPort
      ? `${service.port}/${service.secondaryPort}`
      : `${service.port}`;
    console.log(
      `${statusDot(service.status)} ${service.id.padEnd(9)} ${service.status.padEnd(9)} ${c.dim(ports)} ${
        service.detail ?? ""
      }`,
    );
  }
}

function printLogs(entries) {
  for (const entry of entries) {
    const time = new Date(entry.ts).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hour12: false,
    });
    const colorize =
      entry.stream === "stderr" ? c.red : entry.stream === "system" ? c.cyan : (value) => value;
    console.log(`${c.dim(time)} ${colorize(entry.line)}`);
  }
}

async function resolveLogSource(key) {
  const view = await request("status");
  if (!key) {
    if (view.sites.length === 1) {
      return { source: "site", id: view.sites[0].id, label: view.sites[0].domain };
    }
    throw new CliError(
      "usage",
      "Specify a site or service name for logs. Run `nodevan logs --help` for usage.",
      2,
    );
  }
  const normalized = key.toLowerCase();
  const site = view.sites.find(
    (entry) =>
      entry.id === key ||
      entry.domain.toLowerCase() === normalized ||
      entry.name.toLowerCase() === normalized,
  );
  if (site) return { source: "site", id: site.id, label: site.domain };
  const service = view.services.find((entry) => entry.id.toLowerCase() === normalized);
  if (service) return { source: "service", id: service.id, label: service.id };
  throw new CliError("not_found", `No site or service matches '${key}'.`, 4);
}

async function followLogs(source, id, since) {
  let cursor = Number(since ?? 0);
  const limit = Number(options.limit ?? 200);
  for (;;) {
    const entries = await request("logs", {
      source,
      id,
      since: cursor,
      limit,
    });
    if (entries.length > 0) {
      if (flags.json) {
        for (const entry of entries) console.log(JSON.stringify(entry));
      } else {
        printLogs(entries);
      }
      cursor = entries[entries.length - 1].seq;
    }
    await new Promise((resolve) => setTimeout(resolve, 450));
  }
}

async function doctor() {
  if (await isRunning()) {
    const result = await request("doctor");
    if (flags.json) printJson(result);
    else {
      console.log(`${c.bold("Nodevan doctor")} ${result.version}`);
      console.log(`  app        running (pid ${result.pid})`);
      console.log(`  socket     ${result.socket}`);
      console.log(`  data       ${result.dataDir}`);
      console.log(`  platform   ${result.platform}/${result.arch}`);
      console.log(`  binaries   caddy=${result.binaries.caddy ? "yes" : "no"} mailpit=${result.binaries.mailpit ? "yes" : "no"} mysql=${result.binaries.mysql ? "yes" : "no"}`);
      console.log(`  dns        ${result.dns.running ? "running" : "offline"} :${result.dns.port}`);
      for (const [name, value] of Object.entries(result.ports)) {
        const problem =
          value.problem === "InUse"
            ? "in use"
            : value.problem === "PermissionDenied"
              ? "permission denied"
              : value.problem;
        console.log(`  port ${name.padEnd(10)} ${value.port} ${problem ? c.yellow(problem) : c.green("free")}`);
      }
    }
    return;
  }
  const offline = {
    appRunning: false,
    socket: socketPath,
    app: appCandidates().find((candidate) => fs.existsSync(candidate)) ?? null,
    dataDir: path.join(os.homedir(), "Library", "Application Support", "Nodevan"),
    version: VERSION,
  };
  if (flags.json) printJson(offline);
  else {
    console.log(`${c.bold("Nodevan doctor")} (offline)`);
    console.log(`  app        not running`);
    console.log(`  bundle     ${offline.app ?? c.yellow("not found")}`);
    console.log(`  socket     ${offline.socket}`);
    console.log(`  data       ${offline.dataDir}`);
  }
}

function section(name) {
  return name && name.trim() ? name.trim() : "main";
}

async function main() {
  if (flags.version) {
    console.log(VERSION);
    return;
  }

  const command = positional[0];

  if (flags.help) {
    printHelp(command === "help" ? positional.slice(1) : positional);
    return;
  }
  if (!command) {
    printOverview();
    return;
  }
  if (command === "help") {
    printHelp(positional.slice(1));
    return;
  }

  const rest = positional.slice(1);

  switch (command) {
    case "version":
      console.log(`Nodevan ${VERSION}`);
      return;
    case "status": {
      const view = await request("status");
      if (flags.json) printJson(view);
      else printStatus(view);
      return;
    }
    case "doctor":
      await doctor();
      return;
    case "list":
    case "ls": {
      const sites = await request("sites.list");
      if (flags.json) printJson(sites);
      else printSiteList(sites);
      return;
    }
    case "sites": {
      const action = section(rest[0]);
      if (action === "main" || action === "list" || action === "ls") {
        const sites = await request("sites.list");
        if (flags.json) printJson(sites);
        else printSiteList(sites);
        return;
      }
      if (action === "add") {
        await park(rest[1]);
        return;
      }
      if (action === "remove" || action === "rm") {
        await unpark(rest[1]);
        return;
      }
      if (action === "editor") {
        await openEditor(rest[1]);
        return;
      }
      if (action === "edit" || action === "update") {
        const key = check(rest[1], "sites edit requires a site name.", "sites edit");
        await editSite(key);
        return;
      }
      if (["start", "stop", "restart"].includes(action)) {
        const key = check(rest[1], `sites ${action} requires a site name.`, `sites ${action}`);
        const result = await request(`sites.${action}`, { id: key });
        if (flags.json) printJson(result);
        else console.log(`${c.green(action)} ${result.site.domain} (${result.site.status})`);
        return;
      }
      if (action === "logs") {
        await logs(rest[1]);
        return;
      }
      if (action === "inspect") {
        const target = rest[1] ?? process.cwd();
        const result = await request("sites.inspect", { path: target });
        if (flags.json) printJson(result);
        else console.log(`${result.name}  ${result.framework}  ${result.packageManager}  ${result.domain}`);
        return;
      }
      throw new CliError(
        "usage",
        `Unknown sites action '${action}'.${suggestSuffix(action, Object.keys(COMMAND_SPECS.sites.actions))} Run \`nodevan sites --help\`.`,
        2,
      );
    }
    case "services": {
      const action = section(rest[0]);
      if (action === "main" || action === "list" || action === "ls") {
        const services = await request("services.list");
        if (flags.json) printJson(services);
        else printServiceList(services);
        return;
      }
      if (["start", "stop", "restart"].includes(action)) {
        const id = check(rest[1], `services ${action} requires an id.`, `services ${action}`);
        const result = await request(`services.${action}`, { id });
        if (flags.json) printJson(result);
        else console.log(`${c.green(action)} ${result.id} (${result.status})`);
        return;
      }
      if (action === "logs") {
        await logs(rest[1], "service");
        return;
      }
      throw new CliError(
        "usage",
        `Unknown services action '${action}'.${suggestSuffix(action, Object.keys(COMMAND_SPECS.services.actions))} Run \`nodevan services --help\`.`,
        2,
      );
    }
    case "logs":
      await logs(rest[0]);
      return;
    case "park":
    case "p":
      await park(rest[0]);
      return;
    case "unpark":
      await unpark(rest[0]);
      return;
    case "link":
    case "l":
      await park(undefined, rest[0]);
      return;
    case "unlink":
      await unpark(rest[0]);
      return;
    case "edit":
      await editSite(rest[0]);
      return;
    case "editor":
      await openEditor(rest[0]);
      return;
    case "expose":
      await exposeSite(rest[0], true);
      return;
    case "unexpose":
      await exposeSite(rest[0], false);
      return;
    case "tunnel":
      await tunnelSite(rest[0], true);
      return;
    case "untunnel":
      await tunnelSite(rest[0], false);
      return;
    case "start":
    case "stop":
    case "restart": {
      const key = check(rest[0], `${command} requires a site name.`, command);
      const result = await request(`sites.${command}`, { id: key });
      if (flags.json) printJson(result);
      else console.log(`${c.green(command)} ${result.site.domain} (${result.site.status})`);
      return;
    }
    case "open":
    case "o": {
      if (rest[0]) {
        const result = await request("open.site", { id: rest[0] });
        if (flags.json) printJson(result);
        else console.log(`Opened ${result.opened}`);
      } else {
        if (!(await isRunning())) {
          launchApp();
          await waitForApp();
        }
        await request("app.show");
        if (!flags.json) console.log("Nodevan is visible in the menu bar.");
      }
      return;
    }
    case "trust": {
      const result = await request("onboarding.trust", {}, 180000);
      if (flags.json) printJson(result);
      else console.log("Local CA trusted.");
      return;
    }
    case "dns": {
      const action = section(rest[0]);
      if (!["install", "remove", "restart"].includes(action)) {
        throw new CliError(
          "usage",
          `dns requires install, remove, or restart.${suggestSuffix(action, Object.keys(COMMAND_SPECS.dns.actions))} Run \`nodevan dns --help\`.`,
          2,
        );
      }
      const method =
        action === "install"
          ? "onboarding.install_dns"
          : action === "remove"
            ? "onboarding.remove_dns"
            : "onboarding.restart_dns";
      const result = await request(method, {}, 180000);
      if (flags.json) printJson(result);
      else console.log(`DNS ${action} complete.`);
      return;
    }
    case "secure":
    case "unsecure":
    case "isolate":
    case "use": {
      const result = await request(command, { name: rest[0], version: rest[0] });
      if (flags.json) printJson(result);
      return;
    }
    case "app": {
      const action = section(rest[0]);
      if (action === "main" || action === "status") {
        if (await isRunning()) {
          const view = await request("status");
          if (flags.json) printJson(view);
          else console.log(`Nodevan is running (${view.version}).`);
        } else {
          if (flags.json) printJson({ running: false, socket: socketPath });
          else console.log("Nodevan is not running.");
        }
        return;
      }
      if (action === "start") {
        if (await isRunning()) {
          if (flags.json) printJson({ running: true, started: false });
          else console.log("Nodevan is already running.");
        } else {
          launchApp();
          if (!(await waitForApp())) {
            throw new CliError("app_unavailable", "Nodevan did not start in time.", 3);
          }
          if (flags.json) printJson({ running: true, started: true });
          else console.log("Nodevan started.");
        }
        return;
      }
      if (action === "stop") {
        if (await isRunning()) {
          stopApp();
          if (!(await waitForStop())) {
            throw new CliError("operation_failed", "Nodevan did not stop in time.", 5);
          }
          if (flags.json) printJson({ running: false, stopped: true });
          else console.log("Nodevan stopped.");
        } else if (flags.json) printJson({ running: false, stopped: false });
        else console.log("Nodevan is not running.");
        return;
      }
      if (action === "restart") {
        if (await isRunning()) {
          stopApp();
          await waitForStop();
        }
        launchApp();
        if (!(await waitForApp())) {
          throw new CliError("app_unavailable", "Nodevan did not start in time.", 3);
        }
        if (flags.json) printJson({ running: true, restarted: true });
        else console.log("Nodevan restarted.");
        return;
      }
      if (action === "show") {
        if (!(await isRunning())) launchApp();
        if (!(await waitForApp())) {
          throw new CliError("app_unavailable", "Nodevan did not start in time.", 3);
        }
        await request("app.show");
        if (flags.json) printJson({ shown: true });
        else console.log("Nodevan is visible.");
        return;
      }
      if (action === "quit") {
        if (await isRunning()) await request("app.quit");
        if (flags.json) printJson({ quitting: true });
        else console.log("Nodevan quitting.");
        return;
      }
      throw new CliError(
        "usage",
        `Unknown app action '${action}'.${suggestSuffix(action, Object.keys(COMMAND_SPECS.app.actions))} Run \`nodevan app --help\`.`,
        2,
      );
    }
    default:
      throw new CliError(
        "usage",
        `Unknown command '${command}'.${suggestSuffix(command, Object.keys(COMMAND_SPECS))} Run \`nodevan help\` for the command list.`,
        2,
      );
  }
}

async function park(explicitPath, domain, forcedName) {
  const target = path.resolve(explicitPath ?? process.cwd());
  if (!fs.existsSync(target) || !fs.statSync(target).isDirectory()) {
    throw new CliError("invalid_argument", `${target} is not a directory.`, 2);
  }
  if (!(await isRunning())) {
    throw new CliError("app_not_running", "Nodevan is not running. Start it with `nodevan app start`.", 3);
  }
  const params = {
    path: target,
    autoStart: flags.start,
  };
  if (domain ?? options.domain) params.domain = domain ?? options.domain;
  if (forcedName ?? options.name) params.name = forcedName ?? options.name;
  if (options.port) params.port = Number(options.port);
  if (options.command) params.startCommand = options.command;
  const result = await request("sites.add", params);
  if (flags.json) printJson(result);
  else {
    console.log(`${c.green("parked")} ${result.site.domain}  ${c.dim(`:${result.site.port}`)}  ${c.dim(result.site.path)}`);
  }
}

async function exposeSite(key, enabled) {
  const topic = enabled ? "expose" : "unexpose";
  const target = check(key, `${topic} requires a site name.`, topic);
  const result = await request("sites.expose", { id: target, enabled });
  if (flags.json) printJson(result);
  else if (!enabled) console.log(`${c.green("hidden")} ${result.site.domain}`);
  else if (result.url) console.log(`${c.green("exposed")} ${result.url}  ${c.dim("on your network")}`);
  else console.log(`${c.green("exposed")} ${result.site.domain}  ${c.dim("no LAN address found")}`);
}

async function tunnelSite(key, enabled) {
  const topic = enabled ? "tunnel" : "untunnel";
  const target = check(key, `${topic} requires a site name.`, topic);
  const result = await request("sites.tunnel", { id: target, enabled });
  if (!enabled) {
    if (flags.json) printJson(result);
    else console.log(`${c.green("closed")} ${result.site.domain} tunnel`);
    return;
  }
  let url = result.tunnel?.url ?? null;
  for (let attempt = 0; attempt < 120 && !url; attempt += 1) {
    if (result.tunnel?.status === "error") break;
    await new Promise((resolve) => setTimeout(resolve, 1000));
    const view = await request("status");
    const tunnel = view.tunnel;
    if (tunnel?.siteId === result.site.id) {
      result.tunnel = tunnel;
      if (tunnel.status === "error") break;
      url = tunnel.url ?? null;
    }
  }
  if (flags.json) {
    printJson(result);
    return;
  }
  if (url) console.log(`${c.green("tunnel")} ${url}  ${c.dim("public")}`);
  else if (result.tunnel?.status === "error")
    throw new CliError("operation_failed", result.tunnel.error ?? "Tunnel failed.", 5);
  else console.log(`${c.green("tunnel")} starting… check \`nodevan status\``);
}

async function openEditor(key) {
  const target = check(key, "editor requires a site name.", "editor");
  const result = await request("open.editor", { id: target });
  if (flags.json) printJson(result);
  else console.log(`${c.green("opened")} ${result.opened}  ${c.dim(`in ${result.editor}`)}`);
}

async function editSite(key) {
  const target = check(key, "edit requires a site name.", "edit");
  const params = { id: target };
  if (options.domain) params.domain = options.domain;
  if (options.name) params.name = options.name;
  if (options.port) params.port = Number(options.port);
  if (options.command) params.startCommand = options.command;
  if (Object.keys(params).length === 1) {
    throw new CliError(
      "usage",
      "edit needs at least one of --domain, --port, --name or --command. Run `nodevan edit --help` for usage.",
      2,
    );
  }
  const result = await request("sites.update", params);
  if (flags.json) printJson(result);
  else {
    const site = result.site;
    console.log(
      `${c.green("edited")} ${site.domain}  ${c.dim(`:${site.port}`)}  ${c.dim(site.status)}`,
    );
  }
}

async function unpark(key) {
  if (!(await isRunning())) {
    throw new CliError("app_not_running", "Nodevan is not running. Start it with `nodevan app start`.", 3);
  }
  const target = key ?? process.cwd();
  const result = await request("sites.remove", { id: target });
  if (flags.json) printJson(result);
  else console.log(`${c.green("unparked")} ${result.domain}`);
}

async function logs(key, forcedSource) {
  const source = await resolveLogSource(key);
  if (forcedSource === "service" && source.source !== "service") {
    throw new CliError("invalid_argument", `${key} is a site, not a service.`, 2);
  }
  const since = Number(options.since ?? 0);
  const limit = Number(options.limit ?? 200);
  const entries = await request("logs", {
    source: source.source,
    id: source.id,
    since,
    limit,
  });
  if (flags.json) printJson(entries);
  else printLogs(entries);
  if (flags.follow) await followLogs(source.source, source.id, entries.at(-1)?.seq ?? since);
}

try {
  await main();
} catch (error) {
  const cliError =
    error instanceof CliError
      ? error
      : new CliError("operation_failed", error instanceof Error ? error.message : String(error));
  if (flags.json) {
    console.error(
      JSON.stringify({
        ok: false,
        error: { code: cliError.code, message: cliError.message },
      }),
    );
  } else {
    console.error(`${c.red("nodevan:")} ${cliError.message}`);
  }
  process.exit(cliError.exitCode);
}
