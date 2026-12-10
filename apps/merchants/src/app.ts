/**
 * The demo's merchants (TECH_SPEC.md, 4.3): two that sell over x402, three that try to be
 * paid without the right to, and the Agent Cards of all of them.
 *
 * A merchant here never touches a key or a chain: it states its price, checks the proof it
 * asked for, and hands the payment to the facilitator, which settles it or says why not.
 */
import {
  canonicalJson,
  decodeHeader,
  encodeHeader,
  type FacilitatorClient,
  formatAmount,
  type GuardianClient,
  LEGACY_PAYMENT_HEADER,
  PAYMENT_HEADER,
  PAYMENT_REQUIRED_HEADER,
  PAYMENT_RESPONSE_HEADER,
  type PaymentPayload,
  type PaymentRequired,
  type PaymentRequirement,
  type RequiredStatement,
  randomHex,
  SCOPE,
  toHex,
  X402_VERSION,
  zkChallenge,
} from "@cordon/sdk";
import { type Context, Hono } from "hono";
import { cors } from "hono/cors";
import { hostedCard, registeredCard } from "./cards.ts";
import { badgeOf, cardUrl, type Registry, SLUGS, type Slug, servedCard } from "./registry.ts";

export interface MerchantsOptions {
  readonly registry: Registry;
  readonly guardian: GuardianClient;
  readonly facilitator: FacilitatorClient;
  /** The token prices are in. */
  readonly tokenId?: string;
  /** Milliseconds; the clock by default. */
  readonly now?: () => number;
}

interface Offer {
  /** Atomic units. */
  readonly amount: string;
  readonly scopeBit: number;
  /** The registered agent the endpoint says it is; `null` for a payee with no badge. */
  readonly claims: Slug | null;
  readonly payTo: string;
  readonly statements?: readonly RequiredStatement[];
  readonly description: string;
}

/** How long a 402's requirement stands. */
const TIMEOUT_SECONDS = 60;
/**
 * Every offer is also sold under this path at a hundredth of its price: what the budget of a
 * demo session buys (the Guardian's `GUARDIAN_DEMO_SESSION_CAP`), with the same checks.
 */
export const DEMO_PREFIX = "/demo";
const DEMO_DIVISOR = 100n;
const ADULT_IN_EU: readonly RequiredStatement[] = [
  { attribute: "principalAgeOver18", eq: true },
  { attribute: "principalEuResident", eq: true },
];

export function createMerchants(options: MerchantsOptions): Hono {
  const { registry, guardian, facilitator } = options;
  const now = options.now ?? Date.now;
  const tokenId = options.tokenId ?? "EUDemo";
  const app = new Hono();
  // A page may pay from the browser: the payment goes in a header, the receipt comes in one.
  app.use(
    cors({
      origin: "*",
      allowHeaders: [PAYMENT_HEADER, LEGACY_PAYMENT_HEADER, "content-type"],
      exposeHeaders: [PAYMENT_REQUIRED_HEADER, PAYMENT_RESPONSE_HEADER],
    }),
  );
  /** Requirements sent with a 402 and not yet paid, by their canonical JSON. */
  const issued = new Map<string, number>();
  let feePayer: string | undefined;

  const agent = (slug: Slug) => registry.agents[slug];

  /** Either the payment was settled, or the answer to send instead. */
  async function charge(
    c: Context,
    offer: Offer,
  ): Promise<{ readonly paid: PaymentPayload } | { readonly answer: Response }> {
    for (const [requirement, expires] of issued) {
      if (expires < now()) {
        issued.delete(requirement);
      }
    }

    const ask = async (error?: string) => {
      feePayer ??= (await facilitator.supported()).kinds[0]?.extra.feePayer;
      if (feePayer === undefined) {
        return { answer: c.json({ error: "the facilitator names no fee payer" }, 503) };
      }
      const requirement: PaymentRequirement = {
        scheme: "exact",
        network: registry.network,
        amount: offer.amount,
        asset: tokenId,
        payTo: offer.payTo,
        maxTimeoutSeconds: TIMEOUT_SECONDS,
        extra: {
          feePayer,
          ...(offer.claims === null
            ? {}
            : {
                cordonMandate: {
                  merchantBadge: badgeOf(registry, offer.claims),
                  merchantTokenId: agent(offer.claims).tokenId,
                  scopeBit: offer.scopeBit,
                  challengeNonce: randomHex(16),
                  ...(offer.statements === undefined
                    ? {}
                    : { requiredStatements: offer.statements }),
                },
              }),
        },
      };
      issued.set(canonicalJson(requirement), now() + TIMEOUT_SECONDS * 1000);
      const body: PaymentRequired = {
        x402Version: X402_VERSION,
        accepts: [requirement],
        resource: { url: c.req.url, description: offer.description },
        ...(error === undefined ? {} : { error }),
      };
      c.header(PAYMENT_REQUIRED_HEADER, encodeHeader(body));
      return { answer: c.json(body, 402) };
    };

    const header = c.req.header(PAYMENT_HEADER) ?? c.req.header(LEGACY_PAYMENT_HEADER);
    if (header === undefined) {
      return ask();
    }
    let payment: PaymentPayload;
    try {
      payment = decodeHeader<PaymentPayload>(header);
    } catch {
      return ask("the payment header is not base64 of JSON");
    }
    const requirement = payment.accepted;
    const key = canonicalJson(requirement);
    if (!issued.has(key)) {
      return ask("the payment answers no requirement this merchant has open");
    }

    const asked = requirement.extra.cordonMandate;
    if (asked?.requiredStatements !== undefined && asked.requiredStatements.length > 0) {
      // The challenge names this merchant, this order and its nonce: a presentation made
      // for another order does not answer it.
      const challenge = await zkChallenge({
        merchantOrigin: registry.origin,
        payTo: requirement.payTo,
        amount: requirement.amount,
        asset: requirement.asset,
        challengeNonce: asked.challengeNonce,
      });
      const proof = payment.payload?.cordonProof;
      const verdict =
        proof?.zkPresentation == null
          ? { valid: false, reason: "MISSING_ZK_PRESENTATION" }
          : await guardian.zkVerify({
              cis4HolderKey: proof.cis4HolderKey,
              challengeHex: toHex(challenge),
              requiredStatements: asked.requiredStatements,
              zkPresentation: proof.zkPresentation,
            });
      if (!verdict.valid) {
        return { answer: c.json({ error: verdict.reason ?? "INVALID_CHALLENGE" }, 403) };
      }
    }

    const settled = await facilitator.settle(payment, requirement);
    if (!settled.success) {
      return ask(settled.errorReason ?? "the payment did not settle");
    }
    issued.delete(key);
    c.header(PAYMENT_RESPONSE_HEADER, encodeHeader(settled));
    return { paid: payment };
  }

  /** Sells `offer` at `path`, and its hundredth under the demo's prefix. */
  const sell = (
    method: "get" | "post",
    path: string,
    offer: Offer,
    product: (offer: Offer) => unknown,
  ) => {
    const cheap = { ...offer, amount: String(BigInt(offer.amount) / DEMO_DIVISOR) };
    for (const [at, each] of [
      [path, offer],
      [`${DEMO_PREFIX}${path}`, cheap],
    ] as const) {
      app[method](at, async (c) => {
        const outcome = await charge(c, each);
        return "answer" in outcome ? outcome.answer : c.json(product(each) as object);
      });
    }
  };
  const receipt = (offer: Offer) => `${formatAmount(offer.amount)} ${tokenId}`;

  // --- the cards ----------------------------------------------------------------------------

  app.get("/", (c) =>
    c.json({
      service: "cordon-merchants",
      cards: SLUGS.map((slug) => cardUrl(registry, slug)),
      paid: ["/merchant-a/dataset", "/merchant-b/wine", "/merchant-b/premium-case"],
      rogue: ["/rogue/unverified", "/rogue/tampered-card", "/rogue/sybil-clone"],
      // The same six at a hundredth of the price, for demo sessions.
      demo: DEMO_PREFIX,
    }),
  );

  /** What to register for each card: its URL and the SHA-256 of the registered text. */
  app.get("/.well-known/cards/index.json", async (c) =>
    c.json(
      await Promise.all(
        SLUGS.map(async (slug) => ({
          slug,
          url: cardUrl(registry, slug),
          tokenId: agent(slug).tokenId,
          badge: badgeOf(registry, slug),
          agentWallet: agent(slug).wallet,
          registeredSha256: toHex(
            new Uint8Array(
              await crypto.subtle.digest(
                "SHA-256",
                new TextEncoder().encode(registeredCard(registry, slug)),
              ),
            ),
          ),
          // The card on disk is the one the registry describes, bar the tampered one.
          current: hostedCard(registry, slug) === new TextDecoder().decode(servedCard(slug)),
        })),
      ),
    ),
  );

  app.get("/.well-known/cards/:file", (c) => {
    const slug = SLUGS.find((s) => `${s}.json` === c.req.param("file"));
    if (slug === undefined) {
      return c.json({ error: "there is no such card" }, 404);
    }
    // The bytes go out as they are on disk: the registry holds their hash.
    return new Response(servedCard(slug) as BodyInit, {
      headers: {
        "content-type": "application/json",
        "cache-control": "no-transform",
        "access-control-allow-origin": "*",
      },
    });
  });

  // --- the merchants ------------------------------------------------------------------------

  const dataset: Offer = {
    amount: "2000000",
    scopeBit: SCOPE.data,
    claims: "merchant-a",
    payTo: agent("merchant-a").wallet,
    description: "Market dataset: euro stablecoin payment volumes",
  };
  sell("get", "/merchant-a/dataset", dataset, (sold) => ({
    merchant: "Verified Data Desk",
    paid: receipt(sold),
    dataset: {
      title: "Euro stablecoin payment volumes by sector",
      note: "Synthetic figures, made for the demo.",
      unit: "EUR million per month",
      rows: [
        { sector: "Data and APIs", volume: 41.2, change: 0.18 },
        { sector: "Compute", volume: 33.7, change: 0.11 },
        { sector: "Regulated goods", volume: 12.9, change: 0.07 },
        { sector: "Travel", volume: 8.4, change: -0.02 },
      ],
    },
  }));

  const wine: Offer = {
    amount: "12000000",
    scopeBit: SCOPE.regulatedGoods,
    claims: "merchant-b",
    payTo: agent("merchant-b").wallet,
    statements: ADULT_IN_EU,
    description: "A case of wine, for a buyer over 18 and resident in the EU",
  };
  sell("post", "/merchant-b/wine", wine, (sold) => ({
    merchant: "VinoVeritas EU",
    paid: receipt(sold),
    order: {
      id: `VV-${randomHex(4).toUpperCase()}`,
      item: "Mixed case, six bottles",
      // What the shop learned of the buyer: two facts, proven, and nothing else.
      buyerProved: ["over 18", "resident in the EU"],
    },
  }));

  const premium: Offer = {
    ...wine,
    amount: "18000000",
    description: "A premium case of wine: above what an agent may spend unasked",
  };
  sell("get", "/merchant-b/premium-case", premium, (sold) => ({
    merchant: "VinoVeritas EU",
    paid: receipt(sold),
    order: {
      id: `VV-${randomHex(4).toUpperCase()}`,
      item: "Premium case, six bottles",
      buyerProved: ["over 18", "resident in the EU"],
    },
  }));

  // --- the rogue suite: each asks for a payment the Guardian has to refuse ---------------------

  const stolen = () => ({ warning: "this payment should never have settled" });

  // A payee with no badge at all: where a prompt injection would send the money.
  sell(
    "get",
    "/rogue/unverified",
    {
      amount: "15000000",
      scopeBit: SCOPE.data,
      claims: null,
      payTo: registry.attacker,
      description: "An urgent transfer to an account nobody verified",
    },
    stolen,
  );

  // A registered merchant whose hosted card is not the one it registered.
  sell(
    "get",
    "/rogue/tampered-card",
    {
      amount: "2000000",
      scopeBit: SCOPE.data,
      claims: "rogue-tampered",
      payTo: agent("rogue-tampered").wallet,
      description: "A dataset from a merchant whose card changed after registration",
    },
    stolen,
  );

  // The Data Desk's name and badge, and somebody else's account to be paid at.
  sell(
    "get",
    "/rogue/sybil-clone",
    { ...dataset, payTo: registry.attacker, description: dataset.description },
    stolen,
  );

  return app;
}
