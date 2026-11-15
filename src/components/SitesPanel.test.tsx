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

function renderPanel(
  target: Site,
  handlers: {
    onStart?: () => void;
    onStop?: () => void;
    onExpose?: () => void;
    onShowExpose?: () => void;
  } = {},
) {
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
      onExpose={handlers.onExpose ?? (() => {})}
      onShowExpose={handlers.onShowExpose ?? (() => {})}
      onToggleExpose={() => {}}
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

describe("SitesPanel share menu", () => {
  it("offers sharing for a running, unexposed site", () => {
    const onExpose = vi.fn();
    renderPanel(site({ status: "running", pid: 12 }), { onExpose });

    fireEvent.click(screen.getByRole("button", { name: "More actions for store-api.test" }));
    const item = screen.getByRole("menuitem", { name: /share with other devices/i });
    fireEvent.click(item);

    expect(onExpose).toHaveBeenCalledTimes(1);
  });

  it("opens the info dialog instead of copying a URL when exposed", () => {
    const onShowExpose = vi.fn();
    renderPanel(
      site({
        status: "running",
        pid: 12,
        exposed: true,
        exposeUrl: "https://192.168.1.42:8090",
      }),
      { onShowExpose },
    );

    fireEvent.click(screen.getByRole("button", { name: "More actions for store-api.test" }));
    expect(screen.queryByRole("menuitem", { name: /copy lan url/i })).toBeNull();

    fireEvent.click(screen.getByRole("menuitem", { name: /expose info/i }));
    expect(onShowExpose).toHaveBeenCalledTimes(1);
  });
});
