/** The dashboard's view of the Guardian: its state, kept fresh by the event stream. */
"use client";

import {
  type AuditAnchor,
  type AuditEntry,
  CordonApiError,
  type CreateMandateParams,
  type DemoSession,
  GuardianClient,
  type GuardianEvent,
  type GuardianHealth,
  type MandateDetails,
  type MandateView,
  randomHex,
  type SubDelegateParams,
} from "@cordon/sdk/browser";
import { useCallback, useEffect, useRef, useState } from "react";
import { currentSession, setSession, useSession } from "./session";
import { walletPrincipal } from "./wallet";

export const guardian = new GuardianClient({
  baseUrl: process.env["NEXT_PUBLIC_GUARDIAN_URL"] ?? "http://localhost:4001",
});

const EXPLORER = process.env["NEXT_PUBLIC_EXPLORER_BASE"] ?? "https://testnet.ccdscan.io";

/** What went wrong, in the words of whoever said it: the Guardian, WalletConnect or the app. */
export function said(error: unknown): string {
  const body = error instanceof CordonApiError ? (error.body as { error?: unknown } | null) : null;
  if (typeof body?.error === "string") {
    return body.error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  // WalletConnect rejects with a plain `{ code, message }`.
  const message = (error as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(error);
}

/** A transaction's page on the explorer. */
export function explorerTx(hash: string): string {
  return `${EXPLORER}/?dcount=1&dentity=transaction&dhash=${hash}`;
}

/** Euros as the token's atomic units: six decimals. */
export function toUnits(euros: number): string {
  return String(Math.round(euros * 1_000_000));
}

export function euros(units: string): string {
  const cents = BigInt(units) / 10_000n;
  return `€${(Number(cents) / 100).toLocaleString("en-IE", { minimumFractionDigits: 2 })}`;
}

export function flatten(mandate: MandateView): MandateView[] {
  return [mandate, ...mandate.children.flatMap(flatten)];
}

export interface CordonState {
  readonly health: GuardianHealth | null;
  readonly roots: readonly MandateView[];
  readonly details: ReadonlyMap<number, MandateDetails>;
  readonly entries: readonly AuditEntry[];
  readonly latestAnchor: AuditAnchor | null;
  readonly lastEvent: GuardianEvent | null;
  /** Why the Guardian could not be read, when it could not. */
  readonly error: string | null;
  /**
   * The visitor's demo session, when they are in one: `roots` is then its one mandate, and
   * the log that mandate's.
   */
  readonly session: DemoSession | null;
  readonly refresh: () => Promise<void>;
}

export function useCordon(): CordonState {
  const session = useSession();
  const [state, setState] = useState<Omit<CordonState, "refresh" | "lastEvent" | "session">>({
    health: null,
    roots: [],
    details: new Map(),
    entries: [],
    latestAnchor: null,
    error: null,
  });
  const [lastEvent, setLastEvent] = useState<GuardianEvent | null>(null);
  // The reading under way, and whether another was asked for while it ran.
  const reading = useRef<Promise<void> | null>(null);
  const again = useRef(false);

  const refresh = useCallback((): Promise<void> => {
    // What is asked for during a reading is read once more after it: an event that arrives
    // then is not lost, and whoever awaits this sees the state as it is after their call.
    if (reading.current !== null) {
      again.current = true;
      return reading.current;
    }
    const read = async () => {
      try {
        do {
          again.current = false;
          // As it is stored now: a reading under way must not go by an older render.
          const own = currentSession();
          try {
            if (own !== null) {
              // A session shows its own mandate and log: the rest are other visitors'.
              const [health, mine, audit] = await Promise.all([
                guardian.health(),
                guardian.mandate(own.mandateId),
                guardian.audit({ limit: 100, mandateId: own.mandateId }),
              ]);
              setState({
                health,
                roots: [mine.mandate],
                details: new Map([[mine.mandate.id, mine]]),
                entries: audit.entries,
                latestAnchor: audit.latestAnchor,
                error: null,
              });
              continue;
            }
            const [health, roots, audit] = await Promise.all([
              guardian.health(),
              guardian.mandates(),
              guardian.audit({ limit: 100 }),
            ]);
            const all = roots.flatMap(flatten);
            const details = await Promise.all(all.map((mandate) => guardian.mandate(mandate.id)));
            setState({
              health,
              roots,
              details: new Map(details.map((d) => [d.mandate.id, d])),
              entries: audit.entries,
              latestAnchor: audit.latestAnchor,
              error: null,
            });
          } catch (error) {
            if (own !== null && error instanceof CordonApiError && error.status === 404) {
              // The Guardian no longer knows the session's mandate: there is none to be in.
              setSession(null);
              again.current = true;
              continue;
            }
            setState((previous) => ({
              ...previous,
              error: error instanceof Error ? error.message : String(error),
            }));
          }
        } while (again.current);
      } finally {
        reading.current = null;
      }
    };
    reading.current = read();
    return reading.current;
  }, []);

  useEffect(() => {
    const stop = new AbortController();
    void refresh();
    // The stream is followed until the page goes; a dropped one is taken up again.
    (async () => {
      while (!stop.signal.aborted) {
        await guardian
          .events((event) => {
            setLastEvent(event);
            void refresh();
          }, stop.signal)
          .catch(() => undefined);
        await new Promise((resolve) => setTimeout(resolve, 2000));
        void refresh();
      }
    })();
    return () => stop.abort();
  }, [refresh]);

  // Taking a session up, or leaving it, changes what there is to read.
  const mandateId = session?.mandateId;
  // biome-ignore lint/correctness/useExhaustiveDependencies: read again when the session changes.
  useEffect(() => {
    void refresh();
  }, [mandateId, refresh]);

  return { ...state, lastEvent, session, refresh };
}

/**
 * What only the principal may do. On the mock backend the Guardian stand-in does it at once;
 * on the live network each is a transaction the principal's wallet signs.
 */
export interface Principal {
  createMandate(params: CreateMandateParams): Promise<number>;
  subDelegate(params: SubDelegateParams): Promise<string | null>;
  approveConsent(intentHash: string): Promise<void>;
  revoke(mandateId: number): Promise<void>;
}

export function principalFor(
  health: GuardianHealth | null,
  session: DemoSession | null = null,
): Principal {
  if (health === null) {
    const refuse = () => Promise.reject(new Error("The Guardian is not reachable."));
    return { createMandate: refuse, subDelegate: refuse, approveConsent: refuse, revoke: refuse };
  }
  if (session !== null) {
    // The Guardian signs as the principal for whoever holds the session's token.
    const given = "A demo session comes with its allowance and one agent.";
    return {
      createMandate: () => Promise.reject(new Error(given)),
      subDelegate: async () => `${given} Delegating takes an allowance of your own.`,
      approveConsent: async (intentHash) => {
        await guardian.demoSessionApprove(session, intentHash);
      },
      revoke: async () => {
        await guardian.demoSessionRevoke(session);
      },
    };
  }
  if (health.mock !== true) {
    return walletPrincipal(guardian, health);
  }
  return {
    createMandate: async (params) => (await guardian.mockCreateMandate(params)).mandate.id,
    // Resolves to why the contract refused, or `null` when it did not.
    subDelegate: async (params) => {
      const result = await guardian.mockSubDelegate(params);
      return result.ok ? null : `${result.rejectCode}: ${result.reason}`;
    },
    approveConsent: async (intentHash) => {
      await guardian.approveConsent(intentHash, randomHex(32));
    },
    revoke: async (mandateId) => {
      await guardian.revoke(mandateId, { revokeTxHash: randomHex(32) });
    },
  };
}
