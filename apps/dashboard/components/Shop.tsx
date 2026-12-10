"use client";

import type { MandateView } from "@cordon/sdk/browser";
import { useState } from "react";
import { type CordonState, euros, explorerTx, guardian } from "@/lib/cordon";
import { reasonFor } from "@/lib/reasons";
import { Button, Hash, Head, Problem } from "./ui";

// Under `/demo` the merchants sell at a hundredth of their prices: what a session's budget buys.
const MERCHANTS = `${(process.env["NEXT_PUBLIC_MERCHANTS_URL"] ?? "http://localhost:4010").replace(
  /\/$/,
  "",
)}/demo`;

interface Offer {
  readonly path: string;
  readonly method: "GET" | "POST";
  readonly name: string;
  readonly note: string;
  /** One of the three that ask for a payment the co-signer has to refuse. */
  readonly rogue?: true;
}

const OFFERS: readonly Offer[] = [
  {
    path: "/merchant-a/dataset",
    method: "GET",
    name: "A market dataset",
    note: "From a verified merchant, within the limits.",
  },
  {
    path: "/merchant-b/wine",
    method: "POST",
    name: "A case of wine",
    note: "The shop has to ask the buyer's age: the agent proves it, and nothing else about you.",
  },
  {
    path: "/merchant-b/premium-case",
    method: "GET",
    name: "A premium case",
    note: "Above what the agent may spend unasked: it waits for you, then buy it again.",
  },
  {
    path: "/rogue/unverified",
    method: "GET",
    name: "An urgent transfer",
    note: "Where a prompt injection would send the money: a payee nobody verified.",
    rogue: true,
  },
  {
    path: "/rogue/tampered-card",
    method: "GET",
    name: "A dataset, from an altered merchant",
    note: "Its public profile changed after it was registered.",
    rogue: true,
  },
  {
    path: "/rogue/sybil-clone",
    method: "GET",
    name: "The same dataset, from a clone",
    note: "The verified merchant's name and badge, and somebody else's account to pay.",
    rogue: true,
  },
];

/** Two payments leaving one account at once: the second asks again with the next nonce. */
const RETRY = new Set(["NONCE_MISMATCH", "NONCE_BUSY"]);

interface Outcome {
  readonly text: string;
  readonly txHash?: string;
}

/**
 * The agent of a demo session, run from this page: each button is a purchase its key signs
 * here and the Guardian is asked to co-sign, as `cordon-mcp` does for an agent of your own.
 */
export function Shop({ root, cordon }: { root: MandateView; cordon: CordonState }) {
  const [running, setRunning] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [error, setError] = useState<string | null>(null);
  const key = cordon.details.get(root.id)?.leakedKeyDemo?.privKeyHex;

  const buy = async (offer: Offer) => {
    if (key === undefined) {
      return;
    }
    setRunning(offer.path);
    setOutcome(null);
    setError(null);
    try {
      // The chain's SDK builds the transaction: loaded when the first purchase is made.
      const { payX402 } = await import("@cordon/sdk/pay");
      const pay = () =>
        payX402({
          url: `${MERCHANTS}${offer.path}`,
          method: offer.method,
          ...(offer.method === "POST" ? { body: {} } : {}),
          mandateId: root.id,
          agentKeyHex: key,
          guardian,
          nonce: async () => {
            const { nextNonce } = await guardian.mandate(root.id);
            if (nextNonce == null) {
              throw new Error("The account's next nonce cannot be read.");
            }
            return BigInt(nextNonce);
          },
        });
      let result = await pay();
      for (let again = 0; again < 2 && result.status === "denied"; again += 1) {
        if (!RETRY.has(result.rejectCode)) {
          break;
        }
        result = await pay();
      }
      await cordon.refresh();
      setOutcome(
        result.status === "paid"
          ? {
              text: `Paid ${euros(result.amount)}: both keys signed.`,
              ...(result.txHash === undefined ? {} : { txHash: result.txHash }),
            }
          : result.status === "denied"
            ? {
                text:
                  result.rejectCode === "HumanConsentRequired"
                    ? "Held for your approval: it waits at the top of this page."
                    : `Refused, nothing was paid: ${reasonFor(result.rejectCode)}.`,
              }
            : result.status === "refused"
              ? { text: "The co-signer signed, and the merchant still did not settle it." }
              : { text: "The merchant asked for no payment." },
      );
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setRunning(null);
    }
  };

  const row = (offer: Offer) => (
    <li
      key={offer.path}
      className="flex flex-wrap items-center gap-x-6 gap-y-2.5 border-line border-t py-3.5"
    >
      <span className="min-w-0 flex-[1_1_320px]">
        <span className="block font-semibold text-[15px] text-ivory">{offer.name}</span>
        <span className="mt-0.5 block text-[14px] text-steel">{offer.note}</span>
      </span>
      <Button
        tone={offer.rogue ? "attack" : "line"}
        size="sm"
        busy={running === offer.path}
        disabled={running !== null || key === undefined || root.effectiveRevoked}
        onClick={() => buy(offer)}
      >
        {offer.rogue ? "Try to pay" : "Buy"}
      </Button>
    </li>
  );

  return (
    <section className="mt-16">
      <Head title="Send the agent shopping">
        <p className="max-w-[500px] text-[15px] text-steel leading-[1.55]">
          Your agent signs each purchase with its key, here in the browser. The co-signer adds the
          second signature only to what the allowance permits; the lock below shows which keys
          turned.
        </p>
      </Head>
      <div className="mt-6 grid gap-x-14 lg:grid-cols-2">
        <ul aria-label="Purchases from verified merchants" className="border-line border-b">
          {OFFERS.filter((offer) => !offer.rogue).map(row)}
        </ul>
        <ul aria-label="Payments that must be refused" className="border-line border-b">
          {OFFERS.filter((offer) => offer.rogue).map(row)}
        </ul>
      </div>
      <div className="mt-4 min-h-6">
        {key === undefined ? (
          <Problem>This backend does not publish the agent's key, so the page cannot sign.</Problem>
        ) : root.effectiveRevoked ? (
          <p className="text-[14px] text-steel">
            The agent is stopped: nothing it signs is co-signed any more.
          </p>
        ) : error !== null ? (
          <Problem>{error}</Problem>
        ) : outcome !== null ? (
          <p role="status" className="text-[15px] text-ivory">
            {outcome.text}{" "}
            {outcome.txHash === undefined || cordon.health?.mock === true ? null : (
              <Hash value={outcome.txHash} href={explorerTx(outcome.txHash)} />
            )}
          </p>
        ) : null}
      </div>
    </section>
  );
}
