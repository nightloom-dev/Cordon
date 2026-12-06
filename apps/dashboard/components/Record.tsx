"use client";

import type { ReactNode } from "react";
import { euros } from "@/lib/cordon";
import { type Decision, type Reading, requestOf } from "@/lib/decisions";
import { clock } from "@/lib/format";
import { Dots } from "./lock";
import { cx, Hash, Seq } from "./ui";

/** What was asked for, and by whom, in a line each. */
export function Request({ entry, agent }: { entry: Decision; agent: string | undefined }) {
  const kind = requestOf(entry);
  return (
    <>
      <span className="block font-semibold text-[15px] text-ivory">
        {kind === "update" ? (
          "An account update, not a purchase"
        ) : (
          <>
            {kind === "transfer" ? "Transfer to " : "Payment to "}
            <Hash value={entry.payTo} />
          </>
        )}
      </span>
      <span className="mt-0.5 block text-[13px] text-steel">
        {kind === "payment" ? (agent ?? `Agent ${entry.mandateId}`) : "With the agent's key alone"}
      </span>
    </>
  );
}

/**
 * One request in the record: its number, the keys that turned, what was asked, the sum, and
 * what became of it. It is one line where there is room for one, and folds where there is not:
 * the list it stands in is the container it measures itself against.
 */
export function Record({
  entry,
  reading,
  agent,
  action,
  children,
}: {
  entry: Decision;
  reading: Reading;
  agent: string | undefined;
  /** What can be done with the entry, at the end of its line. */
  action?: ReactNode;
  /** What is said under it. */
  children?: ReactNode;
}) {
  const time = entry.createdAt === null ? "" : clock(entry.createdAt);
  return (
    <li className="grid grid-cols-[auto_auto_minmax(0,1fr)_auto] items-center gap-x-[22px] gap-y-2.5 border-line border-t py-4 @xl:grid-cols-[52px_62px_minmax(0,1fr)_84px_auto] @5xl:grid-cols-[52px_62px_minmax(0,1fr)_84px_minmax(0,1.3fr)_auto]">
      <span className="caps col-start-1 row-start-1 text-[15px] text-steel tracking-[0.06em]">
        <Seq value={entry.seq} />
        {time === "" ? null : (
          <span className="block text-[12px] text-dim tabular-nums tracking-[0.04em]">{time}</span>
        )}
      </span>
      <span className="col-start-2 row-start-1">
        <Dots turned={reading.turned} waiting={reading.waiting} />
      </span>
      <span className="col-start-4 row-start-1 text-right font-cond font-semibold text-[24px] text-ivory tabular-nums">
        {euros(entry.amount)}
      </span>
      <span className="col-span-full row-start-2 min-w-0 @xl:col-span-1 @xl:col-start-3 @xl:row-start-1">
        <Request entry={entry} agent={agent} />
      </span>
      <span className="col-span-full row-start-3 flex min-w-0 flex-wrap items-center gap-x-5 gap-y-1.5 @xl:col-span-2 @xl:col-start-3 @xl:row-start-2 @5xl:col-span-1 @5xl:col-start-5 @5xl:row-start-1">
        <span className="min-w-0 flex-[1_1_220px]">
          <span
            className={cx(
              "caps block text-[15px]",
              reading.pending
                ? "text-brass"
                : reading.outcome === "paid"
                  ? "text-steel"
                  : "text-ivory",
            )}
          >
            {reading.title}
          </span>
          <span className="mt-0.5 block text-[13px] text-steel">{reading.detail}.</span>
        </span>
        {reading.code === null ? null : (
          <code className="font-mono text-[11px] text-dim">{reading.code}</code>
        )}
      </span>
      {action === undefined ? null : (
        <span className="col-span-full row-start-4 @xl:col-span-1 @xl:col-start-5 @xl:row-span-2 @xl:row-start-1 @5xl:col-start-6 @5xl:row-span-1">
          {action}
        </span>
      )}
      {children === undefined || children === null ? null : (
        <div className="col-span-full @xl:col-start-3">{children}</div>
      )}
    </li>
  );
}
