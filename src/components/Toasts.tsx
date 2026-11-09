import { useEffect } from "react";
import { CircleAlert, CircleCheck, TriangleAlert, X } from "lucide-react";
import type { Notice } from "../types";
import { cn } from "../lib/format";
import { IconButton } from "./primitives";

const tone = {
  info: {
    wrap: "border-emerald-400/15 bg-[#0E2433]/95 text-emerald-100/90",
    icon: "text-emerald-300",
  },
  warn: {
    wrap: "border-amber-300/20 bg-[#2A2312]/95 text-amber-100/90",
    icon: "text-amber-300",
  },
  error: {
    wrap: "border-rose-400/20 bg-[#2A1520]/95 text-rose-100/90",
    icon: "text-rose-300",
  },
} as const;

function ToastItem({
  notice,
  onDismiss,
}: {
  notice: Notice;
  onDismiss: () => void;
}) {
  const styles = tone[notice.level];

  useEffect(() => {
    const timer = window.setTimeout(onDismiss, 5200);
    return () => window.clearTimeout(timer);
  }, [onDismiss]);

  return (
    <div
      role="status"
      className={cn(
        "pointer-events-auto flex w-full items-start gap-1.5 rounded-lg border px-2 py-1.5 shadow-lg backdrop-blur-md animate-slide-up",
        styles.wrap,
      )}
    >
      {notice.level === "error" ? (
        <CircleAlert className={cn("mt-px size-3 shrink-0", styles.icon)} />
      ) : notice.level === "warn" ? (
        <TriangleAlert className={cn("mt-px size-3 shrink-0", styles.icon)} />
      ) : (
        <CircleCheck className={cn("mt-px size-3 shrink-0", styles.icon)} />
      )}
      <p className="min-w-0 flex-1 text-[9.5px] leading-snug">{notice.message}</p>
      <IconButton
        label="Dismiss notification"
        onClick={onDismiss}
        className="-my-0.5 -mr-1 size-5 text-current opacity-50 hover:bg-white/10 hover:opacity-100"
      >
        <X className="size-2.5" />
      </IconButton>
    </div>
  );
}

export function Toasts({
  notices,
  onDismiss,
}: {
  notices: Notice[];
  onDismiss: (id: number) => void;
}) {
  return (
    <div className="pointer-events-none fixed inset-x-0 top-[56px] z-50 flex flex-col gap-1.5 px-3">
      {notices.map((notice) => (
        <ToastItem
          key={notice.id}
          notice={notice}
          onDismiss={() => onDismiss(notice.id)}
        />
      ))}
    </div>
  );
}
