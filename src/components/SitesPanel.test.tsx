import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { SitesPanel } from "./SitesPanel";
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
    status: "stopped",
    pid: null,
    startedAt: null,
    error: null,
    url: "https://store-api.test",
    exposed: false,
    exposeUrl: null,
    ...overrides,
  };
}

function renderPanel(target: Site, handlers: { onStart?: () => void; onStop?: () => void } = {}) {
  return render(
    <SitesPanel
      sites={[target]}
      now={Date.now()}
      busyId={null}
      editorLabel="VS Code"
      onAdd={() => {}}
      onOpen={() => {}}
      onLogs={() => {}}
      onEdit={() => {}}
      onOpenEditor={() => {}}
      onExpose={() => {}}
      onToggleExpose={() => {}}
      onNotice={() => {}}
      onStart={handlers.onStart ?? (() => {})}
      onStop={handlers.onStop ?? (() => {})}
      onRemove={() => {}}
    />,
  );
}

afterEach(cleanup);

describe("SitesPanel start button", () => {
  it("offers a cancel action while the site is starting", () => {
    const onStop = vi.fn();
    renderPanel(site({ status: "starting" }), { onStop });

    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(cancel.getAttribute("title")).toBeNull();

    fireEvent.pointerOver(cancel);
    expect(screen.getByRole("tooltip").textContent).toBe("Cancel");

    fireEvent.click(cancel);
    expect(onStop).toHaveBeenCalledTimes(1);
  });

  it("shows a normal start button when the site is stopped", () => {
    renderPanel(site());

    expect(screen.getByRole("button", { name: "Start store-api.test" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  });
});
