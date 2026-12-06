"use client";

import { Check, Copy, LoaderCircle } from "lucide-react";
import {
  type ButtonHTMLAttributes,
  type ChangeEventHandler,
  type InputHTMLAttributes,
  type ReactNode,
  useState,
} from "react";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

/*
 * The mark: a ring cut in two on the diagonal. Neither half closes it alone, as neither the
 * agent's key nor the Guardian's moves the money alone. The same paths are in docs/brand and
 * app/icon.svg.
 */
const MARK_FIRST = "M49.17 9.88A28 28 0 0 0 9.88 49.17L18.49 40.56A16 16 0 0 1 40.56 18.49Z";
const MARK_SECOND = "M14.83 54.12A28 28 0 0 0 54.12 14.83L45.51 23.44A16 16 0 0 1 23.44 45.51Z";

/** `red` is for the dark page: a red half and a light one. `white` is for red surfaces. */
export function Logo({ size = 28, tone = "red" }: { size?: number; tone?: "red" | "white" }) {
  return (
    <svg width={size} height={size} viewBox="2 2 60 60" role="img" aria-label="Cordon">
      <title>Cordon</title>
      <path d={MARK_FIRST} className={tone === "red" ? "fill-red-600" : "fill-white"} />
      <path d={MARK_SECOND} className={tone === "red" ? "fill-ink-50" : "fill-white"} />
    </svg>
  );
}

const CARD_TONES = {
  plain: "border-white/[0.07]",
  signal: "border-red-500/30",
  wait: "border-amber-400/35",
};

export function Card({
  eyebrow,
  title,
  action,
  tone = "plain",
  className,
  children,
}: {
  eyebrow?: string;
  title?: string;
  action?: ReactNode;
  tone?: keyof typeof CARD_TONES;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section
      className={cx(
        "lit relative overflow-hidden rounded-3xl border bg-ink-900/75 backdrop-blur-md",
        CARD_TONES[tone],
        className,
      )}
    >
      {tone === "signal" ? <div aria-hidden="true" className="tape h-1.5 w-full" /> : null}
      <div className="p-5 sm:p-7">
        {title === undefined ? null : (
          <header className="mb-5 flex flex-wrap items-start justify-between gap-x-4 gap-y-3">
            <div>
              {eyebrow === undefined ? null : (
                <p className="mb-1.5 font-semibold text-[11px] text-red-400 uppercase tracking-[0.14em]">
                  {eyebrow}
                </p>
              )}
              <h2 className="font-semibold text-ink-50 text-lg tracking-tight">{title}</h2>
            </div>
            {action}
          </header>
        )}
        {children}
      </div>
    </section>
  );
}

const TONES = {
  primary:
    "bg-red-600 text-white shadow-[inset_0_1px_0_rgb(255_255_255/0.22),0_10px_30px_-10px_rgb(231_0_11/0.85)] hover:-translate-y-px hover:shadow-[inset_0_1px_0_rgb(255_255_255/0.32),0_16px_38px_-8px_rgb(231_0_11/0.95)] active:translate-y-0 active:bg-red-700",
  quiet:
    "border border-white/10 bg-white/[0.04] text-ink-100 hover:border-white/25 hover:bg-white/[0.09]",
  ghost: "text-ink-300 hover:bg-white/[0.07] hover:text-ink-50",
  danger:
    "border border-red-500/45 bg-red-500/10 text-red-300 hover:border-red-400 hover:bg-red-500/20 hover:text-red-100",
  // What a thief would press: dashed until it is tried.
  attack:
    "border border-dashed border-red-400/60 bg-red-950/40 text-red-200 hover:border-solid hover:border-red-500 hover:bg-red-600 hover:text-white",
};

const SIZES = {
  sm: "h-8 gap-1.5 rounded-lg px-3 text-xs [&_svg]:size-3.5",
  md: "h-10 gap-2 rounded-xl px-4 text-sm [&_svg]:size-4",
  lg: "h-12 gap-2.5 rounded-2xl px-6 text-[15px] [&_svg]:size-[18px]",
};

export function Button({
  tone = "primary",
  size = "md",
  busy = false,
  icon,
  className,
  children,
  disabled,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  tone?: keyof typeof TONES;
  size?: keyof typeof SIZES;
  busy?: boolean;
  icon?: ReactNode;
}) {
  return (
    <button
      type="button"
      {...props}
      disabled={disabled === true || busy}
      className={cx(
        "inline-flex shrink-0 select-none items-center justify-center whitespace-nowrap font-medium transition duration-150",
        "focus-visible:outline-2 focus-visible:outline-red-400 focus-visible:outline-offset-2",
        "disabled:pointer-events-none disabled:opacity-40",
        SIZES[size],
        TONES[tone],
        className,
      )}
    >
      {busy ? <LoaderCircle aria-hidden="true" className="animate-spin" /> : icon}
      {children}
    </button>
  );
}

export function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is the child the caller passes.
    <label className="block">
      <span className="font-medium text-[13px] text-ink-300">{label}</span>
      {children}
      {hint === undefined ? null : (
        <span className="mt-1.5 block text-ink-400 text-xs">{hint}</span>
      )}
    </label>
  );
}

/** An input in its frame, with what stands before the value and after it. */
export function Input({
  lead,
  trail,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & { lead?: ReactNode; trail?: ReactNode }) {
  return (
    <span className="mt-1.5 flex h-11 items-center gap-2 rounded-xl border border-white/10 bg-ink-950/70 px-3.5 transition focus-within:border-red-500/70 focus-within:ring-4 focus-within:ring-red-500/15">
      {lead === undefined ? null : <span className="text-ink-400 text-sm">{lead}</span>}
      <input
        {...props}
        className="w-full min-w-0 bg-transparent text-[15px] text-ink-50 tabular-nums outline-none placeholder:text-ink-500"
      />
      {trail === undefined ? null : <span className="shrink-0 text-ink-400 text-xs">{trail}</span>}
    </span>
  );
}

const PILLS = {
  good: "border-emerald-400/25 bg-emerald-400/10 text-emerald-300",
  bad: "border-red-400/30 bg-red-500/15 text-red-300",
  wait: "border-amber-400/30 bg-amber-400/10 text-amber-300",
  plain: "border-white/10 bg-white/[0.05] text-ink-300",
};

export function Pill({
  tone,
  dot = false,
  children,
}: {
  tone: keyof typeof PILLS;
  dot?: boolean;
  children: ReactNode;
}) {
  return (
    <span
      className={cx(
        "inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border px-2.5 py-0.5 font-medium text-xs",
        PILLS[tone],
      )}
    >
      {dot ? <span aria-hidden="true" className="size-1.5 rounded-full bg-current" /> : null}
      {children}
    </span>
  );
}

/** A hash, shortened for people; the whole of it is in the title. */
export function Hash({ value, href }: { value: string; href?: string | undefined }) {
  const short = value.length > 16 ? `${value.slice(0, 8)}…${value.slice(-6)}` : value;
  return href === undefined ? (
    <span title={value} className="font-mono text-[0.92em] text-ink-300">
      {short}
    </span>
  ) : (
    <a
      title={value}
      href={href}
      target="_blank"
      rel="noreferrer"
      className="font-mono text-[0.92em] text-red-300 underline decoration-red-400/40 underline-offset-2 hover:decoration-red-300"
    >
      {short}
    </a>
  );
}

export function CopyButton({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(value).catch(() => undefined);
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };
  return (
    <button
      type="button"
      onClick={copy}
      aria-label={label}
      title={label}
      className="grid size-7 shrink-0 place-items-center rounded-lg text-ink-400 transition hover:bg-white/[0.08] hover:text-ink-50 focus-visible:outline-2 focus-visible:outline-red-400"
    >
      {copied ? (
        <Check aria-hidden="true" className="size-3.5 text-emerald-300" />
      ) : (
        <Copy aria-hidden="true" className="size-3.5" />
      )}
    </button>
  );
}

/** A choice of one among a few, shown side by side. */
export function Segmented<T extends string>({
  label,
  value,
  onChange,
  options,
}: {
  label: string;
  value: T;
  onChange: (value: T) => void;
  options: readonly { readonly value: T; readonly label: string; readonly count?: number }[];
}) {
  return (
    <fieldset className="inline-flex rounded-xl border border-white/[0.08] bg-ink-950/60 p-1">
      <legend className="sr-only">{label}</legend>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={option.value === value}
          onClick={() => onChange(option.value)}
          className={cx(
            "flex h-8 items-center gap-1.5 rounded-lg px-3 font-medium text-xs transition focus-visible:outline-2 focus-visible:outline-red-400",
            option.value === value
              ? "bg-white/[0.1] text-ink-50 shadow-[inset_0_1px_0_rgb(255_255_255/0.08)]"
              : "text-ink-400 hover:text-ink-100",
          )}
        >
          {option.label}
          {option.count === undefined ? null : (
            <span className="text-ink-400 tabular-nums">{option.count}</span>
          )}
        </button>
      ))}
    </fieldset>
  );
}

export function Switch({
  checked,
  onChange,
  label,
  note,
  icon,
}: {
  checked: boolean;
  onChange: ChangeEventHandler<HTMLInputElement>;
  label: string;
  note?: string;
  icon?: ReactNode;
}) {
  return (
    <label className="flex cursor-pointer items-center gap-3.5 rounded-2xl border border-white/[0.08] bg-ink-950/50 p-4 transition hover:border-white/20">
      {icon}
      <span className="min-w-0 flex-1">
        <span className="block font-medium text-ink-100 text-sm">{label}</span>
        {note === undefined ? null : <span className="block text-ink-400 text-xs">{note}</span>}
      </span>
      <input
        type="checkbox"
        role="switch"
        aria-checked={checked}
        checked={checked}
        onChange={onChange}
        className="peer sr-only"
      />
      <span
        aria-hidden="true"
        className="relative h-6 w-11 shrink-0 rounded-full bg-ink-700 transition after:absolute after:top-0.5 after:left-0.5 after:size-5 after:rounded-full after:bg-white after:shadow-md after:transition peer-checked:bg-red-600 peer-checked:after:translate-x-5 peer-focus-visible:outline-2 peer-focus-visible:outline-red-400 peer-focus-visible:outline-offset-2"
      />
    </label>
  );
}

/** What a screen says when it has nothing to show yet. */
export function Empty({
  icon,
  title,
  children,
  action,
}: {
  icon: ReactNode;
  title: string;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center px-6 py-14 text-center">
      <span className="grid size-14 place-items-center rounded-2xl border border-white/[0.08] bg-white/[0.04] text-ink-400 [&_svg]:size-6">
        {icon}
      </span>
      <h3 className="mt-5 font-semibold text-ink-50 text-lg tracking-tight">{title}</h3>
      {children === undefined ? null : (
        <p className="mt-1.5 max-w-sm text-ink-400 text-sm leading-relaxed">{children}</p>
      )}
      {action === undefined ? null : <div className="mt-6">{action}</div>}
    </div>
  );
}

/** A line saying why something did not go through. */
export function Problem({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="text-red-300 text-sm">
      {children}
    </p>
  );
}
