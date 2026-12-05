"use client";

import { type AttackResult, type MandateView, SCOPE } from "@cordon/sdk/browser";
import { QRCodeSVG } from "qrcode.react";
import { useState } from "react";
import { type CordonState, euros, flatten, guardian, principalFor, toUnits } from "@/lib/cordon";
import { reasonFor } from "@/lib/reasons";
import { Button, Card, Field, Hash, inputClass, Pill } from "./ui";

/**
 * Where the thief asks the money to go. The default is the development registry's attacker:
 * a well-formed address of no account.
 */
const THIEF =
  process.env["NEXT_PUBLIC_ATTACKER_ADDRESS"] ??
  "3c94CxQYdZgvgUB27jUZmBgcP8yg4us6hcHDjata2vRAVu4aWu";

function Budget({ mandate }: { mandate: MandateView }) {
  const cap = Number(mandate.totalCap) || 1;
  const share = (units: string) => `${(Number(units) / cap) * 100}%`;
  return (
    <div>
      <div className="flex h-2 overflow-hidden rounded-full bg-stone-200">
        <div className="bg-stone-900" style={{ width: share(mandate.spent) }} />
        <div className="bg-sky-400" style={{ width: share(mandate.reservedToChildren) }} />
      </div>
      <div className="mt-1 flex gap-4 text-xs text-stone-500">
        <span>{euros(mandate.spent)} spent</span>
        {mandate.reservedToChildren === "0" ? null : (
          <span>{euros(mandate.reservedToChildren)} delegated</span>
        )}
        <span>
          {euros(mandate.available)} left of {euros(mandate.totalCap)}
        </span>
      </div>
    </div>
  );
}

function Delegate({
  parent,
  cordon,
  close,
}: {
  parent: MandateView;
  cordon: CordonState;
  close: () => void;
}) {
  const [form, setForm] = useState({ label: "Solana sub-agent", total: 10, perPurchase: 5 });
  const [error, setError] = useState<string | null>(null);
  const submit = async () => {
    try {
      const refused = await principalFor(cordon.health).subDelegate({
        parentId: parent.id,
        childAgentAccount: "",
        childAgentTokenId: 0,
        childCis4HolderKey: "",
        totalCap: toUnits(form.total),
        maxPerTx: toUnits(form.perPurchase),
        dailyLimit: toUnits(form.total),
        humanConsentThreshold: toUnits(form.perPurchase),
        expiry: parent.expiry,
        // A sub-agent buys data, and nothing its parent may not.
        allowedScopeMask: parent.allowedScopeMask & SCOPE.data,
        recipients: "Any",
        label: form.label,
      });
      setError(refused);
      if (refused === null) {
        await cordon.refresh();
        close();
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <div className="mt-3 rounded-xl border border-stone-200 bg-stone-50 p-4">
      <div className="grid grid-cols-3 gap-3">
        <Field label="Agent">
          <input
            className={inputClass}
            value={form.label}
            onChange={(e) => setForm({ ...form, label: e.target.value })}
          />
        </Field>
        <Field label="Budget, €">
          <input
            type="number"
            min={0}
            className={inputClass}
            value={form.total}
            onChange={(e) => setForm({ ...form, total: Number(e.target.value) })}
          />
        </Field>
        <Field label="Most per purchase, €">
          <input
            type="number"
            min={0}
            className={inputClass}
            value={form.perPurchase}
            onChange={(e) => setForm({ ...form, perPurchase: Number(e.target.value) })}
          />
        </Field>
      </div>
      <div className="mt-3 flex items-center gap-3">
        <Button onClick={submit}>Delegate</Button>
        <Button tone="quiet" onClick={close}>
          Cancel
        </Button>
        {error === null ? null : <span className="text-sm text-red-700">{error}</span>}
      </div>
    </div>
  );
}

function Node({
  mandate,
  cordon,
  depth,
}: {
  mandate: MandateView;
  cordon: CordonState;
  depth: number;
}) {
  const [delegating, setDelegating] = useState(false);
  const [arming, setArming] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dead = mandate.effectiveRevoked;
  const kill = async () => {
    try {
      await principalFor(cordon.health).revoke(mandate.id);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setArming(false);
  };
  return (
    <div className={depth === 0 ? "" : "ml-6 border-l-2 border-stone-200 pl-5"}>
      <div
        className={`rounded-xl border p-4 ${dead ? "border-red-200 bg-red-50" : "border-stone-200 bg-white"}`}
      >
        <div className="mb-3 flex flex-wrap items-center gap-3">
          <span className="font-semibold">{mandate.label ?? `Agent ${mandate.id}`}</span>
          <Pill tone={dead ? "bad" : "good"}>{dead ? "Stopped" : "Active"}</Pill>
          <span className="text-xs text-stone-500">
            up to {euros(mandate.maxPerTx)} a purchase, asks you above{" "}
            {euros(mandate.humanConsentThreshold)}
          </span>
          <span className="ml-auto flex gap-2">
            {dead || mandate.maxDepthRemaining === 0 ? null : (
              <Button
                tone="quiet"
                className="px-3 py-1 text-xs"
                onClick={() => setDelegating(!delegating)}
              >
                Delegate
              </Button>
            )}
            {dead ? null : arming ? (
              <Button tone="danger" className="px-3 py-1 text-xs" onClick={kill}>
                Confirm: stop this agent and all below it
              </Button>
            ) : (
              <Button tone="danger" className="px-3 py-1 text-xs" onClick={() => setArming(true)}>
                Emergency kill
              </Button>
            )}
          </span>
        </div>
        <Budget mandate={mandate} />
        {error === null ? null : <p className="mt-2 text-sm text-red-700">{error}</p>}
        {delegating ? (
          <Delegate parent={mandate} cordon={cordon} close={() => setDelegating(false)} />
        ) : null}
      </div>
      <div className="mt-3 space-y-3">
        {mandate.children.map((child) => (
          <Node key={child.id} mandate={child} cordon={cordon} depth={depth + 1} />
        ))}
      </div>
    </div>
  );
}

function LeakedKey({ root, cordon }: { root: MandateView; cordon: CordonState }) {
  const leaked = cordon.details.get(root.id)?.leakedKeyDemo;
  const [result, setResult] = useState<(AttackResult & { readonly what: string }) | null>(null);
  const [error, setError] = useState<string | null>(null);
  const attack = async (
    attackType: "single_sig_transfer" | "update_credential_keys",
    what: string,
  ) => {
    setError(null);
    try {
      const outcome = await guardian.attackLeakedKey({
        mandateId: root.id,
        attackerAddress: THIEF,
        amount: root.pltBalance,
        attackType,
      });
      setResult({ ...outcome, what });
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <Card title="The agent's key, published" tone="danger">
      <div className="flex flex-wrap gap-6">
        {leaked === undefined ? (
          <p className="text-sm text-stone-500">This backend does not publish the key.</p>
        ) : (
          <div className="text-center">
            <QRCodeSVG value={leaked.privKeyHex} size={150} />
            <div className="mt-2 w-[150px] break-all font-mono text-[9px] leading-tight text-stone-400">
              {leaked.privKeyHex}
            </div>
          </div>
        )}
        <div className="min-w-64 flex-1">
          <p className="text-sm text-stone-600">
            This is the private key your agent signs with. The account holds{" "}
            <strong>{euros(root.pltBalance)}</strong>. Anyone may try to take it: a payment needs a
            second signature, and that one is given only to purchases your allowance permits.
          </p>
          <div className="mt-4 flex flex-wrap gap-3">
            <Button
              tone="danger"
              onClick={() => attack("single_sig_transfer", "Transfer with the agent's key alone")}
            >
              Steal the money with this key
            </Button>
            <Button
              tone="danger"
              onClick={() => attack("update_credential_keys", "Replace the account's keys")}
            >
              Take over the account
            </Button>
          </div>
          {result === null ? null : (
            <div className="mt-4 rounded-xl border border-red-200 bg-red-50 p-3 text-sm">
              <div className="font-semibold text-red-800">
                Blocked {result.layer === "L1_NODE" ? "by the network" : "by the co-signer"}:{" "}
                {reasonFor(result.errorCode)}{" "}
                <span className="font-mono text-[10px] font-normal">{result.errorCode}</span>
              </div>
              <div className="text-stone-700">{result.what}.</div>
              {result.rawNodeError === "" ? null : (
                <div className="mt-1 font-mono text-xs text-stone-500">{result.rawNodeError}</div>
              )}
              <div className="mt-1 text-stone-700">
                Balance afterwards: <strong>{euros(result.lockAccountBalanceAfter)}</strong>. Logged
                as entry #{result.auditSeq}.
              </div>
            </div>
          )}
          {error === null ? null : <p className="mt-3 text-sm text-red-700">{error}</p>}
        </div>
      </div>
    </Card>
  );
}

function Consents({ cordon }: { cordon: CordonState }) {
  const [error, setError] = useState<string | null>(null);
  const waiting = [...cordon.details.values()].flatMap((d) =>
    d.pendingConsents.filter((consent) => !consent.approved),
  );
  if (waiting.length === 0) {
    return null;
  }
  const approve = async (intentHash: string) => {
    try {
      await principalFor(cordon.health).approveConsent(intentHash);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <div className="fixed right-6 bottom-6 z-10 w-96 space-y-3">
      {waiting.map((consent) => (
        <div
          key={consent.intentHash}
          className="rounded-2xl border border-amber-300 bg-white p-5 shadow-xl"
        >
          <div className="text-sm font-semibold text-amber-800">Your agent asks for approval</div>
          <div className="mt-1 text-2xl font-semibold">{euros(consent.amount)}</div>
          <div className="mt-1 text-sm text-stone-600">
            {consent.reason ?? "A purchase above the amount you let it spend unasked."}
          </div>
          <div className="mt-1 text-xs text-stone-500">
            To <Hash value={consent.payTo} />
          </div>
          <div className="mt-4 flex gap-3">
            <Button onClick={() => approve(consent.intentHash)}>Approve</Button>
          </div>
          {error === null ? null : <p className="mt-2 text-sm text-red-700">{error}</p>}
        </div>
      ))}
    </div>
  );
}

export function Agents({ cordon }: { cordon: CordonState }) {
  const root = cordon.roots.at(-1);
  if (root === undefined) {
    return (
      <Card>
        <p className="text-sm text-stone-600">No allowance yet. Issue one on the first tab.</p>
      </Card>
    );
  }
  return (
    <div className="space-y-6">
      <LeakedKey root={root} cordon={cordon} />
      <Card title="Who may spend, and how much">
        <p className="mb-4 text-sm text-stone-600">
          {flatten(root).length === 1
            ? "One agent spends under this allowance."
            : `${flatten(root).length} agents spend under this allowance, each within its parent's limits.`}{" "}
          The account holds {euros(root.pltBalance)} and no network currency: fees are paid for it.
        </p>
        <Node mandate={root} cordon={cordon} depth={0} />
      </Card>
      <Consents cordon={cordon} />
    </div>
  );
}
