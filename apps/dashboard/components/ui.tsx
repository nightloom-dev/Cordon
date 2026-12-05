import type { ButtonHTMLAttributes, ReactNode } from "react";

export function Card({
  title,
  children,
  tone,
}: {
  title?: string;
  children: ReactNode;
  tone?: "danger";
}) {
  return (
    <section
      className={`rounded-2xl border bg-white p-6 shadow-sm ${tone === "danger" ? "border-red-200" : "border-stone-200"}`}
    >
      {title === undefined ? null : <h2 className="mb-4 text-lg font-semibold">{title}</h2>}
      {children}
    </section>
  );
}

const TONES = {
  primary: "bg-stone-900 text-white hover:bg-stone-700",
  quiet: "border border-stone-300 bg-white hover:bg-stone-100",
  danger: "bg-red-600 text-white hover:bg-red-500",
};

export function Button({
  tone = "primary",
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: keyof typeof TONES }) {
  return (
    <button
      type="button"
      {...props}
      className={`rounded-lg px-4 py-2 text-sm font-medium transition disabled:opacity-40 ${TONES[tone]} ${className}`}
    />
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
    <label className="block text-sm">
      <span className="font-medium text-stone-700">{label}</span>
      {children}
      {hint === undefined ? null : (
        <span className="mt-1 block text-xs text-stone-500">{hint}</span>
      )}
    </label>
  );
}

export const inputClass =
  "mt-1 block w-full rounded-lg border border-stone-300 px-3 py-2 text-sm focus:border-stone-900 focus:outline-none";

export function Pill({
  tone,
  children,
}: {
  tone: "good" | "bad" | "wait" | "plain";
  children: ReactNode;
}) {
  const tones = {
    good: "bg-emerald-100 text-emerald-800",
    bad: "bg-red-100 text-red-800",
    wait: "bg-amber-100 text-amber-800",
    plain: "bg-stone-100 text-stone-700",
  };
  return (
    <span className={`inline-block rounded-full px-2.5 py-0.5 text-xs font-medium ${tones[tone]}`}>
      {children}
    </span>
  );
}

/** A hash, shortened for people; the whole of it is in the title. */
export function Hash({ value, href }: { value: string; href?: string | undefined }) {
  const short = value.length > 16 ? `${value.slice(0, 8)}…${value.slice(-6)}` : value;
  return href === undefined ? (
    <span title={value} className="font-mono text-xs text-stone-500">
      {short}
    </span>
  ) : (
    <a
      title={value}
      href={href}
      target="_blank"
      rel="noreferrer"
      className="font-mono text-xs text-blue-700 underline"
    >
      {short}
    </a>
  );
}
