"use client";

import { ArrowUpRight, Bot, ShieldX, Wallet } from "lucide-react";
import type { ReactNode } from "react";
import { type CordonState, euros, flatten } from "@/lib/cordon";
import { plural } from "@/lib/format";
import { cx } from "./ui";

function Stat({
  icon,
  label,
  value,
  note,
  tone = "plain",
  children,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  value: ReactNode;
  note: ReactNode;
  tone?: "plain" | "wait" | "stopped";
  children?: ReactNode;
  onClick?: () => void;
}) {
  const body = (
    <>
      <span className="flex items-center gap-1.5 font-semibold text-[11px] text-ink-400 uppercase tracking-[0.14em] [&_svg]:size-3.5 [&_svg]:text-red-400">
        {icon}
        {label}
      </span>
      <span className="mt-2 block font-semibold text-[28px] text-ink-50 tabular-nums leading-none tracking-[-0.02em] sm:text-[32px]">
        {value}
      </span>
      {children}
      <span
        className={cx(
          "mt-2 block text-xs",
          tone === "wait" ? "text-amber-300" : tone === "stopped" ? "text-red-300" : "text-ink-400",
        )}
      >
        {note}
      </span>
    </>
  );
  const frame = "flex h-full w-full flex-col bg-ink-900 p-5 text-left sm:p-6";
  return onClick === undefined ? (
    <div className={frame}>{body}</div>
  ) : (
    <button
      type="button"
      onClick={onClick}
      className={cx(
        frame,
        "transition hover:bg-ink-850 focus-visible:outline-2 focus-visible:outline-red-400 focus-visible:-outline-offset-2",
      )}
    >
      {body}
    </button>
  );
}

/** The allowance at a glance: what is in the account, what went out, what was stopped. */
export function Overview({
  cordon,
  open,
}: {
  cordon: CordonState;
  open: (tab: "agents" | "audit") => void;
}) {
  const root = cordon.roots.at(-1);
  if (root === undefined) {
    return null;
  }
  const all = flatten(root);
  const ids = new Set(all.map((mandate) => mandate.id));
  const spent = all.reduce((sum, mandate) => sum + BigInt(mandate.spent), 0n);
  const cap = BigInt(root.totalCap);
  const share = cap === 0n ? 0 : Math.min(100, Number((spent * 1000n) / cap) / 10);
  const decisions = cordon.entries.filter((entry) => ids.has(entry.mandateId));
  const refused = decisions.filter((entry) => entry.decision === "DENY").length;
  const active = all.filter((mandate) => !mandate.effectiveRevoked).length;
  const waiting = all
    .flatMap((mandate) => cordon.details.get(mandate.id)?.pendingConsents ?? [])
    .filter((consent) => !consent.approved).length;

  return (
    <section
      aria-label="This allowance at a glance"
      className="lit mb-6 grid animate-rise grid-cols-2 gap-px overflow-hidden rounded-3xl border border-white/[0.07] bg-white/[0.06] lg:grid-cols-4"
    >
      <Stat
        icon={<Wallet aria-hidden="true" />}
        label="In the account"
        value={euros(root.pltBalance)}
        note={
          root.ccdBalance === "0"
            ? "0 CCD held: fees are paid for it"
            : `and ${root.ccdBalance} microCCD`
        }
      />
      <Stat
        icon={<ArrowUpRight aria-hidden="true" />}
        label="Spent"
        value={euros(String(spent))}
        note={`of ${euros(root.totalCap)} allowed`}
      >
        <span className="mt-3 block h-1.5 overflow-hidden rounded-full bg-white/[0.07]">
          <span
            className="block h-full rounded-full bg-linear-to-r from-red-600 to-red-400 transition-[width] duration-700"
            style={{ width: `${share}%` }}
          />
        </span>
      </Stat>
      <Stat
        icon={<ShieldX aria-hidden="true" />}
        label="Refused"
        value={refused}
        note={`of ${plural(decisions.length, "decision")}, all logged`}
        onClick={() => open("audit")}
      />
      <Stat
        icon={<Bot aria-hidden="true" />}
        label="Agents"
        value={
          <>
            {active}
            <span className="font-medium text-ink-500 text-lg"> / {all.length}</span>
          </>
        }
        note={
          active === 0
            ? "stopped"
            : waiting === 0
              ? "spending, none waiting for you"
              : `${waiting} waiting for your approval`
        }
        tone={active === 0 ? "stopped" : waiting === 0 ? "plain" : "wait"}
        onClick={() => open("agents")}
      />
    </section>
  );
}
