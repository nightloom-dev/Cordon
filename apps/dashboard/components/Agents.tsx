"use client";

import {
  type AttackResult,
  type AuditEntry,
  type MandateView,
  type PendingConsentView,
  SCOPE,
} from "@cordon/sdk/browser";
import { QRCodeSVG } from "qrcode.react";
import { useState } from "react";
import { type CordonState, euros, flatten, guardian, principalFor, toUnits } from "@/lib/cordon";
import { type Decision, isPending, type Reading, read, requestOf } from "@/lib/decisions";
import { clock, day, plural, scopeLabels } from "@/lib/format";
import { Dots, Gauge, LockFigure, LockLegend, THRESHOLD, useTurning } from "./lock";
import { Record } from "./Record";
import { Shop } from "./Shop";
import { Button, CopyButton, cx, Field, Hash, Head, Input, Lamp, Problem, Seq, Tag } from "./ui";

/**
 * Where the thief asks the money to go. The default is the development registry's attacker:
 * a well-formed address of no account.
 */
const THIEF =
  process.env["NEXT_PUBLIC_ATTACKER_ADDRESS"] ??
  "3c94CxQYdZgvgUB27jUZmBgcP8yg4us6hcHDjata2vRAVu4aWu";

const figure = "font-semibold text-ivory tabular-nums";

function Budget({ mandate, dead }: { mandate: MandateView; dead: boolean }) {
  const cap = Number(mandate.totalCap) || 1;
  const share = (units: string) => (Number(units) / cap) * 100;
  const delegated = mandate.reservedToChildren !== "0";
  return (
    <div className={dead ? "opacity-50" : ""}>
      <Gauge
        spent={share(mandate.spent)}
        delegated={share(mandate.reservedToChildren)}
        label={`${euros(mandate.spent)} spent${
          delegated ? ` and ${euros(mandate.reservedToChildren)} delegated` : ""
        } of ${euros(mandate.totalCap)}`}
      />
      <div className="mt-2 flex flex-wrap items-center gap-x-7 gap-y-1.5 text-[14px] text-steel">
        <span className="flex items-center gap-2">
          <span aria-hidden="true" className="size-[9px] bg-ivory" />
          <span>
            <strong className={figure}>{euros(mandate.spent)}</strong> spent
          </span>
        </span>
        {delegated ? (
          <span className="flex items-center gap-2">
            <span aria-hidden="true" className="hatch size-[9px] border border-ivory text-ivory" />
            <span>
              <strong className={figure}>{euros(mandate.reservedToChildren)}</strong> delegated
            </span>
          </span>
        ) : null}
        <span className="ml-auto">
          <strong className={figure}>{euros(mandate.available)}</strong> left of{" "}
          {euros(mandate.totalCap)}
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
      const refused = await principalFor(cordon.health, cordon.session).subDelegate({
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
    <div className="mt-5 animate-rise rounded-xs border border-rule p-4 sm:p-5">
      <p className="mb-4 text-[14px] text-steel leading-relaxed">
        A share of this agent's budget for another agent. It buys data only, and never more than its
        parent may.
      </p>
      <div className="grid gap-x-7 gap-y-5 sm:grid-cols-3">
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
      <div className="mt-5 flex flex-wrap items-center gap-x-4 gap-y-3">
        <Button busy={busy} onClick={submit}>
          Delegate
        </Button>
        <Button tone="text" onClick={close}>
          Cancel
        </Button>
        {error === null ? null : <Problem>{error}</Problem>}
      </div>
    </div>
  );
}

/** One agent as a box in a rack: its number, its name, its limits and its stop. */
function Node({
  mandate,
  cordon,
  number,
  depth,
}: {
  mandate: MandateView;
  cordon: CordonState;
  /** Its place under the allowance: 1, then 1.1 and 1.2 below it. */
  number: string;
  depth: number;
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
      await principalFor(cordon.health, cordon.session).revoke(mandate.id);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy(false);
    setArming(false);
  };
  return (
    <div className={cx("flex", depth === 0 ? "" : "pl-3 sm:pl-[clamp(16px,4vw,44px)]")}>
      {depth === 0 ? null : (
        // The branch from the parent.
        <div
          aria-hidden="true"
          className="mr-2.5 h-[46px] w-3.5 shrink-0 border-steel border-b border-l sm:mr-[18px] sm:w-[26px]"
        />
      )}
      <div className="min-w-0 flex-1">
        <div className={cx("border-t pt-[26px] pb-7", depth === 0 ? "border-rule" : "border-line")}>
          <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
            <span
              className={cx(
                "caps shrink-0 rounded-xs border px-[9px] py-[3px] text-[14px]",
                dead ? "border-rule text-steel" : "border-brass text-brass",
              )}
            >
              <Seq value={number} />
            </span>
            <h3
              className={cx(
                "caps text-[26px] leading-none tracking-[0.03em] sm:text-[30px]",
                dead ? "text-steel line-through" : "text-ivory",
              )}
            >
              {name}
            </h3>
            <span
              className={cx(
                "caps flex items-center gap-2 text-[13px] tracking-[0.1em]",
                dead ? "text-ivory" : "text-steel",
              )}
            >
              <Lamp state={dead ? "off" : "on"} />
              {dead ? "Stopped" : "Active"}
            </span>
            {dead ? null : (
              <div className="ml-auto flex flex-wrap gap-2">
                {mandate.maxDepthRemaining === 0 || cordon.session !== null ? null : (
                  <Button
                    tone="line"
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
                  tone="kill"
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
          <p className="mt-2 mb-4 text-[15px] text-steel">
            up to {euros(mandate.maxPerTx)} a purchase, asks you above{" "}
            {euros(mandate.humanConsentThreshold)}, until {day(mandate.expiry)}
          </p>

          <Budget mandate={mandate} dead={dead} />

          {buys.length === 0 ? null : (
            <div className="mt-4 flex flex-wrap gap-1.5">
              {buys.map((label) => (
                <Tag key={label}>{label}</Tag>
              ))}
              {mandate.requireVerifiedMerchant ? <Tag>Verified merchants only</Tag> : null}
            </div>
          )}

          {arming ? (
            // The guard is up: the hatching is the cover that was over the switch.
            <div className="mt-5 flex animate-rise overflow-hidden rounded-xs border border-ivory">
              <span aria-hidden="true" className="hatch w-3 shrink-0 text-ivory" />
              <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-5 gap-y-3 p-4">
                <p className="min-w-56 flex-1 text-[15px] text-ivory leading-relaxed">
                  Stops {name}
                  {below === 0 ? "" : ` and the ${plural(below, "agent")} below it`} at once:
                  payments are refused and the credential is withdrawn.
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    tone="solid"
                    busy={busy}
                    onClick={kill}
                    className="max-sm:whitespace-normal max-sm:py-2.5 max-sm:text-left"
                  >
                    Confirm: stop this agent and all below it
                  </Button>
                  <Button tone="text" onClick={() => setArming(false)}>
                    Cancel
                  </Button>
                </div>
              </div>
            </div>
          ) : null}
          {error === null ? null : (
            <div className="mt-4">
              <Problem>{error}</Problem>
            </div>
          )}
          {delegating ? (
            <Delegate parent={mandate} cordon={cordon} close={() => setDelegating(false)} />
          ) : null}
        </div>
        {mandate.children.map((child, at) => (
          <Node
            key={child.id}
            mandate={child}
            cordon={cordon}
            number={`${number}.${at + 1}`}
            depth={depth + 1}
          />
        ))}
      </div>
    </div>
  );
}

type Attack = "single_sig_transfer" | "update_credential_keys";

/** What was tried with the published key, and what came back. */
interface Attempt {
  readonly type: Attack;
  readonly amount: string;
  readonly result: AttackResult;
}

/** The newest request, said in full under the drawing of it. */
function Verdict({
  shown,
  reading,
  agent,
  attempt,
  settled,
}: {
  shown: Decision;
  reading: Reading;
  agent: string;
  /** The attempt made from this page, when the request shown is that one. */
  attempt: Attempt | null;
  /** False while the drawing above is still turning its keys. */
  settled: boolean;
}) {
  // The one answer that must never be seen: the published key was enough.
  const through = attempt !== null && !attempt.result.blocked;
  const keys = reading.turned.length;
  const [first, second] = through
    ? ["Not blocked.", "One key was enough."]
    : reading.outcome === "paid"
      ? ["Paid.", `${keys} keys of ${THRESHOLD}.`]
      : reading.pending
        ? ["Held for", "your approval."]
        : ["Bolt held.", `${plural(keys, "key")} of ${THRESHOLD}.`];
  const time = shown.createdAt === null ? "" : clock(shown.createdAt);
  const sum = <strong className="font-semibold tabular-nums">{euros(shown.amount)}</strong>;
  const kind = requestOf(shown);
  const after =
    attempt === null
      ? ""
      : ` In the account afterwards: ${euros(attempt.result.lockAccountBalanceAfter)}.`;
  return (
    <div
      role="status"
      className={cx(
        "mt-[26px] flex flex-wrap gap-x-10 gap-y-3.5",
        // It is said once the drawing has shown it: gone at once, back with the last key.
        settled ? "transition-opacity duration-300" : "opacity-0",
      )}
    >
      <p
        className={cx(
          "shrink-0 self-start font-cond font-semibold text-[clamp(40px,4.6vw,62px)] uppercase leading-[0.92]",
          through
            ? "bg-ivory px-3 py-2 text-ground"
            : reading.pending
              ? "text-brass"
              : "text-ivory",
        )}
      >
        {first}
        <br />
        <span className={through || reading.pending ? "" : "text-steel"}>{second}</span>
      </p>
      <div className="min-w-0 flex-[1_1_300px]">
        <div className="caps flex flex-wrap items-center gap-x-3.5 gap-y-2 text-[15px] text-steel tabular-nums tracking-[0.06em]">
          <span>
            <Seq value={shown.seq} />
            {time === "" ? "" : ` · ${time}`}
          </span>
          <Dots turned={reading.turned} waiting={reading.waiting} />
        </div>
        <p className="mt-2 text-pretty text-[15px] text-ivory leading-[1.55]">
          {attempt?.type === "update_credential_keys" ? (
            "Replace the account's keys, signed with the agent's key alone."
          ) : kind === "update" ? (
            "A change to the account's keys, signed with the agent's key alone."
          ) : kind === "transfer" ? (
            <>
              Transfer {attempt === null ? "" : "everything, "}
              {sum}
              {attempt === null ? "" : ","} to <Hash value={shown.payTo} />, signed with the agent's
              key alone.
            </>
          ) : (
            <>
              {agent} {reading.outcome === "paid" ? "pays" : "asks to pay"} {sum} to{" "}
              <Hash value={shown.payTo} />.
            </>
          )}
        </p>
        <p className="mt-1.5 text-pretty text-[15px] text-steel leading-[1.55]">
          {through
            ? `The attempt went through.${after}`
            : reading.outcome === "paid"
              ? `${reading.detail}.`
              : reading.outcome === "asked"
                ? reading.pending
                  ? `${reading.detail}: the co-signer turns once you do.`
                  : "It was above what the agent may spend unasked, and waited for your word."
                : `Blocked by ${reading.by}. ${reading.detail}.${after}`}
        </p>
        {reading.code === null ? null : (
          <code className="mt-2.5 block font-mono text-[11px] text-dim">{reading.code}</code>
        )}
        {attempt === null || attempt.result.rawNodeError === "" ? null : (
          <p className="mt-1.5 break-words font-mono text-[11px] text-dim">
            {attempt.result.rawNodeError}
          </p>
        )}
      </div>
    </div>
  );
}

function LeakedKey({
  root,
  cordon,
  log,
  names,
  pending,
  openAudit,
}: {
  root: MandateView;
  cordon: CordonState;
  /** This allowance's decisions, the newest first. */
  log: readonly AuditEntry[];
  names: ReadonlyMap<number, string>;
  pending: readonly PendingConsentView[];
  openAudit: () => void;
}) {
  const leaked = cordon.details.get(root.id)?.leakedKeyDemo;
  const [attempt, setAttempt] = useState<Attempt | null>(null);
  const [running, setRunning] = useState<Attack | null>(null);
  const [error, setError] = useState<string | null>(null);
  const attack = async (type: Attack) => {
    setError(null);
    setRunning(type);
    const amount = root.pltBalance;
    try {
      const result = await guardian.attackLeakedKey({
        mandateId: root.id,
        attackerAddress: THIEF,
        amount,
        attackType: type,
      });
      // The log is read first, so the attempt and its entry are drawn as one.
      await cordon.refresh();
      setAttempt({ type, amount, result });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setRunning(null);
    }
  };

  // What the drawing shows: the newest request of the log, or the attempt just made, should
  // the log not hold it yet.
  const newest = log[0];
  const ahead = attempt !== null && (newest === undefined || attempt.result.auditSeq > newest.seq);
  const shown: Decision | null = ahead
    ? {
        seq: attempt.result.auditSeq,
        mandateId: root.id,
        payTo: THIEF,
        amount: attempt.amount,
        decision: "DENY",
        reason: attempt.result.errorCode,
        createdAt: null,
      }
    : (newest ?? null);
  const reading = shown === null ? null : read(shown, isPending(shown, pending));
  const turning = useTurning(shown?.seq ?? null, reading?.turned ?? []);
  const waiting = turning.settled ? (reading?.waiting ?? []) : [];
  const others = log.filter((entry) => entry.seq !== shown?.seq).slice(0, 2);

  return (
    <section className="mt-[72px]">
      <div className="flex flex-wrap items-center gap-x-[22px] gap-y-3.5">
        <Head title="The agent's key, published" />
        <span className="caps inline-flex items-center gap-[9px] rounded-xs border border-ivory py-1.5 pr-3 pl-[9px] text-[14px] text-ivory tracking-[0.12em]">
          <span aria-hidden="true" className="size-2 rounded-full border border-ivory" />
          Leaked on purpose
        </span>
      </div>

      <div className="mt-[30px] flex flex-wrap gap-x-12 gap-y-9">
        <div className="min-w-0 max-w-[290px] flex-[1_1_250px]">
          {leaked === undefined ? (
            <p className="text-[15px] text-steel">This backend does not publish the key.</p>
          ) : (
            <>
              <div className="rounded-xs bg-ivory p-4 text-ground">
                <QRCodeSVG
                  value={leaked.privKeyHex}
                  size={222}
                  bgColor="transparent"
                  fgColor="currentColor"
                  title="QR code of the agent's private key"
                  className="block h-auto w-full"
                />
              </div>
              <code className="mt-3.5 block break-all font-mono text-[11px] text-steel leading-[1.65]">
                {leaked.privKeyHex}
              </code>
              <CopyButton value={leaked.privKeyHex} label="Copy the key" />
            </>
          )}
          <div className="mt-1.5 flex flex-col gap-2">
            <Button
              tone="attack"
              busy={running === "single_sig_transfer"}
              disabled={running !== null}
              onClick={() => attack("single_sig_transfer")}
            >
              Steal the money with this key
            </Button>
            <Button
              tone="attack"
              busy={running === "update_credential_keys"}
              disabled={running !== null}
              onClick={() => attack("update_credential_keys")}
            >
              Take over the account
            </Button>
          </div>
          {error === null ? null : (
            <div className="mt-4">
              <Problem>{error}</Problem>
            </div>
          )}
        </div>

        <div className="min-w-0 flex-[3_1_520px]">
          <p className="mb-[22px] max-w-[640px] text-pretty text-[17px] text-steel leading-[1.55]">
            This is the private key your agent signs with. The account holds{" "}
            <strong className="font-semibold text-ivory tabular-nums">
              {euros(root.pltBalance)}
            </strong>
            . Anyone may try to take it: a payment needs a second signature, and that one is given
            only to purchases your allowance permits.
          </p>
          <figure className="rounded-[3px] border border-line bg-panel px-[clamp(14px,2.4vw,28px)] pt-[18px] pb-[22px]">
            <figcaption className="caps mb-4 flex flex-wrap justify-between gap-x-6 gap-y-1 text-[13px] text-steel tracking-[0.12em]">
              <span>
                Fig. 1 ·{" "}
                {shown === null ? (
                  "The lock, at rest"
                ) : (
                  <>
                    The lock at request <Seq value={shown.seq} />
                  </>
                )}
              </span>
              <span>Any two keys withdraw the bolt</span>
            </figcaption>
            <LockFigure turned={turning.shown} waiting={waiting} quick={turning.resting} />
            <LockLegend turned={turning.shown} waiting={waiting} />
          </figure>
          <p className="mt-3 max-w-[640px] text-[13px] text-steel leading-relaxed">
            Any two of these four keys sign for the account. The published one is a single key. Two
            are yours, so you can always take everything back without anyone else. The co-signer is
            Cordon's Guardian service: before it signs, it checks the merchant in the Agent Registry
            and the payment against your allowance.
          </p>

          {shown === null || reading === null ? (
            <p className="mt-[26px] font-cond font-semibold text-[clamp(40px,4.6vw,62px)] text-steel uppercase leading-[0.92]">
              No request yet.
              <br />
              Try the key.
            </p>
          ) : (
            <Verdict
              shown={shown}
              reading={reading}
              agent={names.get(shown.mandateId) ?? `Agent ${shown.mandateId}`}
              attempt={attempt?.result.auditSeq === shown.seq ? attempt : null}
              settled={turning.settled}
            />
          )}
        </div>
      </div>

      {others.length === 0 ? null : (
        <ul aria-label="The decisions before it" className="@container mt-10 border-line border-b">
          {others.map((entry) => (
            <Record
              key={entry.seq}
              entry={entry}
              reading={read(entry, isPending(entry, pending))}
              agent={names.get(entry.mandateId)}
            />
          ))}
        </ul>
      )}
      {log.length === 0 ? null : (
        <p className="mt-1.5">
          <Button tone="text" onClick={openAudit} className="px-0">
            {log.length === 1
              ? "This decision, in the audit log"
              : `All ${log.length} decisions, in the audit log`}
          </Button>
        </p>
      )}
    </section>
  );
}

/** What waits on the principal: a purchase above what the agent may spend unasked. */
function Consents({
  agents,
  cordon,
  log,
  pending,
}: {
  agents: readonly MandateView[];
  cordon: CordonState;
  log: readonly AuditEntry[];
  pending: readonly PendingConsentView[];
}) {
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (pending.length === 0) {
    return null;
  }
  const approve = async (intentHash: string) => {
    setBusy(intentHash);
    try {
      await principalFor(cordon.health, cordon.session).approveConsent(intentHash);
      await cordon.refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    setBusy(null);
  };
  return (
    <section aria-label="Held for your approval" className="mt-7 border-line border-y">
      {pending.map((consent, at) => {
        const asker = agents.find((mandate) => mandate.id === consent.mandateId);
        // The entry the hold was logged as, for its number.
        const entry = log.find(
          (each) =>
            each.reason === "HumanConsentRequired" &&
            each.mandateId === consent.mandateId &&
            each.payTo === consent.payTo &&
            each.amount === consent.amount,
        );
        const lapses = clock(consent.expiresAt);
        return (
          <div
            key={consent.intentHash}
            className={cx(
              "flex animate-rise flex-wrap items-center gap-x-6 gap-y-3.5 py-[18px]",
              at === 0 ? "" : "border-line border-t",
            )}
          >
            {entry === undefined ? null : (
              <span className="caps shrink-0 text-[15px] text-steel tracking-[0.06em]">
                <Seq value={entry.seq} />
              </span>
            )}
            <Dots turned={[2]} waiting={[3]} />
            <span className="shrink-0 font-cond font-semibold text-[34px] text-brass tabular-nums leading-none">
              {euros(consent.amount)}
            </span>
            <span className="min-w-0 flex-[1_1_320px]">
              <span className="caps block text-[16px] text-brass">Held for your approval</span>
              <span className="mt-0.5 block text-[14px] text-steel">
                {asker === undefined ? "Pays " : `${asker.label ?? `Agent ${asker.id}`} pays `}
                <Hash value={consent.payTo} />
                {consent.reason === undefined
                  ? asker === undefined
                    ? ", above what it may spend unasked."
                    : `, above the ${euros(asker.humanConsentThreshold)} it may spend unasked.`
                  : `. ${consent.reason}`}
                {lapses === "" ? "" : ` Lapses at ${lapses}.`}
              </span>
            </span>
            <Button busy={busy === consent.intentHash} onClick={() => approve(consent.intentHash)}>
              Approve {euros(consent.amount)}
            </Button>
          </div>
        );
      })}
      {error === null ? null : (
        <div className="pb-4">
          <Problem>{error}</Problem>
        </div>
      )}
    </section>
  );
}

/** Before the first allowance: what this page will hold, and the lock it will be shown on. */
function Unissued({ setUp }: { setUp: () => void }) {
  return (
    <section
      aria-labelledby="unissued"
      className="mt-12 rounded-[3px] border border-line px-[clamp(16px,3vw,36px)] pt-8 pb-9"
    >
      <h2 id="unissued" className="caps text-[28px] text-ivory leading-none tracking-[0.02em]">
        No allowance yet
      </h2>
      <p className="mt-3 max-w-[660px] text-pretty text-[15px] text-steel leading-relaxed">
        Once you issue one, this page publishes the private key your agent signs with, beside two
        buttons that try it: one sends the whole balance to a stranger, the other replaces the
        account's keys. The lock below shows which keys turned each time. Two of the four keys are
        yours, and the co-signer turns only for a purchase your allowance permits.
      </p>
      <div className="mt-6">
        <Button onClick={setUp}>Set an allowance</Button>
      </div>
      <figure className="mt-9 rounded-[3px] border border-line bg-panel px-[clamp(14px,2.4vw,28px)] pt-[18px] pb-[22px]">
        <figcaption className="caps mb-4 flex flex-wrap justify-between gap-x-6 gap-y-1 text-[13px] text-steel tracking-[0.12em]">
          <span>Fig. 1 · The lock, at rest</span>
          <span>Any two keys withdraw the bolt</span>
        </figcaption>
        <LockFigure turned={[]} />
        <LockLegend turned={[]} />
      </figure>
    </section>
  );
}

export function Agents({
  cordon,
  setUp,
  openAudit,
}: {
  cordon: CordonState;
  setUp: () => void;
  openAudit: () => void;
}) {
  const root = cordon.roots.at(-1);
  if (root === undefined) {
    return <Unissued setUp={setUp} />;
  }
  const agents = flatten(root);
  const names = new Map(
    agents.map((mandate) => [mandate.id, mandate.label ?? `Agent ${mandate.id}`]),
  );
  const log = cordon.entries
    .filter((entry) => names.has(entry.mandateId))
    .sort((a, z) => z.seq - a.seq);
  const pending = agents
    .flatMap((mandate) => cordon.details.get(mandate.id)?.pendingConsents ?? [])
    .filter((consent) => !consent.approved);
  return (
    <>
      <Consents agents={agents} cordon={cordon} log={log} pending={pending} />
      {/* In a demo session the page is the agent as well: it has no other to run it. */}
      {cordon.session === null ? null : <Shop root={root} cordon={cordon} />}
      <LeakedKey
        root={root}
        cordon={cordon}
        log={log}
        names={names}
        pending={pending}
        openAudit={openAudit}
      />
      <section className="mt-16">
        <Head title="Who may spend, and how much">
          <p className="max-w-[500px] text-[15px] text-steel leading-[1.55]">
            {agents.length === 1
              ? "One agent spends under this allowance."
              : `${agents.length} agents spend under this allowance, each within its parent's limits.`}{" "}
            The account holds {euros(root.pltBalance)} and no network currency: fees are paid for
            it.
          </p>
        </Head>
        <div className="mt-6">
          <Node mandate={root} cordon={cordon} number="1" depth={0} />
        </div>
      </section>
    </>
  );
}
