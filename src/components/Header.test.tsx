import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Header } from "./Header";

function renderHeader(handlers: { onOpenWindow?: () => void } = {}) {
  return render(
    <Header
      runningSites={2}
      totalSites={3}
      drawerOpen={false}
      onToggleDrawer={() => {}}
      onOpenWindow={handlers.onOpenWindow ?? (() => {})}
      onSettings={() => {}}
    />,
  );
}

afterEach(cleanup);

describe("Header", () => {
  it("opens the regular app window", () => {
    const onOpenWindow = vi.fn();
    renderHeader({ onOpenWindow });

    fireEvent.click(screen.getByRole("button", { name: "Open window" }));

    expect(onOpenWindow).toHaveBeenCalledTimes(1);
  });
});
