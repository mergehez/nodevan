import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { PortConflictModal } from "./PortConflictModal";
import type { Site } from "../types";

const site: Site = {
  id: "abc",
  name: "store-api",
  domain: "store-api.test",
  path: "/tmp/store-api",
  startCommand: "npm run dev",
  port: 4100,
  framework: "Vite",
  nodeVersion: "22",
  createdAt: 1,
  status: "error",
  pid: null,
  startedAt: null,
  error: "Port 4100 is already in use by another process.",
  url: "https://store-api.test",
  exposed: false,
  exposeUrl: null,
};

const owner = {
  port: 4100,
  pid: 4321,
  command: "node /tmp/old-server.js",
  cwd: "/tmp/store-api",
};

afterEach(cleanup);

describe("PortConflictModal", () => {
  it("shows the process holding the port and kills it", () => {
    const onKill = vi.fn();
    render(
      <PortConflictModal
        site={site}
        owner={owner}
        busy={false}
        onCancel={() => {}}
        onKill={onKill}
      />,
    );

    expect(screen.getByText("node /tmp/old-server.js")).toBeTruthy();
    expect(screen.getByText("4321")).toBeTruthy();
    expect(screen.getByText("/tmp/store-api")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /kill process/i }));
    expect(onKill).toHaveBeenCalledTimes(1);
  });

  it("disables killing while the process is being stopped", () => {
    render(
      <PortConflictModal
        site={site}
        owner={owner}
        busy
        onCancel={() => {}}
        onKill={() => {}}
      />,
    );

    const button = screen.getByRole("button", { name: /killing/i }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
  });
});
