import { ArrowRight, ShieldAlert } from "lucide-react";
import type { AppState } from "../types";

export function OnboardingBanner({
  state,
  onConfigure,
}: {
  state: AppState;
  onConfigure: () => void;
}) {
  let message: string | null = null;

  if (!state.onboarding.dnsResolverInstalled) {
    message = "Local .test DNS is not set up yet";
  } else if (!state.dns.running) {
    message = "The local DNS responder is offline";
  }

  if (!message) return null;

  return (
    <div className="flex shrink-0 items-center gap-2 border-b border-amber-300/10 bg-amber-300/[0.055] px-3 py-1.5">
      <ShieldAlert className="size-3 shrink-0 text-amber-300/90" />
      <p className="min-w-0 flex-1 truncate text-[9.5px] text-amber-100/80">
        {message}
      </p>
      <button
        type="button"
        onClick={onConfigure}
        className="inline-flex shrink-0 items-center gap-0.5 rounded-md px-1 py-0.5 text-[9.5px] font-semibold text-amber-200 transition-colors hover:bg-amber-300/10 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-amber-300/50"
      >
        Set up
        <ArrowRight className="size-2.5" />
      </button>
    </div>
  );
}
