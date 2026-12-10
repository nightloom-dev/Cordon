"use client";

import {
  type AuditEntry,
  CordonApiError,
  type LockConfigV0,
  verifyAuditProof,
} from "@cordon/sdk/browser";
import { useEffect, useState } from "react";
import { type CordonState, explorerTx, flatten, guardian } from "@/lib/cordon";
import { isPending, type Reading, read } from "@/lib/decisions";
import { plural } from "@/lib/format";
import { reasonFor } from "@/lib/reasons";
import { Record } from "./Record";
import { Button, CopyButton, cx, Hash, Problem } from "./ui";

/** What checking an entry's proof came to. */
interface Verdict {
  /** It holds, it fails, or there is none to check yet. */
  readonly state: "holds" | "fails" | "none";
  readonly label: string;
  readonly text: string;
  /** When it was checked: each check shows anew, even when it comes to the same. */
  readonly at: number;
}

/** What was said after anchoring, and whether it is a fault. */
interface Note {
  readonly fault: boolean;
  readonly text: string;
}

/** The log sorted by who decided: the four ways a request ends, and all of them. */
type Kind = "paid" | "cosigner" | "network" | "asked";
type Filter = "all" | Kind;

const KINDS: readonly { readonly value: Filter; readonly label: string; readonly note: string }[] =
  [
    { value: "all", label: "All", note: "requests on the record" },
    { value: "paid", label: "Paid", note: "the co-signer turned too" },
    {
      value: "cosigner",
      label: "Co-signer refused",
      note: "outside the allowance or the registry",
    },
    { value: "network", label: "Network refused", note: "one signature of two" },
    { value: "asked", label: "Waited for you", note: "above your threshold" },
  ];

function kindOf(reading: Reading): Kind {
  if (reading.outcome === "paid") {
    return "paid";
  }
  if (reading.outcome === "asked") {
    return "asked";
  }
  return reading.by === "the network" ? "network" : "cosigner";
}

/** The log in figures, one for each way a request ends; each is also the filter for it. */
function Tally({
  value,
  onChange,
  counts,
}: {
  value: Filter;
  onChange: (value: Filter) => void;
  counts: ReadonlyMap<Filter, number>;
}) {
  return (
    <fieldset>
      <legend className="caps text-[12px] text-steel tracking-[0.12em]">
        Who decided, and how often
      </legend>
      <div className="mt-2.5 grid grid-cols-2 gap-px overflow-hidden rounded-xs border border-rule bg-rule md:grid-cols-5">
        {KINDS.map((kind) => {
          const on = kind.value === value;
          return (
            <button
              key={kind.value}
              type="button"
              aria-pressed={on}
              onClick={() => onChange(kind.value)}
              className={cx(
                "flex min-w-0 flex-col items-start px-4 py-3 text-left transition-colors first:max-md:col-span-2",
                "focus-visible:outline-2 focus-visible:outline-brass focus-visible:-outline-offset-2",
                on ? "bg-ivory text-ground" : "bg-ground text-ivory hover:bg-panel",
              )}
            >
              <span className="font-cond font-semibold text-[34px] tabular-nums leading-none">
                {counts.get(kind.value) ?? 0}
              </span>
              <span className="caps mt-1.5 text-[14px] tracking-[0.07em]">{kind.label}</span>
              <span className={cx("text-[12px] leading-snug", on ? "text-ground" : "text-steel")}>
                {kind.note}
              </span>
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}

/** Before the first request: where requests come from. */
function Unlogged({ openAgents }: { openAgents: () => void }) {
  const step = "flex gap-3.5 text-[15px] text-steel leading-relaxed";
  const number =
    "w-3.5 shrink-0 font-cond font-semibold text-[24px] text-ivory tabular-nums leading-[1.1]";
  return (
    <div className="rounded-[3px] border border-line px-[clamp(16px,3vw,32px)] pt-8 pb-9">
      <h3 className="caps text-[28px] text-ivory leading-none tracking-[0.02em]">
        No decisions yet
      </h3>
      <p className="mt-3 max-w-[560px] text-[15px] text-steel leading-relaxed">
        Each request an agent makes under your allowance is written here, paid or refused. Three
        ways to make the first ones:
      </p>
      <ol className="mt-6 max-w-[620px] space-y-4">
        <li className={step}>
          <span aria-hidden="true" className={number}>
            1
          </span>
          <span>
            Open the Agents tab and try the agent's published key. Both attempts are refused, and
            both are logged.
            <span className="mt-2 block">
              <Button tone="line" size="sm" onClick={openAgents}>
                Open agents
              </Button>
            </span>
          </span>
        </li>
        <li className={step}>
          <span aria-hidden="true" className={number}>
            2
          </span>
          <span>
            Run <code className="font-mono text-[13px] text-ivory">pnpm e2e</code> with this page
            open. Its 21 checks pay two merchants, try every attack in the demo and stop an agent,
            and each request appears here as it happens.
          </span>
        </li>
        <li className={step}>
          <span aria-hidden="true" className={number}>
            3
          </span>
          <span>
            Connect an agent through the{" "}
            <code className="font-mono text-[13px] text-ivory">cordon-mcp</code> server and let it
            shop. The configuration is in the repository's README.
          </span>
        </li>
      </ol>
    </div>
  );
}

const STEPS = [
  "The entry's hash is taken from the log.",
  "It is hashed, pair by pair, with the hashes the proof supplies.",
  "What comes out has to be the root the batch was anchored under.",
];

const VERDICTS = {
  holds: "border-ivory text-ivory",
  // The one alarm of this screen: an entry that does not lead to its root.
  fails: "border-ivory bg-ivory text-ground",
  none: "border-steel border-dashed text-steel",
};

/** An answer that says "not yet" rather than "something broke". */
const notYet = (error: unknown) => error instanceof CordonApiError && error.status === 409;

const said = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** JSON with its keys picked out, line by line: enough for a config a person reads. */
function Json({ value }: { value: unknown }) {
  const lines = JSON.stringify(value, null, 2).split("\n");
  let offset = 0;
  return (
    <pre className="max-h-80 overflow-auto rounded-xs border border-line bg-panel p-4 font-mono text-[11.5px] text-dim leading-relaxed">
      {lines.map((line) => {
        const key = /^(\s*)("[^"]+")(: ?)(.*)$/.exec(line);
        // A line's place in the text is its key: lines repeat, places do not.
        const at = offset;
        offset += line.length + 1;
        return (
          <span key={at} className="block">
            {key === null ? (
              line
            ) : (
              <>
                {key[1]}
                <span className="text-steel">{key[2]}</span>
                {key[3]}
                <span className="text-ivory">{key[4]}</span>
              </>
            )}
          </span>
        );
      })}
    </pre>
  );
}

const ASIDE = "caps text-[24px] text-ivory leading-[1.05] tracking-[0.02em]";

export function Audit({ cordon, openAgents }: { cordon: CordonState; openAgents: () => void }) {
  const live = cordon.health?.mock !== true;
  const [verdicts, setVerdicts] = useState<ReadonlyMap<number, Verdict>>(new Map());
  const [checking, setChecking] = useState<number | null>(null);
  const [anchoring, setAnchoring] = useState(false);
  const [note, setNote] = useState<Note | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const [lock, setLock] = useState<{ config: LockConfigV0; cborHex: string } | null>(null);
  const root = cordon.roots.at(-1);

  useEffect(() => {
    if (root === undefined) {
      return;
    }
    guardian
      .pllExport(root.id)
      .then((exported) => setLock({ config: exported.lockConfigV0, cborHex: exported.cborHex }))
      .catch(() => setLock(null));
  }, [root]);

  const verify = async (entry: AuditEntry) => {
    setChecking(entry.seq);
    let verdict: Omit<Verdict, "at">;
    try {
      const proof = await guardian.auditProof(entry.seq);
      // Checked in this browser, from the entry and the proof alone.
      const included = (await verifyAuditProof(proof)) && proof.entry.entryHash === entry.entryHash;
      verdict = included
        ? {
            state: "holds",
            label: "Proof holds",
            text: `In the batch under root ${proof.merkleRoot.slice(0, 12)}…${proof.verifiedOnChain ? ", found on chain" : ""}`,
          }
        : { state: "fails", label: "Proof fails", text: "The proof does not lead to the root" };
    } catch (e) {
      verdict = notYet(e)
        ? {
            state: "none",
            label: "Not anchored yet",
            text: "This entry is in no batch yet. Anchor the batch, then check again.",
          }
        : { state: "none", label: "Not checked", text: said(e) };
    }
    setVerdicts((current) => new Map(current).set(entry.seq, { ...verdict, at: Date.now() }));
    setChecking(null);
  };

  const anchor = async () => {
    setAnchoring(true);
    try {
      const anchored = await guardian.anchorAudit();
      setNote({
        fault: false,
        text: `Anchored ${plural(anchored.entryCount, "entry", "entries")} under root ${anchored.merkleRoot.slice(0, 12)}…`,
      });
      // What was said of an entry while it was in no batch is no longer so.
      setVerdicts(
        (current) => new Map([...current].filter(([, verdict]) => verdict.state !== "none")),
      );
      await cordon.refresh();
    } catch (e) {
      setNote(
        notYet(e)
          ? { fault: false, text: "Nothing new to anchor: every entry is under a root already." }
          : { fault: true, text: said(e) },
      );
    }
    setAnchoring(false);
  };

  const agents = cordon.roots.flatMap(flatten);
  const names = new Map(agents.map((agent) => [agent.id, agent.label ?? `Agent ${agent.id}`]));
  const pending = agents
    .flatMap((agent) => cordon.details.get(agent.id)?.pendingConsents ?? [])
    .filter((consent) => !consent.approved);
  const readings = new Map(
    cordon.entries.map((entry) => [entry.seq, read(entry, isPending(entry, pending))]),
  );
  const kinds = new Map([...readings].map(([seq, reading]) => [seq, kindOf(reading)] as const));
  const counts = new Map<Filter, number>([["all", cordon.entries.length]]);
  for (const kind of kinds.values()) {
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  // What was refused, by its reason, the most frequent first.
  const reasons = new Map<string, number>();
  for (const entry of cordon.entries) {
    if (entry.decision === "DENY") {
      reasons.set(entry.reason, (reasons.get(entry.reason) ?? 0) + 1);
    }
  }
  const byReason = [...reasons].sort((a, z) => z[1] - a[1]);
  const shown = cordon.entries
    .filter((entry) => filter === "all" || kinds.get(entry.seq) === filter)
    .sort((a, z) => z.seq - a.seq);
  const anchored = cordon.latestAnchor;

  return (
    <section aria-label="Every decision, allowed or refused" className="mt-10">
      {cordon.entries.length === 0 ? null : (
        <>
          <Tally value={filter} onChange={setFilter} counts={counts} />
          {byReason.length === 0 ? null : (
            <div className="mt-4 flex flex-wrap items-baseline gap-x-5 gap-y-1.5 text-[13px] text-steel">
              <span className="caps text-[12px] tracking-[0.12em]">Refused because</span>
              <ul className="contents">
                {byReason.map(([code, times]) => (
                  <li key={code} title={code}>
                    <span className="font-semibold text-ivory tabular-nums">{times}</span>{" "}
                    {reasonFor(code).toLowerCase()}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}

      <div className="mt-7 grid gap-x-14 gap-y-14 lg:grid-cols-[minmax(0,1fr)_340px]">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-x-8 gap-y-3 border-rule border-t py-4">
            <div className="min-w-48 flex-1">
              <div className="caps text-[12px] text-steel tracking-[0.12em]">Last anchor</div>
              {anchored === null ? (
                <p className="mt-0.5 text-[15px] text-steel">Nothing anchored yet.</p>
              ) : (
                <p className="mt-0.5 text-[15px] text-ivory">
                  {plural(anchored.entryCount, "entry", "entries")}, in transaction{" "}
                  <Hash
                    value={anchored.registerDataTxHash}
                    href={live ? explorerTx(anchored.registerDataTxHash) : undefined}
                  />
                </p>
              )}
              {note === null ? null : note.fault ? (
                <div className="mt-1.5">
                  <Problem>{note.text}</Problem>
                </div>
              ) : (
                <p role="status" className="mt-0.5 text-[13px] text-steel">
                  {note.text}
                </p>
              )}
            </div>
            <Button tone="line" busy={anchoring} onClick={anchor}>
              Anchor batch now
            </Button>
          </div>

          {cordon.entries.length === 0 ? (
            <Unlogged openAgents={openAgents} />
          ) : shown.length === 0 ? (
            <p className="border-line border-y py-10 text-center text-[15px] text-steel">
              None of this kind.
            </p>
          ) : (
            <ul className="@container border-line border-b">
              {shown.map((entry) => {
                const verdict = verdicts.get(entry.seq);
                return (
                  <Record
                    key={entry.seq}
                    entry={entry}
                    reading={readings.get(entry.seq) ?? read(entry, isPending(entry, pending))}
                    agent={names.get(entry.mandateId)}
                    // A proof that holds stays holding: nothing more to check.
                    action={
                      verdict?.state === "holds" ? undefined : (
                        <Button
                          tone="line"
                          size="sm"
                          busy={checking === entry.seq}
                          onClick={() => verify(entry)}
                        >
                          {verdict === undefined ? "Verify proof" : "Check again"}
                        </Button>
                      )
                    }
                  >
                    {verdict === undefined ? null : (
                      <p
                        key={verdict.at}
                        role="status"
                        className="flex animate-rise flex-wrap items-center gap-x-3 gap-y-1.5 text-[13px]"
                      >
                        <span
                          className={cx(
                            "caps rounded-xs border px-2 py-0.5 text-[12px] tracking-[0.1em]",
                            VERDICTS[verdict.state],
                          )}
                        >
                          {verdict.label}
                        </span>
                        <span
                          className={cx(
                            "min-w-0 break-words",
                            verdict.state === "fails" ? "text-ivory" : "text-steel",
                          )}
                        >
                          {verdict.text}
                        </span>
                      </p>
                    )}
                  </Record>
                );
              })}
            </ul>
          )}
        </div>

        {/* The column is as tall as the log, so what explains a proof can follow the reader down. */}
        <aside className="flex min-w-0 flex-col gap-y-11">
          <section className="border-rule border-t pt-4">
            <div className="caps text-[12px] text-steel tracking-[0.12em]">Protocol 11</div>
            <h2 className={cx(ASIDE, "mt-1.5")}>Ready for protocol-level locks</h2>
            <p className="mt-3 mb-4 text-[14px] text-steel leading-relaxed">
              The same allowance, as the lock Concordium's Protocol 11 will hold natively. The
              account keys that guard it today are replaced by the protocol itself.
            </p>
            {lock === null ? (
              <p className="rounded-xs border border-rule border-dashed p-5 text-center text-[14px] text-steel">
                Issue an allowance to see its lock.
              </p>
            ) : (
              <>
                <Json value={lock.config} />
                <div className="flex flex-wrap items-center justify-between gap-x-4 text-[13px] text-steel">
                  <span className="tabular-nums">{lock.cborHex.length / 2} bytes encoded</span>
                  <CopyButton value={lock.cborHex} label="Copy the encoded lock" />
                </div>
              </>
            )}
          </section>

          <section className="border-rule border-t pt-4 lg:sticky lg:top-24">
            <h2 className={ASIDE}>How a proof is checked</h2>
            <ol className="mt-4 space-y-3.5">
              {STEPS.map((step, at) => (
                <li key={step} className="flex gap-3.5 text-[14px] text-steel leading-snug">
                  <span
                    aria-hidden="true"
                    className="w-3.5 shrink-0 font-cond font-semibold text-[24px] text-ivory tabular-nums leading-[0.85]"
                  >
                    {at + 1}
                  </span>
                  {step}
                </li>
              ))}
            </ol>
            <p className="mt-4 border-line border-t pt-3 text-[13px] text-dim leading-relaxed">
              The arithmetic runs in this browser, from the entry and the proof alone.
            </p>
          </section>
        </aside>
      </div>
    </section>
  );
}
