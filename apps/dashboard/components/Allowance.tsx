"use client";

import { type MandateView, SCOPE } from "@cordon/sdk/browser";
import { QRCodeSVG } from "qrcode.react";
import { type ReactNode, useEffect, useState } from "react";
import { type CordonState, euros, guardian, principalFor, toUnits } from "@/lib/cordon";
import { CATEGORIES, day, scopeLabels } from "@/lib/format";
import { principalAccount } from "@/lib/wallet";
import { Plate } from "./lock";
import { Button, cx, Field, Input, Lamp, Logo, Problem, Switch, Tag } from "./ui";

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

/** The allowance as the plate a machine carries: what it is rated for, and until when. */
function Rating({ limits, until }: { limits: Limits; until: number | null }) {
  const terms = [
    ["Per purchase", money(limits.perPurchase)],
    ["Per day", money(limits.daily)],
    ["Ask above", money(limits.askAbove)],
    ["Valid until", until === null ? "··" : day(until)],
  ] as const;
  return (
    <Plate className="px-[30px] pt-7 pb-4">
      <div className="flex items-center justify-between gap-4">
        <span className="caps flex items-center gap-2.5 font-bold text-[17px] text-ivory tracking-[0.14em]">
          <span aria-hidden="true">
            <Logo size={20} />
          </span>
          Cordon
        </span>
        <span className="caps text-[12px] text-steel tracking-[0.12em]">Allowance</span>
      </div>

      <div className="mt-7">
        <div className="caps text-[12px] text-steel tracking-[0.12em]">Total budget</div>
        <div className="mt-1 font-cond font-semibold text-[64px] text-ivory tabular-nums leading-none">
          {money(limits.total)}
        </div>
      </div>

      <dl className="mt-6 grid grid-cols-2">
        {terms.map(([label, value], at) => (
          <div
            key={label}
            className={cx("border-rule border-t py-3", at % 2 === 0 ? "pr-4" : "border-l pl-4")}
          >
            <dt className="caps text-[12px] text-steel tracking-[0.12em]">{label}</dt>
            <dd className="font-cond font-semibold text-[26px] text-ivory tabular-nums leading-[1.15]">
              {value}
            </dd>
          </div>
        ))}
      </dl>
    </Plate>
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
  const heading = "caps text-[13px] text-steel tracking-[0.12em]";
  const line = "flex gap-3 text-[15px] text-ivory leading-snug";
  return (
    <div className="mt-8 space-y-7">
      <div>
        <h3 className={heading}>Your agent may</h3>
        <ul className="mt-3 space-y-2.5">
          {may.map((each) => (
            <li key={each} className={line}>
              <span aria-hidden="true" className="mt-[0.42em] size-[7px] shrink-0 bg-ivory" />
              {each}
            </li>
          ))}
        </ul>
      </div>
      <div>
        <h3 className={heading}>It can never</h3>
        <ul className="mt-3 space-y-2.5">
          {never.map((each) => (
            <li key={each} className={line}>
              {/* Hatched, as what is guarded is everywhere on the page. */}
              <span
                aria-hidden="true"
                className="hatch mt-[0.28em] size-[11px] shrink-0 border border-ivory text-ivory"
              />
              {each}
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
  mock,
}: {
  session: Session | null;
  start: () => Promise<void> | void;
  /** True on the demo backend, where no ID app is needed. */
  mock: boolean;
}) {
  const facts = (Object.keys(FACTS) as (keyof typeof FACTS)[]).filter(
    (fact) => session?.verified?.[fact],
  );
  const verified = session?.verified != null;
  return (
    <div className="flex flex-col gap-6 sm:flex-row sm:items-center">
      <div
        className={cx(
          "relative grid size-[176px] shrink-0 place-items-center rounded-xs",
          session === null ? "border border-rule border-dashed" : "bg-ivory text-ground",
        )}
      >
        {session === null ? (
          <span className="caps px-5 text-center text-[12px] text-dim leading-normal tracking-[0.1em]">
            The code to scan appears here
          </span>
        ) : (
          <QRCodeSVG
            value={session.qrPayload}
            size={144}
            bgColor="transparent"
            fgColor="currentColor"
            title="QR code for the Concordium ID app"
            className={cx("transition-opacity duration-300", verified ? "opacity-20" : "")}
          />
        )}
        {verified ? (
          <span className="caps absolute animate-rise bg-ground px-3 py-1.5 text-[15px] text-ivory tracking-[0.12em]">
            Verified
          </span>
        ) : null}
      </div>
      <div className="min-w-0">
        <p className="max-w-[520px] text-[15px] text-steel leading-relaxed">
          Scan once with the Concordium ID app. Your agent can then prove you are an adult in the EU
          to a shop that has to ask, without the shop learning anything else about you.
        </p>
        <p className="mt-2 max-w-[520px] text-[13px] text-dim leading-relaxed">
          {mock
            ? "On this demo backend there is nothing to scan: the check completes by itself three seconds after you start it."
            : "You need the Concordium ID app with a testnet identity, and the Concordium Browser Wallet to sign the allowance."}
        </p>
        <div className="mt-5">
          {session === null ? (
            <Button onClick={start}>Start verification</Button>
          ) : session.verified === null ? (
            <span className="caps inline-flex min-h-11 items-center gap-2.5 text-[15px] text-brass">
              <Lamp state="wait" />
              Waiting for the ID app…
            </span>
          ) : (
            <ul className="flex min-h-11 flex-wrap items-center gap-1.5">
              {facts.map((fact, at) => (
                <li
                  key={fact}
                  style={{ animationDelay: `${at * 110}ms` }}
                  className="flex animate-rise"
                >
                  <Tag strong>
                    <Lamp />
                    {FACTS[fact]}
                  </Tag>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </div>
  );
}

/** One of the two things the principal does here, under its number. */
function Step({
  number,
  title,
  state,
  children,
}: {
  number: number;
  title: string;
  /** What is said at the end of its heading, once there is something to say. */
  state?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="border-rule border-t pt-7 pb-11">
      <div className="mb-6 flex flex-wrap items-center gap-x-4 gap-y-2.5">
        <span className="caps shrink-0 rounded-xs border border-brass px-[9px] py-[3px] text-[14px] text-brass">
          Step {number}
        </span>
        <h2 className="caps text-[clamp(26px,3vw,36px)] text-ivory leading-none tracking-[0.01em]">
          {title}
        </h2>
        {state === undefined || state === null ? null : <span className="ml-auto">{state}</span>}
      </div>
      {children}
    </section>
  );
}

/** A demo session's allowance: issued with the session, so shown and not set. */
function Given({ mandate }: { mandate: MandateView }) {
  const whole = (units: string) => Number(units) / 1_000_000;
  const limits: Limits = {
    total: whole(mandate.totalCap),
    perPurchase: whole(mandate.maxPerTx),
    daily: whole(mandate.dailyLimit),
    askAbove: whole(mandate.humanConsentThreshold),
    days: 0,
  };
  const until = Date.parse(mandate.expiry);
  return (
    <div className="mt-12 grid items-start gap-x-14 gap-y-8 lg:grid-cols-[minmax(0,1fr)_400px]">
      <section className="border-rule border-t pt-7 pb-4">
        <h2 className="caps text-[clamp(26px,3vw,36px)] text-ivory leading-none tracking-[0.01em]">
          Issued with your demo session
        </h2>
        <p className="mt-4 max-w-[620px] text-pretty text-[15px] text-steel leading-relaxed">
          In a demo session the allowance is set for you: a share of the demo's own, handed to your
          agent as a sub-mandate. With a Concordium wallet and the ID app you would confirm who you
          are and set these limits yourself; the Guardian enforces them the same way.
        </p>
        <Terms
          limits={limits}
          scope={mandate.allowedScopeMask}
          verifiedOnly={mandate.requireVerifiedMerchant}
          until={until}
        />
      </section>
      <aside className="pb-4 lg:sticky lg:top-24">
        <Rating limits={limits} until={until} />
      </aside>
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
      await principalFor(cordon.health, cordon.session).createMandate({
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
  if (cordon.session !== null && existing !== undefined) {
    return <Given mandate={existing} />;
  }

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
    <div className="mt-12 grid items-start gap-x-14 gap-y-4 lg:grid-cols-[minmax(0,1fr)_400px]">
      <div>
        <Step
          number={1}
          title="Confirm who you are"
          state={
            verified ? (
              <span className="caps flex items-center gap-2 text-[13px] text-ivory tracking-[0.1em]">
                <Lamp />
                Verified
              </span>
            ) : null
          }
        >
          <Identity session={session} start={verify} mock={cordon.health?.mock === true} />
        </Step>

        <Step number={2} title="Set the allowance">
          <div className="grid gap-x-7 gap-y-6 sm:grid-cols-2">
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

          {/* Side by side where the column has room for three, whatever the screen is. */}
          <fieldset className="@container mt-8">
            <legend className="caps text-[13px] text-steel tracking-[0.1em]">
              The agent may buy
            </legend>
            <div className="mt-2 grid @xl:grid-cols-3 gap-2">
              {CATEGORIES.map(({ bit, label, note }) => (
                <label
                  key={bit}
                  className="group flex cursor-pointer gap-3 rounded-xs border border-rule p-3.5 transition-colors hover:border-steel has-[:checked]:border-ivory has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-brass has-[:focus-visible]:outline-offset-2"
                >
                  <input
                    type="checkbox"
                    className="peer sr-only"
                    checked={(scope & bit) !== 0}
                    onChange={() => setScope(scope ^ bit)}
                  />
                  <span
                    aria-hidden="true"
                    className="mt-px grid size-5 shrink-0 place-items-center rounded-xs border border-ivory text-ground transition-colors peer-checked:border-brass peer-checked:bg-brass"
                  >
                    <svg
                      aria-hidden="true"
                      viewBox="0 0 12 12"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="2"
                      className="size-3 opacity-0 group-has-[:checked]:opacity-100"
                    >
                      <path d="M2 6.4 4.8 9 10 3" />
                    </svg>
                  </span>
                  <span className="min-w-0">
                    <span className="block font-semibold text-[15px] text-steel transition-colors group-has-[:checked]:text-ivory">
                      {label}
                    </span>
                    <span className="block text-[13px] text-steel">{note}</span>
                  </span>
                </label>
              ))}
            </div>
          </fieldset>

          <div className="mt-2 rounded-xs border border-rule px-3.5 py-2">
            <Switch
              checked={verifiedOnly}
              onChange={() => setVerifiedOnly(!verifiedOnly)}
              label="Only from verified merchants"
              note="Those holding a Verified by Concordium badge"
            />
          </div>

          <div className="mt-8 flex flex-wrap items-center gap-x-5 gap-y-3">
            <Button
              size="lg"
              onClick={issue}
              busy={busy}
              disabled={missing !== null}
              className="max-sm:w-full"
            >
              {busy ? "Issuing…" : "Approve and issue"}
            </Button>
            {missing === null ? null : <span className="text-[14px] text-steel">{missing}</span>}
          </div>
          {error === null ? null : (
            <div className="mt-4">
              <Problem>{error}</Problem>
            </div>
          )}
        </Step>
      </div>

      <aside className="pb-4 lg:sticky lg:top-24">
        <Rating limits={limits} until={until} />
        <Terms limits={limits} scope={scope} verifiedOnly={verifiedOnly} until={until} />
        {existing === undefined ? null : (
          <p className="mt-7 border-line border-t pt-4 text-[13px] text-steel leading-relaxed">
            You already have an allowance of{" "}
            <span className="text-ivory">{euros(existing.totalCap)}</span>
            {existing.effectiveRevoked ? ", stopped" : ""}. Issuing another opens a new one, and
            this page then shows the newest.
          </p>
        )}
      </aside>
    </div>
  );
}
