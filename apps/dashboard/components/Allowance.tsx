"use client";

import { SCOPE } from "@cordon/sdk/browser";
import { QRCodeSVG } from "qrcode.react";
import { useEffect, useState } from "react";
import { type CordonState, guardian, principalFor, toUnits } from "@/lib/cordon";
import { Button, Card, Field, inputClass, Pill } from "./ui";

const CATEGORIES = [
  { bit: SCOPE.data, label: "Data and APIs" },
  { bit: SCOPE.regulatedGoods, label: "Age-restricted goods" },
  { bit: SCOPE.compute, label: "Compute" },
] as const;

const FACTS = { age18: "Over 18", eu: "EU resident", notSanctioned: "Not sanctioned" } as const;

interface Session {
  readonly sessionId: string;
  readonly qrPayload: string;
  readonly verified: Readonly<Record<string, boolean>> | null;
}

export function Allowance({ cordon, onIssued }: { cordon: CordonState; onIssued: () => void }) {
  const [session, setSession] = useState<Session | null>(null);
  const [limits, setLimits] = useState({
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

  // The identity check happens in the ID app; here its result is waited for.
  useEffect(() => {
    if (session === null || session.verified !== null) {
      return;
    }
    const timer = setInterval(async () => {
      const status = await guardian.vaSession(session.sessionId).catch(() => null);
      if (status?.status === "verified") {
        setSession({ ...session, verified: status.verifiedAttributes ?? {} });
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [session]);

  const verify = async () => {
    setError(null);
    try {
      const started = await guardian.createVaSession("", ["age18", "eu", "notSanctioned"]);
      setSession({ sessionId: started.sessionId, qrPayload: started.qrPayload, verified: null });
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
      });
      await cordon.refresh();
      onIssued();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const number = (key: keyof typeof limits, label: string, hint?: string) => (
    <Field label={label} {...(hint === undefined ? {} : { hint })}>
      <input
        type="number"
        min={0}
        className={inputClass}
        value={limits[key]}
        onChange={(e) => setLimits({ ...limits, [key]: Number(e.target.value) })}
      />
    </Field>
  );

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Card title="1. Confirm who you are">
        <p className="mb-4 text-sm text-stone-600">
          Scan once with the Concordium ID app. Your agent can then prove you are an adult in the EU
          to a shop that has to ask, without the shop learning anything else about you.
        </p>
        {session === null ? (
          <Button onClick={verify}>Start verification</Button>
        ) : (
          <div className="flex items-center gap-6">
            <QRCodeSVG value={session.qrPayload} size={140} />
            <div className="space-y-2">
              {session.verified === null ? (
                <Pill tone="wait">Waiting for the ID app…</Pill>
              ) : (
                (Object.keys(FACTS) as (keyof typeof FACTS)[])
                  .filter((fact) => session.verified?.[fact])
                  .map((fact) => (
                    <div key={fact}>
                      <Pill tone="good">✓ {FACTS[fact]}</Pill>
                    </div>
                  ))
              )}
            </div>
          </div>
        )}
      </Card>

      <Card title="2. Set the allowance">
        <div className="grid grid-cols-2 gap-4">
          {number("total", "Total budget, €")}
          {number("days", "Valid for, days")}
          {number("perPurchase", "Most per purchase, €")}
          {number("daily", "Most per day, €")}
          {number("askAbove", "Ask me above, €", "Smaller purchases go through without you.")}
        </div>
        <div className="mt-4 space-y-2 text-sm">
          <div className="font-medium text-stone-700">The agent may buy</div>
          {CATEGORIES.map(({ bit, label }) => (
            <label key={bit} className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={(scope & bit) !== 0}
                onChange={() => setScope(scope ^ bit)}
              />
              {label}
            </label>
          ))}
          <label className="flex items-center gap-2 pt-2">
            <input
              type="checkbox"
              checked={verifiedOnly}
              onChange={() => setVerifiedOnly(!verifiedOnly)}
            />
            Only from verified merchants
          </label>
        </div>
        <div className="mt-6 flex items-center gap-4">
          <Button onClick={issue} disabled={busy || session?.verified == null}>
            {busy ? "Issuing…" : "Approve and issue"}
          </Button>
          {session?.verified == null ? (
            <span className="text-xs text-stone-500">Confirm who you are first.</span>
          ) : null}
        </div>
        {error === null ? null : <p className="mt-3 text-sm text-red-700">{error}</p>}
      </Card>
    </div>
  );
}
