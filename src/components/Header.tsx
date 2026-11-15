import { AppWindow, Settings, Terminal } from "lucide-react";
import { VMark } from "./VMark";
import { IconButton } from "./primitives";
import { cn } from "../lib/format";

export function Header({
  runningSites,
  totalSites,
  drawerOpen,
  onToggleDrawer,
  onOpenWindow,
  onSettings,
}: {
  runningSites: number;
  totalSites: number;
  drawerOpen: boolean;
  onToggleDrawer: () => void;
  onOpenWindow: () => void;
  onSettings: () => void;
}) {
  return (
    <header className="flex h-[50px] shrink-0 items-center gap-2.5 border-b border-white/[0.06] px-3">
      <div className="relative grid size-7 shrink-0 place-items-center rounded-[9px] bg-[#554293] ring-1 ring-inset ring-white/15">
        <VMark className="h-5 w-6 text-[#DCD9EE]" />
        <span
          className={cn(
            "absolute -bottom-0.5 -right-0.5 size-2 rounded-full border-2 border-[#0F172A]",
            runningSites > 0 ? "bg-emerald-400" : "bg-zinc-600",
          )}
        />
      </div>

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <h1 className="truncate text-[13px] font-semibold tracking-[-0.015em] text-zinc-100">
            Nodevan
          </h1>
          <span className="rounded-full bg-white/[0.05] px-1.5 py-px text-[9.5px] font-medium tabular-nums text-zinc-400 ring-1 ring-inset ring-white/[0.06]">
            {totalSites} {totalSites === 1 ? "site" : "sites"}
          </span>
        </div>
        <p className="mt-0.5 text-[9.5px] leading-none text-zinc-400">
          Local dev, handled.
        </p>
      </div>

      <span
        className={cn(
          "inline-flex h-[20px] items-center gap-1.5 rounded-full px-2 text-[9.5px] font-medium ring-1 ring-inset",
          runningSites > 0
            ? "bg-emerald-400/[0.08] text-emerald-300 ring-emerald-400/20"
            : "bg-white/[0.04] text-zinc-400 ring-white/[0.06]",
        )}
      >
        <span
          className={cn(
            "size-1.5 rounded-full",
            runningSites > 0 ? "bg-emerald-400" : "bg-zinc-600",
          )}
        />
        {runningSites > 0 ? `${runningSites} running` : "Idle"}
      </span>

      <div className="flex items-center gap-0.5">
        <IconButton label="Open window" onClick={onOpenWindow}>
          <AppWindow className="size-3.5" />
        </IconButton>
        <IconButton
          label={drawerOpen ? "Hide logs" : "Show logs"}
          onClick={onToggleDrawer}
          active={drawerOpen}
        >
          <Terminal className="size-3.5" />
        </IconButton>
        <IconButton label="Settings" onClick={onSettings}>
          <Settings className="size-3.5" />
        </IconButton>
      </div>
    </header>
  );
}
