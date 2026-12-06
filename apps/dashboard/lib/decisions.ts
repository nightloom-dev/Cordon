/** What a decision of the log means at the lock: which keys turned, and what became of it. */
import type { AuditEntry, PendingConsentView } from "@cordon/sdk/browser";
import { reasonFor } from "./reasons";

/** The agent's key and the co-signer's, by their indices on the account. */
const AGENT = 2;
const COSIGNER = 3;

/** What a reading is made from: an entry of the log, or as much of one as is known. */
export type Decision = Pick<
  AuditEntry,
  "seq" | "mandateId" | "payTo" | "amount" | "decision" | "reason"
> & {
  /** `null` for a decision the log has not shown yet. */
  readonly createdAt: number | null;
};

export interface Reading {
  /** Paid, held for the principal's word, or refused. */
  readonly outcome: "paid" | "asked" | "held";
  /** True while the principal's word is still awaited: the one state that is theirs to end. */
  readonly pending: boolean;
  /** The keys that turned for the request, by index, and the one that waits on the principal. */
  readonly turned: readonly number[];
  readonly waiting: readonly number[];
  /** Who kept the bolt in. `null` when it was withdrawn. */
  readonly by: "the network" | "the co-signer" | null;
  readonly title: string;
  readonly detail: string;
  /** The code beside it, for whoever audits. `null` for a payment that went through. */
  readonly code: string | null;
}

/** True when the entry is a purchase the principal has been asked about and has not answered. */
export function isPending(entry: Decision, consents: readonly PendingConsentView[]): boolean {
  return (
    entry.reason === "HumanConsentRequired" &&
    consents.some(
      (consent) =>
        !consent.approved &&
        consent.mandateId === entry.mandateId &&
        consent.payTo === entry.payTo &&
        consent.amount === entry.amount,
    )
  );
}

export function read(entry: Pick<Decision, "decision" | "reason">, pending: boolean): Reading {
  if (entry.decision === "ALLOW") {
    return {
      outcome: "paid",
      pending: false,
      turned: [AGENT, COSIGNER],
      waiting: [],
      by: null,
      title: "Paid · two keys",
      detail: "Within the allowance: the co-signer turned too",
      code: null,
    };
  }
  if (entry.reason === "HumanConsentRequired") {
    return {
      outcome: "asked",
      pending,
      turned: [AGENT],
      waiting: pending ? [COSIGNER] : [],
      by: "the co-signer",
      // Once it is answered, or has lapsed, it is no longer a thing to do: it is what happened.
      title: pending ? "Held for your approval" : "Bolt held · you were asked",
      detail: pending ? reasonFor(entry.reason) : "Above what the agent may spend unasked",
      code: entry.reason,
    };
  }
  // One signature of two is the network's own refusal; every other one is the co-signer's.
  const by = entry.reason === "THRESHOLD_NOT_MET" ? "the network" : "the co-signer";
  return {
    outcome: "held",
    pending: false,
    // A request the agent never signed turned no key at all.
    turned: entry.reason === "INVALID_SIGNATURE" ? [] : [AGENT],
    waiting: [],
    by,
    title: `Bolt held · ${by}`,
    detail: reasonFor(entry.reason),
    code: entry.reason,
  };
}

/** What was asked for: a purchase, or one of the two things the agent's key tries alone. */
export function requestOf(entry: Pick<Decision, "reason">): "payment" | "transfer" | "update" {
  return entry.reason === "THRESHOLD_NOT_MET"
    ? "transfer"
    : entry.reason === "FORBIDDEN_TX_TYPE"
      ? "update"
      : "payment";
}
