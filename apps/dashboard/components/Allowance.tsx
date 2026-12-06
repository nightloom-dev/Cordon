"use client";

import { SCOPE } from "@cordon/sdk/browser";
import {
  ArrowRight,
  BadgeCheck,
  Ban,
  Check,
  Cpu,
  Database,
  LoaderCircle,
  ScanFace,
  Wine,
} from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { useEffect, useState } from "react";
import { type CordonState, euros, guardian, principalFor, toUnits } from "@/lib/cordon";
import { CATEGORIES, day, scopeLabels, validThru } from "@/lib/format";
import { principalAccount } from "@/lib/wallet";
import { Button, Card, cx, Field, Input, Logo, Problem, Switch } from "./ui";

const ICONS = { [SCOPE.data]: Database, [SCOPE.regulatedGoods]: Wine, [SCOPE.compute]: Cpu };

const FACTS = { age18: "Over 18", eu: "EU resident", notSanctioned: "Not sanctioned" } as const;

interface Session {
  readonly sessionId: string;
  readonly qrPayload: string;
  readonly verified: Readonly<Record<string, boolean>> | null;
  // The VAA transaction that anchors the check: the mandate points at it.
  readonly vaaTxHash: string | null;
}

interface Limits {
  readonly total: number;
  readonly perPurchase: number;
  readonly daily: number;
  readonly askAbove: number;
  readonly days: number;
}

const money = (amount: number) => euros(toUnits(amount));

/** The allowance as the thing it is like: a card with a limit, in the brand's red. */
function AllowanceCard({ limits, until }: { limits: Limits; until: number | null }) {
  const terms = [
    ["Per purchase", money(limits.perPurchase)],
    ["Per day", money(limits.daily)],
    ["Ask above", money(limits.askAbove)],
    ["Valid thru", until === null ? "··/··" : validThru(until)],
  ] as const;
  return (
    <div className="relative isolate flex aspect-[1.586] flex-col overflow-hidden rounded-[26px] bg-linear-to-br from-red-600 via-red-700 to-red-950 p-6 text-white shadow-[inset_0_1px_0_rgb(255_255_255/0.3),inset_0_0_0_1px_rgb(255_255_255/0.08),0_40px_70px_-30px_rgb(231_0_11/0.8)]">
      <div
        aria-hidden="true"
        className="-z-10 absolute inset-0 bg-[radial-gradient(120%_90%_at_0%_0%,rgb(255_255_255/0.2),transparent_55%)]"
      />
      {/* A darker panel on the diagonal, as cards have: one clean edge and nothing cut off. */}
      <div
        aria-hidden="true"
        className="-z-10 absolute inset-0 bg-[linear-gradient(118deg,transparent_58%,rgb(0_0_0/0.16)_58%,rgb(0_0_0/0.3))]"
      />
      <div aria-hidden="true" className="tape-light absolute inset-x-0 bottom-0 h-1.5 opacity-30" />

      <div className="flex items-center justify-between">
        <span className="flex items-center gap-2 font-semibold text-sm tracking-tight">
          <span aria-hidden="true">
            <Logo tone="white" size={22} />
          </span>
          Cordon
        </span>
        <span className="font-semibold text-[10px] text-white/80 uppercase tracking-[0.22em]">
          Allowance
        </span>
      </div>

      <div className="mt-auto">
        <div className="font-medium text-[10px] text-white/75 uppercase tracking-[0.18em]">
          Total budget
        </div>
        <div className="mt-1 font-semibold text-[40px] tabular-nums leading-none tracking-[-0.03em] sm:text-[44px]">
          {money(limits.total)}
        </div>
      </div>

      <dl className="mt-5 grid grid-cols-4 gap-2">
        {terms.map(([label, value]) => (
          <div key={label}>
            <dt className="font-medium text-[9px] text-white/75 uppercase tracking-[0.12em]">
              {label}
            </dt>
            <dd className="mt-0.5 font-medium text-[13px] tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** The same terms in sentences: what the agent may do, and what nothing lets it do. */
function Terms({
  limits,
  scope,
  verifiedOnly,
  until,
}: {
  limits: Limits;
  scope: number;
  verifiedOnly: boolean;
  until: number | null;
}) {
  const buys = scopeLabels(scope);
  const may = [
    `Spend up to ${money(limits.perPurchase)} at a time, ${money(limits.daily)} a day, ${money(limits.total)} in all`,
    buys.length === 0 ? "Buy nothing yet: pick what it may buy" : `Buy: ${buys.join(", ")}`,
    verifiedOnly ? "Pay only merchants verified on Concordium" : "Pay any merchant",
    limits.askAbove >= limits.perPurchase
      ? "Buy without asking: no purchase can reach the amount you set"
      : `Buy on its own up to ${money(limits.askAbove)}, and ask you above that`,
    until === null ? "Until the day you choose" : `Until ${day(until, true)}`,
  ];
  const never = [
    "Move the money with its key alone",
    "Change the keys of your account",
    "Hand another agent more than it has itself",
  ];
  return (
    <div className="mt-6 space-y-5 px-1">
      <div>
        <h3 className="font-semibold text-[11px] text-ink-400 uppercase tracking-[0.14em]">
          Your agent may
        </h3>
        <ul className="mt-3 space-y-2.5">
          {may.map((line) => (
            <li key={line} className="flex gap-2.5 text-ink-200 text-sm leading-snug">
              <Check aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-emerald-400" />
              {line}
            </li>
          ))}
        </ul>
      </div>
      <div>
        <h3 className="font-semibold text-[11px] text-ink-400 uppercase tracking-[0.14em]">
          It can never
        </h3>
        <ul className="mt-3 space-y-2.5">
          {never.map((line) => (
            <li key={line} className="flex gap-2.5 text-ink-200 text-sm leading-snug">
              <Ban aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-red-400" />
              {line}
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}

function Identity({
  session,
  start,
}: {
  session: Session | null;
  start: () => Promise<void> | void;
}) {
  const facts = (Object.keys(FACTS) as (keyof typeof FACTS)[]).filter(
    (fact) => session?.verified?.[fact],
  );
  return (
    <div className="flex flex-col gap-6 sm:flex-row sm:items-center">
      <div
        className={cx(
          "relative grid size-[168px] shrink-0 place-items-center rounded-2xl transition",
          session === null ? "border border-white/15 border-dashed bg-ink-950/50" : "bg-white",
        )}
      >
        {session === null ? (
          <ScanFace aria-hidden="true" className="size-12 text-ink-600" strokeWidth={1.25} />
        ) : (
          <QRCodeSVG
            value={session.qrPayload}
            size={144}
            bgColor="#ffffff"
            fgColor="#12090a"
            className={cx("transition", session.verified === null ? "" : "opacity-25")}
          />
        )}
        {session?.verified == null ? null : (
          <span className="absolute grid size-14 animate-pop place-items-center rounded-full bg-emerald-500 text-white shadow-[0_0_0_6px_white]">
            <Check aria-hidden="true" className="size-7" strokeWidth={3} />
          </span>
        )}
      </div>
      <div className="min-w-0">
        <p className="text-ink-300 text-sm leading-relaxed">
          Scan once with the Concordium ID app. Your agent can then prove you are an adult in the EU
          to a shop that has to ask, without the shop learning anything else about you.
        </p>
        <div className="mt-5">
          {session === null ? (
            <Button icon={<ScanFace aria-hidden="true" />} onClick={start}>
              Start verification
            </Button>
          ) : session.verified === null ? (
            <span className="inline-flex items-center gap-2.5 font-medium text-amber-200 text-sm">
              <LoaderCircle aria-hidden="true" className="size-4 animate-spin" />
              Waiting for the ID app…
            </span>
          ) : (
            <ul className="flex flex-wrap gap-2">
              {facts.map((fact, at) => (
                <li
                  key={fact}
                  style={{ animationDelay: `${at * 110}ms` }}
                  className="flex animate-rise items-center gap-1.5 rounded-full border border-emerald-400/25 bg-emerald-400/10 py-1 pr-3 pl-1.5 font-medium text-emerald-200 text-sm"
                >
                  <span className="grid size-5 place-items-center rounded-full bg-emerald-500 text-white">
                    <Check aria-hidden="true" className="size-3" strokeWidth={3.5} />
                  </span>
                  {FACTS[fact]}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

export function Allowance({ cordon, onIssued }: { cordon: CordonState; onIssued: () => void }) {
  const [session, setSession] = useState<Session | null>(null);
  const [limits, setLimits] = useState<Limits>({
    total: 50,
    perPurchase: 20,
    daily: 50,
    askAbove: 15,
    days: 7,
  });
  const [scope, setScope] = useState<number>(SCOPE.data | SCOPE.regulatedGoods);
  const [verifiedOnly, setVerifiedOnly] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The clock is read in the browser only: the server's day may be another.
  const [now, setNow] = useState<number | null>(null);
  useEffect(() => setNow(Date.now()), []);

  // The identity check happens in the ID app; here its result is waited for.
  useEffect(() => {
    if (session === null || session.verified !== null) {
      return;
    }
    const timer = setInterval(async () => {
      const status = await guardian.vaSession(session.sessionId).catch(() => null);
      if (status?.status === "verified") {
        setSession({
          ...session,
          verified: status.verifiedAttributes ?? {},
          vaaTxHash: status.vaaTxHash ?? null,
        });
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [session]);

  const verify = async () => {
    setError(null);
    try {
      // On the simulated chain an empty principal is the demo's; live, it is the wallet's.
      const principal = cordon.health?.mock === true ? "" : await principalAccount();
      const started = await guardian.createVaSession(principal, ["age18", "eu", "notSanctioned"]);
      setSession({
        sessionId: started.sessionId,
        qrPayload: started.qrPayload,
        verified: null,
        vaaTxHash: null,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const issue = async () => {
    setBusy(true);
    setError(null);
    try {
      await principalFor(cordon.health).createMandate({
        principalAccount: "",
        totalCap: toUnits(limits.total),
        maxPerTx: toUnits(limits.perPurchase),
        dailyLimit: toUnits(limits.daily),
        humanConsentThreshold: toUnits(limits.askAbove),
        expiry: new Date(Date.now() + limits.days * 86_400_000).toISOString(),
        allowedScopeMask: scope,
        maxDepth: 2,
        requireVerifiedMerchant: verifiedOnly,
        label: "Orchestrator",
        ...(session?.vaaTxHash ? { vaaTxHash: session.vaaTxHash } : {}),
      });
      await cordon.refresh();
      onIssued();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const verified = session?.verified != null;
  const missing = !verified
    ? "Confirm who you are first."
    : limits.total <= 0
      ? "Set a budget above zero."
      : scope === 0
        ? "Pick at least one thing the agent may buy."
        : null;
  const until = now === null ? null : now + limits.days * 86_400_000;
  const existing = cordon.roots.at(-1);

  const amount = (key: keyof Limits, label: string, hint?: string) => (
    <Field label={label} {...(hint === undefined ? {} : { hint })}>
      <Input
        type="number"
        inputMode="decimal"
        min={0}
        lead="€"
        value={limits[key]}
        onChange={(e) => setLimits({ ...limits, [key]: Math.max(0, Number(e.target.value)) })}
      />
    </Field>
  );

  return (
    <div className="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_400px]">
      <div className="space-y-6">
        <Card
          eyebrow="Step 1"
          title="Confirm who you are"
          action={
            verified ? (
              <span className="flex items-center gap-1.5 font-medium text-emerald-300 text-xs">
                <BadgeCheck aria-hidden="true" className="size-4" />
                Verified
              </span>
            ) : null
          }
        >
          <Identity session={session} start={verify} />
        </Card>

        <Card eyebrow="Step 2" title="Set the allowance">
          <div className="grid gap-x-4 gap-y-5 sm:grid-cols-2">
            {amount("total", "Total budget")}
            <Field label="Valid for">
              <Input
                type="number"
                inputMode="numeric"
                min={1}
                trail="days"
                value={limits.days}
                onChange={(e) =>
                  setLimits({ ...limits, days: Math.max(1, Math.round(Number(e.target.value))) })
                }
              />
            </Field>
            {amount("perPurchase", "Most per purchase")}
            {amount("daily", "Most per day")}
            <div className="sm:col-span-2">
              {amount("askAbove", "Ask me above", "Smaller purchases go through without you.")}
            </div>
          </div>

          <fieldset className="mt-7">
            <legend className="font-medium text-[13px] text-ink-300">The agent may buy</legend>
            <div className="mt-2.5 grid gap-3 sm:grid-cols-3">
              {CATEGORIES.map(({ bit, label, note }) => {
                const Icon = ICONS[bit];
                return (
                  <label key={bit} className="relative cursor-pointer">
                    <input
                      type="checkbox"
                      className="peer sr-only"
                      checked={(scope & bit) !== 0}
                      onChange={() => setScope(scope ^ bit)}
                    />
                    <span className="flex h-full flex-col rounded-2xl border border-white/[0.08] bg-ink-950/50 p-4 transition hover:border-white/20 peer-checked:border-red-500/60 peer-checked:bg-red-500/[0.09] peer-focus-visible:outline-2 peer-focus-visible:outline-red-400 peer-focus-visible:outline-offset-2 peer-checked:[&>svg]:text-red-400">
                      <Icon aria-hidden="true" className="size-5 text-ink-400 transition" />
                      <span className="mt-3 font-medium text-ink-100 text-sm">{label}</span>
                      <span className="mt-0.5 text-ink-400 text-xs">{note}</span>
                    </span>
                    <span
                      aria-hidden="true"
                      className="absolute top-3.5 right-3.5 grid size-5 scale-50 place-items-center rounded-full bg-red-600 text-white opacity-0 transition peer-checked:scale-100 peer-checked:opacity-100"
                    >
                      <Check className="size-3" strokeWidth={3.5} />
                    </span>
                  </label>
                );
              })}
            </div>
          </fieldset>

          <div className="mt-3">
            <Switch
              checked={verifiedOnly}
              onChange={() => setVerifiedOnly(!verifiedOnly)}
              label="Only from verified merchants"
              note="Those holding a Verified by Concordium badge"
              icon={<BadgeCheck aria-hidden="true" className="size-5 shrink-0 text-ink-400" />}
            />
          </div>

          <div className="mt-7 flex flex-wrap items-center gap-x-5 gap-y-3">
            <Button
              size="lg"
              onClick={issue}
              busy={busy}
              disabled={missing !== null}
              className="max-sm:w-full"
            >
              {busy ? "Issuing…" : "Approve and issue"}
              {busy ? null : <ArrowRight aria-hidden="true" />}
            </Button>
            {missing === null ? null : <span className="text-ink-400 text-sm">{missing}</span>}
          </div>
          {error === null ? null : (
            <div className="mt-4">
              <Problem>{error}</Problem>
            </div>
          )}
        </Card>
      </div>

      <aside className="lg:sticky lg:top-24">
        <AllowanceCard limits={limits} until={until} />
        <Terms limits={limits} scope={scope} verifiedOnly={verifiedOnly} until={until} />
        {existing === undefined ? null : (
          <p className="mt-6 rounded-2xl border border-white/[0.07] bg-white/[0.03] p-4 text-ink-400 text-xs leading-relaxed">
            You already have an allowance of{" "}
            <span className="text-ink-200">{euros(existing.totalCap)}</span>
            {existing.effectiveRevoked ? ", stopped" : ""}. Issuing another opens a new one, and
            this page then shows the newest.
          </p>
        )}
      </aside>
    </div>
  );
}
