"use client";

import { type CordonState, euros, flatten } from "@/lib/cordon";
import { day, plural } from "@/lib/format";
import { KEYS, Lesser, Odometer, Plate, PlateField, THRESHOLD } from "./lock";

/** The newest allowance in figures: what went out, what was stopped, who spends under it. */
function tally(cordon: CordonState) {
  const root = cordon.roots.at(-1);
  if (root === undefined) {
    return null;
  }
  const all = flatten(root);
  const ids = new Set(all.map((mandate) => mandate.id));
  const decisions = cordon.entries.filter((entry) => ids.has(entry.mandateId));
  return {
    root,
    agents: all.length,
    spent: all.reduce((sum, mandate) => sum + BigInt(mandate.spent), 0n),
    decisions: decisions.length,
    refused: decisions.filter((entry) => entry.decision === "DENY").length,
    active: all.filter((mandate) => !mandate.effectiveRevoked).length,
    waiting: all
      .flatMap((mandate) => cordon.details.get(mandate.id)?.pendingConsents ?? [])
      .filter((consent) => !consent.approved).length,
  };
}

/** What the lock has stopped, on a counter beside the page's title. It opens the log. */
export function Counter({ cordon, open }: { cordon: CordonState; open: () => void }) {
  const sum = tally(cordon);
  if (sum === null) {
    return null;
  }
  return (
    <button
      type="button"
      onClick={open}
      className="group shrink-0 animate-rise pb-2 text-left focus-visible:outline-2 focus-visible:outline-brass focus-visible:outline-offset-4"
    >
      <span className="caps mb-2.5 block text-[13px] text-steel tracking-[0.12em]">
        Refused attempts
      </span>
      <Odometer value={sum.refused} />
      <span className="sr-only">{sum.refused}</span>
      <span className="mt-2.5 block text-[13px] text-steel transition-colors group-hover:text-ivory">
        of {plural(sum.decisions, "decision")}, all on the record
      </span>
    </button>
  );
}

/** The allowance at a glance, as the plate on a machine gives its ratings. */
export function Overview({ cordon, open }: { cordon: CordonState; open?: () => void }) {
  const sum = tally(cordon);
  if (sum === null) {
    return null;
  }
  const { root } = sum;
  return (
    <section aria-label="This allowance at a glance" className="mt-10 animate-rise">
      <Plate className="@container px-2 py-3.5 sm:px-[30px]">
        {/*
          Four in a row where the plate is wide enough for each to keep its line, else two by
          two, on a phone as well. The first field of a row has no rule before it: the plate's
          edge is one.
        */}
        <div className="-ml-px grid grid-cols-2 @3xl:grid-cols-4 gap-y-3.5 overflow-hidden">
          <PlateField
            label="In the account"
            value={euros(root.pltBalance)}
            note={
              root.ccdBalance === "0"
                ? "and 0 CCD: fees are paid for it"
                : `and ${root.ccdBalance} microCCD`
            }
          />
          <PlateField
            label="Spent"
            value={
              <>
                {euros(String(sum.spent))}
                <Lesser>of {euros(root.totalCap)}</Lesser>
              </>
            }
            note={root.effectiveRevoked ? "stopped" : `allowed until ${day(root.expiry)}`}
            tone={root.effectiveRevoked ? "strong" : "plain"}
          />
          <PlateField
            label="Agents"
            value={
              <>
                {sum.active}
                <Lesser>of {sum.agents} active</Lesser>
              </>
            }
            note={
              sum.active === 0
                ? "stopped"
                : sum.waiting === 0
                  ? "spending, none waiting for you"
                  : `${sum.waiting} waiting for your approval`
            }
            tone={sum.active === 0 ? "strong" : sum.waiting === 0 ? "plain" : "yours"}
            {...(open === undefined ? {} : { onClick: open })}
          />
          <PlateField
            label="To move money"
            value={
              <>
                {THRESHOLD}
                <Lesser>of {KEYS.length} keys</Lesser>
              </>
            }
            note="two of the four are yours"
          />
        </div>
      </Plate>
    </section>
  );
}
