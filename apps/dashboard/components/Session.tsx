"use client";

import { CordonApiError } from "@cordon/sdk/browser";
import { useState } from "react";
import { type CordonState, guardian } from "@/lib/cordon";
import { clock } from "@/lib/format";
import { setSession } from "@/lib/session";
import { Button, Lamp, Problem, Seq } from "./ui";

/** What the Guardian said, where it said it in words; else the failure as it is. */
function said(error: unknown): string {
  const body = error instanceof CordonApiError ? (error.body as { error?: unknown } | null) : null;
  return typeof body?.error === "string"
    ? body.error
    : error instanceof Error
      ? error.message
      : String(error);
}

/**
 * The way in for a visitor with no wallet: a demo session, which is an agent with a small
 * budget out of the demo's allowance. Shown only where the Guardian opens them.
 */
export function SessionBar({ cordon, onStarted }: { cordon: CordonState; onStarted: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { session } = cordon;
  if (session === null && cordon.health?.demoSessions !== true) {
    return null;
  }

  const start = async () => {
    setBusy(true);
    setError(null);
    try {
      setSession(await guardian.demoSessionStart());
      onStarted();
    } catch (e) {
      setError(said(e));
    } finally {
      setBusy(false);
    }
  };

  const mandate = cordon.roots.find((root) => root.id === session?.mandateId);
  const over =
    session !== null &&
    (mandate?.effectiveRevoked === true || Date.parse(session.expiresAt) <= Date.now());

  return (
    <section aria-label="Demo session" className="wrap mt-9">
      <div className="flex flex-wrap items-center gap-x-8 gap-y-4 rounded-[3px] border border-brass px-5 py-4 sm:px-6">
        {session === null ? (
          <>
            <div className="min-w-0 flex-[1_1_420px]">
              <p className="caps text-[20px] text-ivory tracking-[0.04em]">
                No wallet? Take a demo session
              </p>
              <p className="mt-1 max-w-[720px] text-pretty text-[14px] text-steel leading-relaxed">
                You get an agent of your own with a small budget out of this allowance, on
                Concordium testnet, for an hour. Send it shopping, approve what it asks you, try its
                leaked key, stop it. Opening one writes three transactions, so allow it a quarter of
                a minute.
              </p>
            </div>
            <Button busy={busy} onClick={start}>
              {busy ? "Opening…" : "Start a demo session"}
            </Button>
          </>
        ) : (
          <>
            <div className="min-w-0 flex-[1_1_420px]">
              <p className="caps flex items-center gap-[9px] text-[15px] text-ivory tracking-[0.1em]">
                <Lamp state={over ? "off" : "yours"} />
                {over ? "Demo session, over" : "Demo session"}
              </p>
              <p className="mt-1 max-w-[720px] text-pretty text-[14px] text-steel leading-relaxed">
                This page shows your agent only, mandate <Seq value={session.mandateId} />
                {over ? ". " : `, until ${clock(session.expiresAt)}. `}
                The Guardian signs as its principal for this browser; what the agent does not spend
                goes back to the demo's allowance.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
              {over ? (
                <Button busy={busy} onClick={start}>
                  {busy ? "Opening…" : "Start another"}
                </Button>
              ) : null}
              <Button tone="text" disabled={busy} onClick={() => setSession(null)}>
                Leave the session
              </Button>
            </div>
          </>
        )}
        {error === null ? null : (
          <div className="basis-full">
            <Problem>{error}</Problem>
          </div>
        )}
      </div>
    </section>
  );
}
