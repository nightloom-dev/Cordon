"use client";

import { type AuditEntry, type LockConfigV0, verifyAuditProof } from "@cordon/sdk/browser";
import { Anchor, Braces, Check, Hand, ScrollText, ShieldCheck, ShieldX } from "lucide-react";
import { useEffect, useState } from "react";
import { type CordonState, euros, explorerTx, guardian } from "@/lib/cordon";
import { clock, plural } from "@/lib/format";
import { reasonFor } from "@/lib/reasons";
import { Button, Card, CopyButton, cx, Empty, Hash, Segmented } from "./ui";

type Verdict = { readonly ok: boolean; readonly text: string };
type Filter = "all" | "ALLOW" | "DENY";

const STEPS = [
  "The entry's hash is taken from the log.",
  "It is hashed, pair by pair, with the hashes the proof supplies.",
  "What comes out has to be the root the batch was anchored under.",
];

/** JSON with its keys picked out, line by line: enough for a config a person reads. */
function Json({ value }: { value: unknown }) {
  const lines = JSON.stringify(value, null, 2).split("\n");
  let offset = 0;
  return (
    <pre className="max-h-96 overflow-auto rounded-2xl border border-white/[0.07] bg-ink-950/80 p-4 font-mono text-[11.5px] text-ink-300 leading-relaxed">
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
                <span className="text-red-300">{key[2]}</span>
                {key[3]}
                <span className="text-ink-100">{key[4]}</span>
              </>
            )}
          </span>
        );
      })}
    </pre>
  );
}

function Row({
  entry,
  verdict,
  checking,
  verify,
}: {
  entry: AuditEntry;
  verdict: Verdict | undefined;
  checking: boolean;
  verify: () => void;
}) {
  const allowed = entry.decision === "ALLOW";
  // Held for the principal's word: refused for now, and not an attack.
  const held = entry.reason === "HumanConsentRequired";
  return (
    <li className="grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-3.5 gap-y-2 py-3.5 sm:gap-x-4">
      <span
        className={cx(
          "grid size-10 place-items-center rounded-xl",
          allowed
            ? "bg-emerald-400/10 text-emerald-300"
            : held
              ? "bg-amber-400/10 text-amber-300"
              : "bg-red-500/15 text-red-400",
        )}
      >
        {allowed ? (
          <Check aria-hidden="true" className="size-[18px]" />
        ) : held ? (
          <Hand aria-hidden="true" className="size-[18px]" />
        ) : (
          <ShieldX aria-hidden="true" className="size-[18px]" />
        )}
      </span>
      <div className="min-w-0">
        <div className="flex flex-wrap items-baseline gap-x-2.5">
          <span className="font-semibold text-ink-50 tabular-nums">{euros(entry.amount)}</span>
          <span className="text-ink-200 text-sm" title={entry.reason}>
            {allowed ? "Paid" : reasonFor(entry.reason)}
          </span>
        </div>
        <div className="mt-0.5 flex flex-wrap items-center gap-x-2 text-[11px] text-ink-400">
          <span className="font-mono">#{entry.seq}</span>
          {allowed ? null : (
            <code className={cx("font-mono", held ? "text-amber-300/80" : "text-red-300/80")}>
              {entry.reason}
            </code>
          )}
          <span>
            to <Hash value={entry.payTo} />
          </span>
          <span className="tabular-nums">{clock(entry.createdAt)}</span>
        </div>
      </div>
      <Button tone="quiet" size="sm" busy={checking} onClick={verify}>
        Verify proof
      </Button>
      {verdict === undefined ? null : (
        <p
          role="status"
          className={cx(
            "col-span-full flex animate-rise items-center gap-2 rounded-xl border px-3 py-2 text-xs sm:col-start-2",
            verdict.ok
              ? "border-emerald-400/25 bg-emerald-400/[0.07] text-emerald-200"
              : "border-red-500/40 bg-red-500/10 text-red-200",
          )}
        >
          {verdict.ok ? (
            <ShieldCheck aria-hidden="true" className="size-4 shrink-0" />
          ) : (
            <ShieldX aria-hidden="true" className="size-4 shrink-0" />
          )}
          <span className="min-w-0 break-words">{verdict.text}</span>
        </p>
      )}
    </li>
  );
}

export function Audit({ cordon }: { cordon: CordonState }) {
  const live = cordon.health?.mock !== true;
  const [verdicts, setVerdicts] = useState<ReadonlyMap<number, Verdict>>(new Map());
  const [checking, setChecking] = useState<number | null>(null);
  const [anchoring, setAnchoring] = useState(false);
  const [note, setNote] = useState<Verdict | null>(null);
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
    let verdict: Verdict;
    try {
      const proof = await guardian.auditProof(entry.seq);
      // Checked in this browser, from the entry and the proof alone.
      const included = (await verifyAuditProof(proof)) && proof.entry.entryHash === entry.entryHash;
      verdict = included
        ? {
            ok: true,
            text: `In the batch under root ${proof.merkleRoot.slice(0, 12)}…${proof.verifiedOnChain ? ", found on chain" : ""}`,
          }
        : { ok: false, text: "The proof does not lead to the root" };
    } catch (e) {
      verdict = { ok: false, text: e instanceof Error ? e.message : String(e) };
    }
    setVerdicts((current) => new Map(current).set(entry.seq, verdict));
    setChecking(null);
  };

  const anchor = async () => {
    setAnchoring(true);
    try {
      const anchored = await guardian.anchorAudit();
      setNote({
        ok: true,
        text: `Anchored ${plural(anchored.entryCount, "entry", "entries")} under root ${anchored.merkleRoot.slice(0, 12)}…`,
      });
      await cordon.refresh();
    } catch (e) {
      setNote({ ok: false, text: e instanceof Error ? e.message : String(e) });
    }
    setAnchoring(false);
  };

  const count = (decision: AuditEntry["decision"]) =>
    cordon.entries.filter((entry) => entry.decision === decision).length;
  const shown = cordon.entries.filter((entry) => filter === "all" || entry.decision === filter);
  const anchored = cordon.latestAnchor;

  return (
    <div className="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_360px]">
      <Card
        eyebrow="Audit log"
        title="Every decision, allowed or refused"
        action={
          <Segmented
            label="Which decisions to show"
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: "All", count: cordon.entries.length },
              { value: "ALLOW", label: "Allowed", count: count("ALLOW") },
              { value: "DENY", label: "Refused", count: count("DENY") },
            ]}
          />
        }
      >
        <div className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-2xl border border-white/[0.07] bg-ink-950/50 p-3.5 sm:p-4">
          <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-white/[0.05] text-ink-300">
            <Anchor aria-hidden="true" className="size-[18px]" />
          </span>
          <div className="min-w-48 flex-1 text-sm">
            {anchored === null ? (
              <p className="text-ink-400">Nothing anchored yet.</p>
            ) : (
              <p className="text-ink-200">
                Last anchor: {plural(anchored.entryCount, "entry", "entries")},{" "}
                <Hash
                  value={anchored.registerDataTxHash}
                  href={live ? explorerTx(anchored.registerDataTxHash) : undefined}
                />
              </p>
            )}
            {note === null ? null : (
              <p
                role="status"
                className={cx("mt-0.5 text-xs", note.ok ? "text-emerald-300" : "text-red-300")}
              >
                {note.text}
              </p>
            )}
          </div>
          <Button tone="quiet" busy={anchoring} onClick={anchor}>
            Anchor batch now
          </Button>
        </div>

        {cordon.entries.length === 0 ? (
          <Empty icon={<ScrollText aria-hidden="true" />} title="No decisions yet">
            Every payment your agent asks for is written here, whether it goes through or not.
          </Empty>
        ) : shown.length === 0 ? (
          <p className="py-10 text-center text-ink-400 text-sm">None of this kind.</p>
        ) : (
          <ul className="mt-2 divide-y divide-white/[0.06]">
            {shown.map((entry) => (
              <Row
                key={entry.seq}
                entry={entry}
                verdict={verdicts.get(entry.seq)}
                checking={checking === entry.seq}
                verify={() => verify(entry)}
              />
            ))}
          </ul>
        )}
      </Card>

      <div className="space-y-6 lg:sticky lg:top-24">
        <Card eyebrow="Protocol 11" title="Ready for protocol-level locks">
          <p className="mb-4 text-ink-300 text-sm leading-relaxed">
            The same allowance, as the lock Concordium's Protocol 11 will hold natively. The account
            keys that guard it today are replaced by the protocol itself.
          </p>
          {lock === null ? (
            <p className="rounded-2xl border border-white/15 border-dashed p-5 text-center text-ink-400 text-sm">
              Issue an allowance to see its lock.
            </p>
          ) : (
            <>
              <Json value={lock.config} />
              <div className="mt-2.5 flex items-center justify-between gap-2 text-ink-400 text-xs">
                <span className="flex items-center gap-1.5">
                  <Braces aria-hidden="true" className="size-3.5" />
                  {lock.cborHex.length / 2} bytes encoded
                </span>
                <CopyButton value={lock.cborHex} label="Copy the encoded lock" />
              </div>
            </>
          )}
        </Card>

        <Card title="How a proof is checked">
          <ol className="space-y-3.5">
            {STEPS.map((step, at) => (
              <li key={step} className="flex gap-3 text-ink-300 text-sm leading-snug">
                <span className="grid size-6 shrink-0 place-items-center rounded-full bg-red-500/15 font-mono font-semibold text-[11px] text-red-300">
                  {at + 1}
                </span>
                {step}
              </li>
            ))}
          </ol>
          <p className="mt-4 border-white/[0.06] border-t pt-4 text-ink-400 text-xs leading-relaxed">
            The arithmetic runs in this browser, from the entry and the proof alone.
          </p>
        </Card>
      </div>
    </div>
  );
}
