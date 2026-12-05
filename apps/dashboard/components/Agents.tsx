"use client";

import { type AttackResult, type MandateView, SCOPE } from "@cordon/sdk/browser";
import {
  Bot,
  Check,
  CreditCard,
  Hand,
  KeyRound,
  OctagonX,
  ShieldCheck,
  ShieldX,
  Skull,
  Split,
  UserRoundX,
} from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { useState } from "react";
import { type CordonState, euros, flatten, guardian, principalFor, toUnits } from "@/lib/cordon";
import { clock, day, plural, scopeLabels } from "@/lib/format";
import { reasonFor } from "@/lib/reasons";
import { Button, Card, CopyButton, cx, Empty, Field, Hash, Input, Pill, Problem } from "./ui";

/**
 * Where the thief asks the money to go. The default is the development registry's attacker:
 * a well-formed address of no account.
 */
const THIEF =
  process.env["NEXT_PUBLIC_ATTACKER_ADDRESS"] ??
  "3c94CxQYdZgvgUB27jUZmBgcP8yg4us6hcHDjata2vRAVu4aWu";

/** The account's four keys, in the order of their indices. Two of them sign a payment. */
const KEYS = [
  { id: "k0", holder: "You", note: "Your wallet" },
  { id: "k1", holder: "You", note: "Recovery, offline" },
  { id: "k2", holder: "The agent", note: "Published here" },
  { id: "k3", holder: "Co-signer", note: "Signs purchases only" },
] as const;

function Budget({ mandate, dead }: { mandate: MandateView; dead: boolean }) {
  const cap = Number(mandate.totalCap) || 1;
  const share = (units: string) => `${Math.min(100, (Number(units) / cap) * 100)}%`;
  return (
    <div className={cx("mt-5", dead ? "opacity-45 grayscale" : "")}>
      <div className="flex h-2.5 overflow-hidden rounded-full bg-white/[0.07]">
        <div
          className="bg-linear-to-r from-red-600 to-red-400 transition-[width] duration-700"
          style={{ width: share(mandate.spent) }}
        />
        <div
          className="tape-faint bg-red-400/25 transition-[width] duration-700"
          style={{ width: share(mandate.reservedToChildren) }}
        />
      </div>
      <div className="mt-2.5 flex flex-wrap items-center gap-x-5 gap-y-1 text-xs">
        <span className="flex items-center gap-1.5 text-ink-400">
          <span aria-hidden="true" className="size-2 rounded-full bg-red-500" />
          <span className="font-medium text-ink-100 tabular-nums">{euros(mandate.spent)}</span>{" "}
          spent
        </span>
        {mandate.reservedToChildren === "0" ? null : (
          <span className="flex items-center gap-1.5 text-ink-400">
            <span aria-hidden="true" className="tape-faint size-2 rounded-full bg-red-400/40" />
            <span className="font-medium text-ink-100 tabular-nums">
              {euros(mandate.reservedToChildren)}
            </span>{" "}
            delegated
          </span>
        )}
        <span className="ml-auto text-ink-400">
          <span className="font-medium text-ink-100 tabular-nums">{euros(mandate.available)}</span>{" "}
          left of {euros(mandate.totalCap)}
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
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const submit = async () => {
    setBusy(true);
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
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="mt-5 animate-rise rounded-2xl border border-white/[0.08] bg-ink-950/60 p-4 sm:p-5">
      <p className="mb-4 text-ink-400 text-xs leading-relaxed">
        A share of this agent's budget for another agent. It buys data only, and never more than its
        parent may.
      </p>
      <div className="grid gap-4 sm:grid-cols-3">
        <Field label="Agent">
          <Input value={form.label} onChange={(e) => setForm({ ...form, label: e.target.value })} />
        </Field>
        <Field label="Budget">
          <Input
            type="number"
            inputMode="decimal"
            min={0}
            lead="€"
            value={form.total}
            onChange={(e) => setForm({ ...form, total: Math.max(0, Number(e.target.value)) })}
          />
        </Field>
        <Field label="Most per purchase">
          <Input
            type="number"
            inputMode="decimal"
            min={0}
            lead="€"
            value={form.perPurchase}
            onChange={(e) => setForm({ ...form, perPurchase: Math.max(0, Number(e.target.value)) })}
          />
        </Field>
      </div>
      <div className="mt-4 flex flex-wrap items-center gap-3">
        <Button size="sm" busy={busy} icon={<Split aria-hidden="true" />} onClick={submit}>
          Delegate
        </Button>
        <Button size="sm" tone="ghost" onClick={close}>
          Cancel
        </Button>
        {error === null ? null : <Problem>{error}</Problem>}
      </div>
    </div>
  );
}

function Node({
  mandate,
  cordon,
  depth,
  last,
}: {
  mandate: MandateView;
  cordon: CordonState;
  depth: number;
  last: boolean;
}) {
  const [delegating, setDelegating] = useState(false);
  const [arming, setArming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dead = mandate.effectiveRevoked;
  const name = mandate.label ?? `Agent ${mandate.id}`;
  const below = flatten(mandate).length - 1;
  const buys = scopeLabels(mandate.allowedScopeMask);
  const kill = async () => {
    setBusy(true);
    try {
      await principalFor(cordon.health).revoke(mandate.id);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy(false);
    setArming(false);
  };
  return (
    <div className={depth === 0 ? "" : "relative pl-7 sm:pl-10"}>
      {depth === 0 ? null : (
        <>
          {/* The branch from the parent, and the trunk going on to the next child. */}
          <span
            aria-hidden="true"
            className="-top-3 absolute left-2 h-[52px] w-5 rounded-bl-2xl border-white/15 border-b border-l sm:left-4 sm:w-6"
          />
          {last ? null : (
            <span
              aria-hidden="true"
              className="-top-3 absolute bottom-0 left-2 border-white/15 border-l sm:left-4"
            />
          )}
        </>
      )}
      <div
        className={cx(
          "rounded-2xl border p-4 transition sm:p-5",
          dead
            ? "border-white/[0.06] bg-ink-950/50"
            : arming
              ? "border-red-500/60 bg-red-950/30"
              : "border-white/[0.08] bg-ink-850/70",
        )}
      >
        <div className="flex flex-wrap items-center gap-x-3.5 gap-y-3">
          <span
            className={cx(
              "grid size-11 shrink-0 place-items-center rounded-xl",
              dead ? "bg-white/[0.05] text-ink-500" : "bg-red-500/15 text-red-400",
            )}
          >
            <Bot aria-hidden="true" className="size-5" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span
                className={cx("font-semibold", dead ? "text-ink-400 line-through" : "text-ink-50")}
              >
                {name}
              </span>
              <Pill tone={dead ? "bad" : "good"} dot>
                {dead ? "Stopped" : "Active"}
              </Pill>
            </div>
            <p className="mt-0.5 text-ink-400 text-xs">
              up to {euros(mandate.maxPerTx)} a purchase, asks you above{" "}
              {euros(mandate.humanConsentThreshold)}, until {day(mandate.expiry)}
            </p>
          </div>
          {dead ? null : (
            <div className="flex gap-2">
              {mandate.maxDepthRemaining === 0 ? null : (
                <Button
                  tone="quiet"
                  size="sm"
                  icon={<Split aria-hidden="true" />}
                  aria-expanded={delegating}
                  onClick={() => {
                    setDelegating(!delegating);
                    setArming(false);
                  }}
                >
                  Delegate
                </Button>
              )}
              <Button
                tone="danger"
                size="sm"
                icon={<OctagonX aria-hidden="true" />}
                aria-expanded={arming}
                onClick={() => {
                  setArming(!arming);
                  setDelegating(false);
                }}
              >
                Emergency kill
              </Button>
            </div>
          )}
        </div>

        <Budget mandate={mandate} dead={dead} />

        {buys.length === 0 ? null : (
          <div className="mt-3.5 flex flex-wrap gap-1.5">
            {buys.map((label) => (
              <span
                key={label}
                className="rounded-md border border-white/[0.07] bg-white/[0.03] px-2 py-0.5 text-[11px] text-ink-400"
              >
                {label}
              </span>
            ))}
            {mandate.requireVerifiedMerchant ? (
              <span className="rounded-md border border-white/[0.07] bg-white/[0.03] px-2 py-0.5 text-[11px] text-ink-400">
                Verified merchants only
              </span>
            ) : null}
          </div>
        )}

        {arming ? (
          <div className="mt-5 animate-pop overflow-hidden rounded-2xl border border-red-500/50">
            <div aria-hidden="true" className="tape h-1.5 animate-tape" />
            <div className="flex flex-wrap items-center gap-x-4 gap-y-3 bg-red-950/50 p-4">
              <p className="min-w-56 flex-1 text-red-100 text-sm leading-relaxed">
                Stops {name}
                {below === 0 ? "" : ` and the ${plural(below, "agent")} below it`} at once: payments
                are refused and the credential is withdrawn.
              </p>
              <div className="flex flex-wrap gap-2">
                <Button size="sm" busy={busy} icon={<OctagonX aria-hidden="true" />} onClick={kill}>
                  Confirm: stop this agent and all below it
                </Button>
                <Button size="sm" tone="ghost" onClick={() => setArming(false)}>
                  Cancel
                </Button>
              </div>
            </div>
          </div>
        ) : null}
        {error === null ? null : (
          <div className="mt-3">
            <Problem>{error}</Problem>
          </div>
        )}
        {delegating ? (
          <Delegate parent={mandate} cordon={cordon} close={() => setDelegating(false)} />
        ) : null}
      </div>
      {mandate.children.length === 0 ? null : (
        <div className="mt-3 space-y-3">
          {mandate.children.map((child, at) => (
            <Node
              key={child.id}
              mandate={child}
              cordon={cordon}
              depth={depth + 1}
              last={at === mandate.children.length - 1}
            />
          ))}
        </div>
      )}
    </div>
  );
}

function KeyRing() {
  return (
    <div>
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        {KEYS.map(({ id, holder, note }) => {
          const published = id === "k2";
          return (
            <div
              key={id}
              className={cx(
                "rounded-xl border p-3",
                published
                  ? "tape-faint border-red-500/60 bg-red-500/10"
                  : "border-white/[0.08] bg-ink-950/50",
              )}
            >
              <div className="flex items-center justify-between">
                <KeyRound
                  aria-hidden="true"
                  className={cx("size-4", published ? "text-red-400" : "text-ink-400")}
                />
                <span className="font-mono text-[10px] text-ink-400">{id}</span>
              </div>
              <div className="mt-2.5 font-medium text-ink-50 text-sm">{holder}</div>
              <div className={cx("text-[11px]", published ? "text-red-300" : "text-ink-400")}>
                {note}
              </div>
            </div>
          );
        })}
      </div>
      <p className="mt-2.5 text-ink-400 text-xs leading-relaxed">
        Any two of these four keys sign for the account. The published one is a single key. Two are
        yours, so you can always take everything back without anyone else.
      </p>
    </div>
  );
}

type Attack = "single_sig_transfer" | "update_credential_keys";

function Verdict({ result }: { result: AttackResult & { readonly what: string } }) {
  const by = result.layer === "L1_NODE" ? "by the network" : "by the co-signer";
  return (
    <div
      role="status"
      className={cx(
        "mt-5 animate-pop overflow-hidden rounded-2xl border",
        result.blocked ? "border-red-500/50 bg-red-950/40" : "border-amber-400/60 bg-amber-950/40",
      )}
    >
      <div
        aria-hidden="true"
        className={cx("h-1.5", result.blocked ? "tape animate-tape" : "bg-amber-400")}
      />
      <div className="flex gap-4 p-4 sm:p-5">
        <span
          className={cx(
            "grid size-12 shrink-0 place-items-center rounded-xl text-white",
            result.blocked ? "bg-red-600 shadow-[0_0_28px_rgb(231_0_11/0.65)]" : "bg-amber-500",
          )}
        >
          {result.blocked ? (
            <ShieldCheck aria-hidden="true" className="size-6" />
          ) : (
            <ShieldX aria-hidden="true" className="size-6" />
          )}
        </span>
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
            <span className="font-bold text-[11px] text-red-300 uppercase tracking-[0.18em]">
              {result.blocked ? `Blocked ${by}` : "Not blocked"}
            </span>
            <code className="rounded-md bg-black/40 px-1.5 py-0.5 font-mono text-[10px] text-red-200/80">
              {result.errorCode}
            </code>
          </div>
          <p className="mt-1.5 font-semibold text-[15px] text-ink-50">
            {reasonFor(result.errorCode)}
          </p>
          <p className="mt-0.5 text-ink-300 text-sm">{result.what}.</p>
          {result.rawNodeError === "" ? null : (
            <p className="mt-2 break-words font-mono text-[11px] text-ink-400">
              {result.rawNodeError}
            </p>
          )}
          <p className="mt-3 text-ink-300 text-sm">
            Balance afterwards:{" "}
            <strong className="font-semibold text-ink-50 tabular-nums">
              {euros(result.lockAccountBalanceAfter)}
            </strong>
            . Logged as entry #{result.auditSeq}.
          </p>
        </div>
      </div>
    </div>
  );
}

function LeakedKey({ root, cordon }: { root: MandateView; cordon: CordonState }) {
  const leaked = cordon.details.get(root.id)?.leakedKeyDemo;
  const [result, setResult] = useState<(AttackResult & { readonly what: string }) | null>(null);
  const [running, setRunning] = useState<Attack | null>(null);
  const [error, setError] = useState<string | null>(null);
  const attack = async (attackType: Attack, what: string) => {
    setError(null);
    setRunning(attackType);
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
    } finally {
      setRunning(null);
    }
  };
  return (
    <Card tone="signal" eyebrow="Leaked on purpose" title="The agent's key, published">
      <div className="grid gap-x-8 gap-y-6 md:grid-cols-[auto_minmax(0,1fr)]">
        {leaked === undefined ? (
          <p className="text-ink-400 text-sm">This backend does not publish the key.</p>
        ) : (
          <div className="w-[200px] max-md:mx-auto">
            <div className="relative rounded-2xl bg-white p-3 shadow-[0_0_60px_-12px_rgb(231_0_11/0.7)]">
              <QRCodeSVG value={leaked.privKeyHex} size={176} bgColor="#ffffff" fgColor="#12090a" />
              <span
                aria-hidden="true"
                className="absolute inset-x-3 top-3 h-0.5 animate-scan rounded-full bg-red-500 shadow-[0_0_12px_2px_rgb(251_44_54/0.9)] [--scan-travel:174px]"
              />
              {[
                "-top-1.5 -left-1.5 border-t-2 border-l-2 rounded-tl-xl",
                "-top-1.5 -right-1.5 border-t-2 border-r-2 rounded-tr-xl",
                "-bottom-1.5 -left-1.5 border-b-2 border-l-2 rounded-bl-xl",
                "-right-1.5 -bottom-1.5 border-r-2 border-b-2 rounded-br-xl",
              ].map((corner) => (
                <span
                  key={corner}
                  aria-hidden="true"
                  className={cx("absolute size-5 border-red-500", corner)}
                />
              ))}
            </div>
            <div className="mt-4 flex items-start gap-1">
              <code className="min-w-0 break-all font-mono text-[10px] text-ink-400 leading-relaxed">
                {leaked.privKeyHex}
              </code>
              <CopyButton value={leaked.privKeyHex} label="Copy the key" />
            </div>
          </div>
        )}
        <div className="min-w-0">
          <p className="text-[15px] text-ink-300 leading-relaxed">
            This is the private key your agent signs with. The account holds{" "}
            <strong className="font-semibold text-ink-50 tabular-nums">
              {euros(root.pltBalance)}
            </strong>
            . Anyone may try to take it: a payment needs a second signature, and that one is given
            only to purchases your allowance permits.
          </p>
          <div className="mt-5">
            <KeyRing />
          </div>
          <div className="mt-6 flex flex-wrap gap-3">
            <Button
              tone="attack"
              busy={running === "single_sig_transfer"}
              disabled={running !== null}
              icon={<Skull aria-hidden="true" />}
              onClick={() => attack("single_sig_transfer", "Transfer with the agent's key alone")}
            >
              Steal the money with this key
            </Button>
            <Button
              tone="attack"
              busy={running === "update_credential_keys"}
              disabled={running !== null}
              icon={<UserRoundX aria-hidden="true" />}
              onClick={() => attack("update_credential_keys", "Replace the account's keys")}
            >
              Take over the account
            </Button>
          </div>
          {result === null ? null : <Verdict key={result.auditSeq} result={result} />}
          {error === null ? null : (
            <div className="mt-4">
              <Problem>{error}</Problem>
            </div>
          )}
        </div>
      </div>
    </Card>
  );
}

function Consents({ root, cordon }: { root: MandateView; cordon: CordonState }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const agents = flatten(root);
  const waiting = agents
    .flatMap((mandate) => cordon.details.get(mandate.id)?.pendingConsents ?? [])
    .filter((consent) => !consent.approved);
  if (waiting.length === 0) {
    return null;
  }
  const approve = async (intentHash: string) => {
    setBusy(intentHash);
    try {
      await principalFor(cordon.health).approveConsent(intentHash);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy(null);
  };
  return (
    <div className="space-y-3">
      {waiting.map((consent) => {
        const asker = agents.find((mandate) => mandate.id === consent.mandateId);
        return (
          <section
            key={consent.intentHash}
            className="lit animate-pop overflow-hidden rounded-3xl border border-amber-400/40 bg-linear-to-br from-amber-400/[0.13] via-ink-900/80 to-ink-900/80 backdrop-blur-md"
          >
            <div className="flex flex-wrap items-center gap-x-5 gap-y-4 p-5 sm:p-6">
              <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-amber-400/15 text-amber-300">
                <Hand aria-hidden="true" className="size-6" />
              </span>
              <div className="min-w-56 flex-1">
                <p className="font-semibold text-[11px] text-amber-300 uppercase tracking-[0.14em]">
                  Your agent asks for approval
                </p>
                <p className="mt-1 font-semibold text-[32px] text-ink-50 tabular-nums leading-none tracking-[-0.02em]">
                  {euros(consent.amount)}
                </p>
                <p className="mt-2 text-ink-300 text-sm">
                  {consent.reason ?? "A purchase above the amount you let it spend unasked."}
                </p>
                <p className="mt-1 text-ink-400 text-xs">
                  {asker === undefined ? "" : `${asker.label ?? `Agent ${asker.id}`} pays `}
                  <Hash value={consent.payTo} />
                  {clock(consent.expiresAt) === ""
                    ? ""
                    : `. The request lapses at ${clock(consent.expiresAt)}.`}
                </p>
              </div>
              <Button
                size="lg"
                busy={busy === consent.intentHash}
                icon={<Check aria-hidden="true" />}
                onClick={() => approve(consent.intentHash)}
              >
                Approve
              </Button>
            </div>
            {error === null ? null : (
              <div className="px-6 pb-5">
                <Problem>{error}</Problem>
              </div>
            )}
          </section>
        );
      })}
    </div>
  );
}

export function Agents({ cordon, setUp }: { cordon: CordonState; setUp: () => void }) {
  const root = cordon.roots.at(-1);
  if (root === undefined) {
    return (
      <Card>
        <Empty
          icon={<Bot aria-hidden="true" />}
          title="No allowance yet"
          action={
            <Button icon={<CreditCard aria-hidden="true" />} onClick={setUp}>
              Set an allowance
            </Button>
          }
        >
          Issue one, and the agent that spends under it appears here with its key, its limits and
          its stop button.
        </Empty>
      </Card>
    );
  }
  const count = flatten(root).length;
  return (
    <div className="space-y-6">
      <Consents root={root} cordon={cordon} />
      <LeakedKey root={root} cordon={cordon} />
      <Card eyebrow="Mandates" title="Who may spend, and how much">
        <p className="mb-5 max-w-2xl text-ink-300 text-sm leading-relaxed">
          {count === 1
            ? "One agent spends under this allowance."
            : `${count} agents spend under this allowance, each within its parent's limits.`}{" "}
          The account holds {euros(root.pltBalance)} and no network currency: fees are paid for it.
        </p>
        <Node mandate={root} cordon={cordon} depth={0} last />
      </Card>
    </div>
  );
}
