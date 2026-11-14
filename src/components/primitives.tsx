import { useState } from "react";
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { createPortal } from "react-dom";
import { Loader2, X } from "lucide-react";
import { cn, statusColor } from "../lib/format";
import type { ServiceStatus, SiteStatus } from "../types";

/// Styled tooltip rendered in a portal so it is never clipped by the panel or
/// a card's rounded overflow.
export function Tooltip({ label, children }: { label: string; children: ReactNode }) {
  const [position, setPosition] = useState<{
    x: number;
    y: number;
    below: boolean;
  } | null>(null);

  const show = (element: HTMLElement) => {
    const rect = element.getBoundingClientRect();
    const x = Math.min(Math.max(rect.left + rect.width / 2, 48), window.innerWidth - 48);
    const below = rect.top < 48;
    setPosition({ x, y: below ? rect.bottom + 8 : rect.top - 8, below });
  };

  return (
    <span
      className="inline-flex shrink-0"
      onPointerOver={(event) => show(event.currentTarget)}
      onPointerLeave={() => setPosition(null)}
      onPointerDown={() => setPosition(null)}
      onFocusCapture={(event) => show(event.currentTarget)}
      onBlurCapture={() => setPosition(null)}
    >
      {children}
      {position
        ? createPortal(
            <span
              role="tooltip"
              style={{ left: position.x, top: position.y }}
              className={cn(
                "pointer-events-none fixed z-[70] whitespace-nowrap rounded-md border border-white/10 bg-[#0b1220]/95 px-1.5 py-1 text-[9.5px] font-medium leading-none text-zinc-200 shadow-[0_8px_20px_rgba(0,0,0,0.5)]",
                "animate-fade-in -translate-x-1/2",
                position.below ? "translate-y-0" : "-translate-y-full",
              )}
            >
              {label}
            </span>,
            document.body,
          )
        : null}
    </span>
  );
}

export function IconButton({
  label,
  active,
  danger,
  className,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  label: string;
  active?: boolean;
  danger?: boolean;
}) {
  return (
    <Tooltip label={label}>
      <button
        type="button"
        aria-label={label}
        className={cn(
        "inline-grid size-7 shrink-0 place-items-center rounded-lg text-zinc-400 transition-colors",
        "hover:bg-white/[0.07] hover:text-zinc-100",
        "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/60",
        "disabled:pointer-events-none disabled:opacity-30",
        active && "bg-white/[0.07] text-zinc-100",
        danger && "hover:bg-rose-500/10 hover:text-rose-300",
        className,
      )}
        {...props}
      >
        {children}
      </button>
    </Tooltip>
  );
}

export function StatusDot({
  status,
  className,
}: {
  status: SiteStatus | ServiceStatus;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "relative inline-flex size-1.5 shrink-0 rounded-full",
        statusColor(status),
        status === "running" && "shadow-[0_0_0_3px_rgba(16,185,129,0.12)]",
        status === "starting" && "animate-pulse-dot",
        className,
      )}
    />
  );
}

export function SectionLabel({
  children,
  className,
  trailing,
}: {
  children: ReactNode;
  className?: string;
  trailing?: ReactNode;
}) {
  return (
    <div className={cn("flex items-center justify-between px-0.5", className)}>
      <span className="text-[9.5px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
        {children}
      </span>
      {trailing}
    </div>
  );
}

export function Badge({
  children,
  tone = "neutral",
  className,
}: {
  children: ReactNode;
  tone?: "neutral" | "green" | "amber" | "rose";
  className?: string;
}) {
  const tones = {
    neutral: "bg-white/[0.055] text-zinc-400 ring-white/[0.07]",
    green: "bg-emerald-400/10 text-emerald-300 ring-emerald-400/20",
    amber: "bg-amber-300/10 text-amber-200 ring-amber-300/20",
    rose: "bg-rose-400/10 text-rose-300 ring-rose-400/20",
  } as const;
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-full px-1.5 py-0.5 text-[9.5px] font-medium ring-1 ring-inset",
        tones[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}

export function Spinner({ className }: { className?: string }) {
  return <Loader2 className={cn("size-3.5 animate-spin", className)} />;
}

export function Toggle({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative h-[18px] w-[30px] shrink-0 rounded-full border transition-colors",
        "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/60",
        checked
          ? "border-emerald-400/40 bg-emerald-400/25"
          : "border-white/10 bg-white/[0.06]",
      )}
    >
      <span
        className={cn(
          "absolute top-[2px] size-3 rounded-full shadow-sm transition-all",
          checked ? "left-[14px] bg-emerald-300" : "left-[2px] bg-zinc-500",
        )}
      />
    </button>
  );
}

export function Modal({
  title,
  subtitle,
  onClose,
  children,
  footer,
  widthClass = "max-w-[392px]",
}: {
  title: string;
  subtitle?: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  widthClass?: string;
}) {
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center p-3">
      <button
        type="button"
        aria-label="Close dialog"
        className="absolute inset-0 animate-fade-in bg-black/60 backdrop-blur-[2px]"
        onClick={onClose}
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={cn(
          "relative flex max-h-[calc(100vh-24px)] w-full flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#111C33] shadow-[0_30px_90px_rgba(0,0,0,0.65)] animate-pop-in",
          widthClass,
        )}
      >
        <div className="flex shrink-0 items-start gap-3 border-b border-white/[0.06] px-4 pb-3 pt-3.5">
          <div className="min-w-0 flex-1">
            <h2 className="text-[13px] font-semibold tracking-[-0.01em] text-zinc-100">
              {title}
            </h2>
            {subtitle ? (
              <p className="mt-0.5 text-[10.5px] leading-relaxed text-zinc-400">
                {subtitle}
              </p>
            ) : null}
          </div>
          <IconButton label="Close" onClick={onClose} className="-mr-1 -mt-0.5">
            <X className="size-3.5" strokeWidth={2.2} />
          </IconButton>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">{children}</div>
        {footer ? (
          <div className="flex shrink-0 items-center justify-end gap-2 border-t border-white/[0.06] bg-black/20 px-4 py-2.5">
            {footer}
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function Field({
  label,
  hint,
  children,
  className,
}: {
  label: string;
  hint?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <label className={cn("block", className)}>
      <span className="mb-1 flex items-baseline justify-between gap-2">
        <span className="text-[10px] font-medium text-zinc-400">{label}</span>
        {hint ? (
          <span className="text-[9.5px] text-zinc-500">{hint}</span>
        ) : null}
      </span>
      {children}
    </label>
  );
}

export const inputClass =
  "h-8 w-full rounded-lg border border-white/[0.08] bg-black/30 px-2.5 text-[11px] text-zinc-100 placeholder:text-zinc-500 outline-none transition-colors focus:border-brand-400/40 focus:ring-1 focus:ring-brand-400/20 disabled:opacity-50";

export function Button({
  children,
  variant = "secondary",
  className,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "cyan" | "secondary" | "ghost" | "danger";
}) {
  const variants = {
    primary:
      "bg-brand-400 text-[#2a1a0c] hover:bg-brand-300 disabled:bg-brand-400/40",
    cyan: "bg-cyan-400 text-slate-950 hover:bg-cyan-300 disabled:bg-cyan-400/40",
    secondary:
      "bg-white/[0.07] text-zinc-200 ring-1 ring-inset ring-white/[0.08] hover:bg-white/[0.11]",
    ghost: "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-200",
    danger:
      "bg-rose-500/15 text-rose-200 ring-1 ring-inset ring-rose-400/20 hover:bg-rose-500/25",
  } as const;
  return (
    <button
      type="button"
      className={cn(
        "inline-flex h-[26px] items-center justify-center gap-1 rounded-lg px-2.5 text-[10.5px] font-medium transition-colors",
        "focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-emerald-400/60",
        "disabled:pointer-events-none disabled:opacity-40",
        variants[variant],
        className,
      )}
      {...props}
    >
      {children}
    </button>
  );
}
