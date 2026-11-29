import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const CLI = path.join(path.dirname(fileURLToPath(import.meta.url)), "nodevan.js");

function run(...args) {
  return spawnSync(process.execPath, [CLI, ...args], { encoding: "utf8" });
}

describe("nodevan help", () => {
  it("prints the overview with no arguments", () => {
    const result = run("--help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("Usage");
    expect(result.stdout).toContain("sites <action>");
    expect(result.stdout).toContain("nodevan <command> --help");
  });

  it("prints the overview for `help`", () => {
    const result = run("help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("Local Node.js Development Environment");
  });

  it("prints help for a single command", () => {
    const result = run("list", "--help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("nodevan list");
    expect(result.stdout).toContain("List registered sites");
    expect(result.stdout).toContain("--json");
    expect(result.stdout).not.toContain("Local Node.js Development Environment");
  });

  it("prints help for a grouped action", () => {
    const result = run("sites", "add", "--help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("nodevan sites add");
    expect(result.stdout).toContain("--domain <name>");
    expect(result.stdout).toContain("Register a project folder");
  });

  it("keeps grouped usage lines scoped to the group", () => {
    const result = run("sites", "start", "--help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("nodevan sites start <name>");
    expect(result.stdout).not.toContain("nodevan start <name>");
  });

  it("supports `help <command>` and `help <group> <action>`", () => {
    expect(run("help", "logs").stdout).toContain("--follow, -f");
    expect(run("help", "sites", "remove").stdout).toContain("nodevan sites remove");
  });

  it("lists actions for a group", () => {
    const result = run("sites", "--help");
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("Actions");
    expect(result.stdout).toContain("inspect");
    expect(result.stdout).toContain("Run `nodevan sites <action> --help`");
  });

  it("resolves aliases to the canonical command", () => {
    expect(run("o", "--help").stdout).toContain("nodevan open");
    expect(run("ls", "--help").stdout).toContain("nodevan list");
    expect(run("sites", "rm", "--help").stdout).toContain("nodevan sites remove");
  });

  it("points usage errors at the matching help page", () => {
    const result = run("start");
    expect(result.status).toBe(2);
    expect(result.stderr).toContain("nodevan start --help");
  });

  it("suggests the closest command on typos", () => {
    const result = run("lst", "--help");
    expect(result.status).toBe(2);
    expect(result.stderr).toContain("Did you mean 'list'?");
  });

  it("suggests the closest action on typos", () => {
    const result = run("sites", "lst", "--help");
    expect(result.status).toBe(2);
    expect(result.stderr).toContain("Did you mean 'list'?");
    expect(result.stderr).toContain("nodevan sites --help");
  });

  it("reports unknown commands as usage errors", () => {
    const result = run("nonsense", "--help");
    expect(result.status).toBe(2);
    expect(result.stderr).toContain("Unknown command 'nonsense'");
  });
});
