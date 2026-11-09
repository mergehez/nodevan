import { describe, expect, it } from "vitest";
import {
  cn,
  formatUptime,
  mergeLogs,
  portLabel,
  shortenPath,
  statusColor,
} from "./format";
import type { LogEntry } from "../types";

function entry(seq: number, line = `line ${seq}`): LogEntry {
  return { seq, ts: seq * 1000, stream: "stdout", line };
}

describe("mergeLogs", () => {
  it("merges by sequence and keeps order", () => {
    const merged = mergeLogs([entry(1), entry(3)], [entry(2), entry(4)]);
    expect(merged.map((item) => item.seq)).toEqual([1, 2, 3, 4]);
  });

  it("replaces duplicate sequence numbers", () => {
    const merged = mergeLogs([entry(1, "old")], [entry(1, "new")]);
    expect(merged).toHaveLength(1);
    expect(merged[0].line).toBe("new");
  });

  it("caps the buffer", () => {
    const existing = Array.from({ length: 4 }, (_, index) => entry(index + 1));
    const merged = mergeLogs(existing, [entry(5), entry(6)], 4);
    expect(merged.map((item) => item.seq)).toEqual([3, 4, 5, 6]);
  });
});

describe("formatting", () => {
  it("formats uptime at useful resolutions", () => {
    expect(formatUptime(null, 0)).toBeNull();
    expect(formatUptime(1000, 4000)).toBe("just now");
    expect(formatUptime(1000, 13_000)).toBe("12s");
    expect(formatUptime(1000, 1000 + 12 * 60_000)).toBe("12m");
    expect(formatUptime(1000, 1000 + 65 * 60_000)).toBe("1h 5m");
  });

  it("maps statuses to colors", () => {
    expect(statusColor("running")).toContain("emerald");
    expect(statusColor("starting")).toContain("amber");
    expect(statusColor("error")).toContain("rose");
    expect(statusColor("stopped")).toContain("zinc");
  });

  it("joins class names and handles ports/paths", () => {
    expect(cn("a", false, null, "b")).toBe("a b");
    expect(portLabel(1025, 8025)).toBe("1025 → 8025");
    expect(portLabel(3306, null)).toBe("3306");
    expect(shortenPath("/Users/you/code/app")).toBe("/Users/you/code/app");
    expect(shortenPath("/a/very/long/location/for/a/project/folder", 18)).toContain(
      "…/",
    );
  });
});
