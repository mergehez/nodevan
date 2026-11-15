import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { ExposeModal } from "./ExposeModal";
import type { Site, TunnelState } from "../types";

function site(overrides: Partial<Site> = {}): Site {
  return {
    id: "abc",
    name: "store-api",
    domain: "store-api.test",
    path: "/tmp/store-api",
    startCommand: "npm run dev",
    port: 4100,
    framework: "Vite",
    nodeVersion: "22",
    createdAt: 1,
    status: "running",
    pid: 1234,
    startedAt: 1,
    error: null,
    url: "https://store-api.test",
    exposed: true,
    exposeUrl: "https://192.168.1.42:8090",
    ...overrides,
  };
}

function tunnel(overrides: Partial<TunnelState> = {}): TunnelState {
  return {
    siteId: "abc",
    url: null,
    status: "starting",
    error: null,
    ...overrides,
  };
}

function renderModal(overrides: { site?: Partial<Site>; tunnel?: TunnelState | null } = {}) {
  return render(
    <ExposeModal
      site={site(overrides.site)}
      tunnel={overrides.tunnel ?? null}
      caUrl="http://192.168.1.42:8091/nodevan-ca.crt"
      onClose={() => {}}
      onToggleLan={() => {}}
      onStartTunnel={() => {}}
      onStopTunnel={() => {}}
    />,
  );
}

afterEach(cleanup);

describe("ExposeModal", () => {
  it("shows the LAN URL with a QR code", () => {
    const { container } = renderModal();

    expect(screen.getByText("https://192.168.1.42:8090")).toBeTruthy();
    expect(screen.getByText(/store-api\.test · port 4100/)).toBeTruthy();
    expect(screen.getByText("http://192.168.1.42:8091/nodevan-ca.crt")).toBeTruthy();
    expect(container.querySelector("svg[aria-label*='CA certificate QR code']")).toBeTruthy();
    expect(container.querySelector("svg[aria-label*='on your network QR code']")).toBeTruthy();
  });

  it("explains when no LAN address is available", () => {
    renderModal({ site: { exposeUrl: null } });

    expect(screen.getByText(/no LAN address found/i)).toBeTruthy();
    expect(screen.queryByText("https://192.168.1.42:8090")).toBeNull();
  });

  it("shows the public tunnel URL and QR once running", () => {
    const { container } = renderModal({
      tunnel: tunnel({
        status: "running",
        url: "https://quick-fox-lake.trycloudflare.com",
      }),
    });

    expect(screen.getByText("https://quick-fox-lake.trycloudflare.com")).toBeTruthy();
    expect(container.querySelector("svg[aria-label*='public link QR code']")).toBeTruthy();
    expect(screen.getByRole("button", { name: /stop tunnel/i })).toBeTruthy();
  });

  it("shows a starting state while cloudflared boots", () => {
    renderModal({ tunnel: tunnel({ status: "starting" }) });

    expect(screen.getByText(/starting tunnel/i)).toBeTruthy();
  });

  it("shows the tunnel error with a retry action", () => {
    renderModal({
      tunnel: tunnel({ status: "error", error: "Could not download cloudflared" }),
    });

    expect(screen.getByText("Could not download cloudflared")).toBeTruthy();
    expect(screen.getByRole("button", { name: /try again/i })).toBeTruthy();
  });
});
