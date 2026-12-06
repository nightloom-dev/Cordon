"use client";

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

/** The mark on the page's gunmetal: one half brass, the other ivory. */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="2 2 60 60"
      role="img"
      aria-label="Cordon"
      className="shrink-0"
    >
      <title>Cordon</title>
      <path d={MARK_FIRST} className="fill-brass" />
      <path d={MARK_SECOND} className="fill-ivory" />
    </svg>
  );
}

const FOCUS = "focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-2";

const TONES = {
  // Yours to press: approve, issue, delegate.
  brass:
    "caps border border-brass bg-brass text-ground tracking-[0.07em] hover:border-ivory hover:bg-ivory",
  line: "caps border border-ivory text-ivory tracking-[0.07em] hover:bg-ivory hover:text-ground",
  // The plainest strong thing on the page: the word that ends a branch.
  solid:
    "caps border border-ivory bg-ivory text-ground tracking-[0.07em] hover:border-steel hover:bg-steel",
  // What a thief would press: dashed until it is tried.
  attack:
    "caps border border-ivory border-dashed text-ivory tracking-[0.07em] hover:border-solid hover:bg-ivory hover:text-ground",
  // Under a hatched guard, as a switch that must not be thrown by accident.
  kill: "caps hatch border border-ivory bg-[length:12px_100%] bg-no-repeat pl-7 text-ivory tracking-[0.07em] hover:bg-ivory hover:text-ground",
  // A word to press, beside the buttons: cancel, copy.
  text: "font-medium text-ivory underline underline-offset-[3px] hover:text-brass",
};

const SIZES = {
  sm: "min-h-11 px-3.5 text-[14px]",
  md: "min-h-11 px-5 text-[15px]",
  lg: "min-h-13 px-7 text-[17px]",
};

export function Button({
  tone = "brass",
  size = "md",
  busy = false,
  className,
  children,
  disabled,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  tone?: keyof typeof TONES;
  size?: keyof typeof SIZES;
  busy?: boolean;
}) {
  return (
    <button
      type="button"
      {...props}
      disabled={disabled === true || busy}
      className={cx(
        "inline-flex shrink-0 select-none items-center justify-center gap-2.5 whitespace-nowrap rounded-xs transition-colors duration-150",
        "disabled:pointer-events-none disabled:opacity-40",
        FOCUS,
        tone === "text" ? "min-h-11 px-1 text-[14px]" : SIZES[size],
        TONES[tone],
        className,
      )}
    >
      {busy ? (
        <span
          aria-hidden="true"
          className="size-3.5 animate-spin rounded-full border-2 border-current border-r-transparent"
        />
      ) : null}
      {children}
    </button>
  );
}

/** A section's heading, and what stands at the other end of its line. */
export function Head({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-x-12 gap-y-4">
      <h2 className="caps text-[clamp(30px,3.4vw,44px)] text-ivory leading-none tracking-[0.01em]">
        {title}
      </h2>
      {children}
    </div>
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
    <label className="block min-w-0">
      <span className="caps mb-1.5 block text-[13px] text-steel tracking-[0.1em]">{label}</span>
      {children}
      {hint === undefined ? null : (
        <span className="mt-1.5 block text-[12px] text-dim">{hint}</span>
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
    <span className="flex min-h-11 items-center gap-2 rounded-xs border border-rule bg-panel px-3 transition-colors focus-within:border-ivory has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-brass has-[:focus-visible]:outline-offset-2">
      {lead === undefined ? null : (
        <span className="font-cond font-semibold text-[22px] text-dim">{lead}</span>
      )}
      <input
        {...props}
        className="w-full min-w-0 bg-transparent font-cond font-semibold text-[26px] text-ivory tabular-nums outline-none placeholder:text-dim"
      />
      {trail === undefined ? null : (
        <span className="caps shrink-0 text-[13px] text-dim tracking-[0.1em]">{trail}</span>
      )}
    </span>
  );
}

const LAMPS = {
  // Lit: the thing is live.
  on: "bg-ivory",
  // A ring: it is at rest, or stopped.
  off: "border border-steel",
  // Brass: it is yours, or it waits on you.
  yours: "bg-brass",
  wait: "animate-wait border border-brass border-dashed",
};

/** A lamp on the panel, before a word that says what state a thing is in. */
export function Lamp({ state = "on" }: { state?: keyof typeof LAMPS }) {
  return <span aria-hidden="true" className={cx("size-2 shrink-0 rounded-full", LAMPS[state])} />;
}

/** A word on a small plate: what an agent may buy, and, in ivory, what was proven. */
export function Tag({ strong = false, children }: { strong?: boolean; children: ReactNode }) {
  return (
    <span
      className={cx(
        "caps inline-flex items-center gap-2 rounded-xs border px-[9px] py-1 text-[12px] tracking-[0.09em]",
        strong ? "border-ivory text-ivory" : "border-rule text-steel",
      )}
    >
      {children}
    </span>
  );
}

/** An entry's number in the log. Barlow has no numero sign: N and the ordinal o make it. */
export function Seq({ value }: { value: number | string }) {
  return (
    <span className="whitespace-nowrap tabular-nums">
      <span aria-hidden="true">Nº</span>
      <span className="sr-only">Number</span> {value}
    </span>
  );
}

/** A hash, shortened for people; the whole of it is in the title. */
export function Hash({ value, href }: { value: string; href?: string | undefined }) {
  const short = value.length > 16 ? `${value.slice(0, 8)}…${value.slice(-6)}` : value;
  return href === undefined ? (
    <span title={value} className="whitespace-nowrap">
      {short}
    </span>
  ) : (
    <a
      title={value}
      href={href}
      target="_blank"
      rel="noreferrer"
      className={cx(
        "whitespace-nowrap text-ivory underline decoration-rule underline-offset-[3px] hover:text-brass hover:decoration-brass",
        FOCUS,
      )}
    >
      {short}
    </a>
  );
}

/** Copies a value, and says so for a moment. */
export function CopyButton({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(value).catch(() => undefined);
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };
  return (
    <Button tone="text" onClick={copy} className="px-0">
      <span aria-live="polite">{copied ? "Copied" : label}</span>
    </Button>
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
    <fieldset className="inline-flex rounded-xs border border-ivory">
      <legend className="sr-only">{label}</legend>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={option.value === value}
          onClick={() => onChange(option.value)}
          className={cx(
            "caps flex min-h-11 items-center gap-2 border-ivory border-l px-3 text-[15px] tracking-[0.07em] transition-colors first-of-type:border-l-0 sm:px-[18px]",
            FOCUS,
            option.value === value ? "bg-ivory text-ground" : "text-ivory hover:bg-panel",
          )}
        >
          {option.label}
          {option.count === undefined ? null : (
            <span className="font-mono font-normal text-[11px] tabular-nums tracking-normal">
              {option.count}
            </span>
          )}
        </button>
      ))}
    </fieldset>
  );
}

/** A lever of two positions: thrown to the right and brass, it is on. */
export function Switch({
  checked,
  onChange,
  label,
  note,
}: {
  checked: boolean;
  onChange: ChangeEventHandler<HTMLInputElement>;
  label: string;
  note?: string;
}) {
  return (
    <label className="flex min-h-11 cursor-pointer items-center gap-4">
      <span className="min-w-0 flex-1">
        <span className="block font-semibold text-[15px] text-ivory">{label}</span>
        {note === undefined ? null : <span className="block text-[13px] text-steel">{note}</span>}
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
        className="relative h-6 w-11 shrink-0 rounded-xs border border-ivory after:absolute after:top-[3px] after:left-[3px] after:size-4 after:rounded-[1px] after:border after:border-ivory after:transition peer-checked:after:translate-x-5 peer-checked:after:border-brass peer-checked:after:bg-brass peer-focus-visible:outline-2 peer-focus-visible:outline-brass peer-focus-visible:outline-offset-2"
      />
    </label>
  );
}

/** What a screen says when it has nothing to show yet. */
export function Empty({
  title,
  children,
  action,
}: {
  title: string;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="rounded-[3px] border border-line px-6 py-14 text-center">
      <h3 className="caps text-[28px] text-ivory leading-none tracking-[0.02em]">{title}</h3>
      {children === undefined ? null : (
        <p className="mx-auto mt-3 max-w-sm text-[15px] text-steel leading-relaxed">{children}</p>
      )}
      {action === undefined ? null : <div className="mt-7">{action}</div>}
    </div>
  );
}

/** A line saying why something did not go through: ivory, with a square before it. */
export function Problem({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="flex gap-2.5 text-[14px] text-ivory leading-snug">
      <span aria-hidden="true" className="mt-[0.4em] size-2 shrink-0 bg-ivory" />
      <span className="min-w-0 break-words">{children}</span>
    </p>
  );
}
