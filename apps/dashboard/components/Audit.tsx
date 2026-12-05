"use client";

import { type AuditEntry, type LockConfigV0, verifyAuditProof } from "@cordon/sdk/browser";
import { useEffect, useState } from "react";
import { type CordonState, euros, explorerTx, guardian } from "@/lib/cordon";
import { reasonFor } from "@/lib/reasons";
import { Button, Card, Hash, Pill } from "./ui";

type Verdict = { readonly ok: boolean; readonly text: string };

export function Audit({ cordon }: { cordon: CordonState }) {
  const live = cordon.health?.mock !== true;
  const [verdicts, setVerdicts] = useState<ReadonlyMap<number, Verdict>>(new Map());
  const [note, setNote] = useState<string | null>(null);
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
    setVerdicts(new Map(verdicts).set(entry.seq, verdict));
  };

  const anchor = async () => {
    try {
      const anchored = await guardian.anchorAudit();
      setNote(
        `Anchored ${anchored.entryCount} entries under root ${anchored.merkleRoot.slice(0, 12)}…`,
      );
      await cordon.refresh();
    } catch (e) {
      setNote(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <div className="grid gap-6 lg:grid-cols-3">
      <div className="lg:col-span-2">
        <Card title="Every decision, allowed or refused">
          <div className="mb-4 flex flex-wrap items-center gap-3 text-sm">
            <Button tone="quiet" onClick={anchor}>
              Anchor batch now
            </Button>
            {cordon.latestAnchor === null ? (
              <span className="text-stone-500">Nothing anchored yet.</span>
            ) : (
              <span className="text-stone-600">
                Last anchor: {cordon.latestAnchor.entryCount} entries,{" "}
                <Hash
                  value={cordon.latestAnchor.registerDataTxHash}
                  href={live ? explorerTx(cordon.latestAnchor.registerDataTxHash) : undefined}
                />
              </span>
            )}
            {note === null ? null : <span className="text-stone-600">{note}</span>}
          </div>
          {cordon.entries.length === 0 ? (
            <p className="text-sm text-stone-500">No decisions yet.</p>
          ) : (
            <ul className="divide-y divide-stone-100">
              {cordon.entries.map((entry) => {
                const verdict = verdicts.get(entry.seq);
                return (
                  <li key={entry.seq} className="flex flex-wrap items-center gap-3 py-2.5 text-sm">
                    <span className="w-8 font-mono text-xs text-stone-400">#{entry.seq}</span>
                    <Pill tone={entry.decision === "ALLOW" ? "good" : "bad"}>
                      {entry.decision === "ALLOW" ? "Allowed" : "Refused"}
                    </Pill>
                    <span className="w-20 font-medium">{euros(entry.amount)}</span>
                    <span className="text-stone-600" title={entry.reason}>
                      {entry.decision === "ALLOW" ? "paid to" : reasonFor(entry.reason)}
                    </span>
                    {entry.decision === "ALLOW" ? null : (
                      <span className="font-mono text-[10px] text-stone-400">{entry.reason}</span>
                    )}
                    <Hash value={entry.payTo} />
                    <span className="ml-auto flex items-center gap-2">
                      {verdict === undefined ? null : (
                        <span className={verdict.ok ? "text-emerald-700" : "text-red-700"}>
                          {verdict.ok ? "✓" : "✗"} {verdict.text}
                        </span>
                      )}
                      <Button
                        tone="quiet"
                        className="px-2 py-1 text-xs"
                        onClick={() => verify(entry)}
                      >
                        Verify proof
                      </Button>
                    </span>
                  </li>
                );
              })}
            </ul>
          )}
        </Card>
      </div>

      <Card title="Ready for protocol-level locks">
        <p className="mb-3 text-sm text-stone-600">
          The same allowance, as the lock Concordium's Protocol 11 will hold natively. The account
          keys that guard it today are replaced by the protocol itself.
        </p>
        {lock === null ? (
          <p className="text-sm text-stone-500">Issue an allowance to see its lock.</p>
        ) : (
          <>
            <pre className="max-h-80 overflow-auto rounded-lg bg-stone-900 p-3 text-xs text-stone-100">
              {JSON.stringify(lock.config, null, 2)}
            </pre>
            <p className="mt-2 text-xs text-stone-500">{lock.cborHex.length / 2} bytes encoded</p>
          </>
        )}
      </Card>
    </div>
  );
}
