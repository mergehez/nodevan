import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { ExposeModal } from "./ExposeModal";
import type { Site } from "../types";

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
    exposeUrl: "http://192.168.1.42:8090",
    ...overrides,
  };
}

afterEach(cleanup);

describe("ExposeModal", () => {
  it("shows the LAN URL with a QR code", () => {
    const { container } = render(
      <ExposeModal site={site()} onClose={() => {}} onStop={() => {}} />,
    );

    expect(screen.getByText("http://192.168.1.42:8090")).toBeTruthy();
    expect(screen.getByText(/store-api\.test is served/i)).toBeTruthy();
    const qr = container.querySelector("svg[aria-label*='QR code']");
    expect(qr).toBeTruthy();
    expect(qr?.querySelector("path")).toBeTruthy();
  });

  it("explains when no LAN address is available", () => {
    render(
      <ExposeModal
        site={site({ exposeUrl: null })}
        onClose={() => {}}
        onStop={() => {}}
      />,
    );

    expect(screen.getByText(/could not find a LAN address/i)).toBeTruthy();
    expect(screen.queryByText("http://192.168.1.42:8090")).toBeNull();
  });
});
