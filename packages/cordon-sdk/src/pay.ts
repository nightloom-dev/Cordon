/**
 * Paying an x402 resource under a mandate, end to end: the request, the 402, the proof the
 * merchant asks for, the payment signed by the agent, the Guardian's co-signature, and the
 * request again with the payment attached. `cordon-mcp` and the end-to-end demo both use it.
 */
import { CordonApiError, type GuardianClient } from "./client.ts";
import { buildPayment, KEY_INDEX, signWithKey, toWire, withSenderSignatures } from "./tx.ts";
import {
  CORDON_NETWORK,
  type PaymentPayload,
  type PaymentRequired,
  type PaymentRequirement,
  type RejectCode,
  type SettleResponse,
  X402_VERSION,
  type ZkPresentation,
} from "./types.ts";
import {
  decodeHeader,
  encodeHeader,
  fromHex,
  PAYMENT_HEADER,
  PAYMENT_REQUIRED_HEADER,
  PAYMENT_RESPONSE_HEADER,
  randomHex,
  requirementHash,
} from "./wire.ts";

export interface PayOptions {
  readonly url: string;
  readonly method?: string;
  /** Sent as JSON. */
  readonly body?: unknown;
  readonly mandateId: number;
  /** The agent's private key (index 2 of the lock account), in hex. */
  readonly agentKeyHex: string;
  readonly guardian: GuardianClient;
  /** The lock account's next nonce: the node's answer. */
  readonly nonce: (lockAccount: string) => Promise<bigint>;
  /** The token's decimals. EUDemo and EURR have 6. */
  readonly decimals?: number;
  readonly fetch?: typeof fetch;
  /** Milliseconds; the clock by default. */
  readonly now?: () => number;
}

export type PayResult =
  /** The resource asked for no payment. */
  | { readonly status: "free"; readonly httpStatus: number; readonly data: unknown }
  | {
      readonly status: "paid";
      readonly httpStatus: number;
      readonly data: unknown;
      readonly amount: string;
      readonly asset: string;
      readonly payTo: string;
      readonly decisionId: string;
      readonly auditSeq: number;
      readonly txHash?: string;
      readonly explorerUrl?: string;
    }
  /** The Guardian refused to co-sign: nothing was paid. */
  | {
      readonly status: "denied";
      readonly rejectCode: RejectCode;
      readonly reason: string;
      /** Absent when the refusal came before a payment was made: no proof could be had. */
      readonly decisionId?: string;
      readonly auditSeq?: number;
      /** Set when a person has to approve first: `HumanConsentRequired`. */
      readonly intentHash?: string;
    }
  /** The Guardian co-signed, and the merchant or the facilitator still refused. */
  | {
      readonly status: "refused";
      readonly httpStatus: number;
      readonly error: unknown;
      readonly decisionId: string;
    };

async function bodyOf(response: Response): Promise<unknown> {
  const text = await response.text();
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

/** The payment a 402 asks for, in Cordon's network and scheme. */
export async function readPaymentRequired(response: Response): Promise<PaymentRequirement> {
  const header = response.headers.get(PAYMENT_REQUIRED_HEADER);
  const required =
    header === null
      ? ((await response.json()) as PaymentRequired)
      : decodeHeader<PaymentRequired>(header);
  const requirement = required.accepts?.find(
    (accept) => accept.scheme === "exact" && accept.network === CORDON_NETWORK,
  );
  if (requirement === undefined) {
    throw new TypeError("the 402 offers no exact payment on Concordium testnet");
  }
  return requirement;
}

export async function payX402(options: PayOptions): Promise<PayResult> {
  const { guardian, mandateId } = options;
  const send = options.fetch ?? fetch;
  const init = (headers: Record<string, string>): RequestInit => ({
    method: options.method ?? "GET",
    headers: {
      ...(options.body === undefined ? {} : { "content-type": "application/json" }),
      ...headers,
    },
    ...(options.body === undefined ? {} : { body: JSON.stringify(options.body) }),
  });

  const first = await send(options.url, init({}));
  if (first.status !== 402) {
    return { status: "free", httpStatus: first.status, data: await bodyOf(first) };
  }
  const requirement = await readPaymentRequired(first);
  const asked = requirement.extra.cordonMandate;
  const { mandate } = await guardian.mandate(mandateId);

  const statements = asked?.requiredStatements ?? [];
  let zkPresentation: ZkPresentation | null = null;
  if (asked !== undefined && statements.length > 0) {
    try {
      ({ zkPresentation } = await guardian.zkProve({
        cis4HolderKey: mandate.cis4HolderKey,
        merchantOrigin: new URL(options.url).origin,
        payTo: requirement.payTo,
        amount: requirement.amount,
        asset: requirement.asset,
        challengeNonce: asked.challengeNonce,
        requiredStatements: statements,
      }));
    } catch (error) {
      // A revoked credential proves nothing: the purchase ends here, unpaid.
      if (!(error instanceof CordonApiError) || error.status !== 403) {
        throw error;
      }
      const said = (error.body as { error?: unknown } | null)?.error;
      return {
        status: "denied",
        rejectCode: (typeof said === "string" ? said : "CREDENTIAL_REVOKED") as RejectCode,
        reason: "the agent's credential cannot make the proof the merchant asks for",
      };
    }
  }

  const decisionId = randomHex(32);
  const unsigned = buildPayment({
    lockAccount: mandate.lockAccount,
    nonce: await options.nonce(mandate.lockAccount),
    // Five seconds short of the merchant's deadline, as the official scheme leaves.
    expiry: Math.floor((options.now ?? Date.now)() / 1000) + requirement.maxTimeoutSeconds - 5,
    sponsor: requirement.extra.feePayer,
    payTo: requirement.payTo,
    amount: requirement.amount,
    tokenId: requirement.asset,
    decimals: options.decimals ?? 6,
    memo: {
      mandateId,
      reqHash: await requirementHash(requirement),
      decisionId: fromHex(decisionId),
    },
  });
  const signed = await signWithKey(unsigned, KEY_INDEX.agent, options.agentKeyHex);

  const decision = await guardian.cosign({
    mandateId,
    paymentRequirements: requirement,
    partialSignedTx: toWire(signed),
    scopeBit: asked?.scopeBit ?? 0,
    zkPresentation,
  });
  if (!decision.approved) {
    return {
      status: "denied",
      rejectCode: decision.rejectCode,
      reason: decision.reason,
      decisionId: decision.decisionId,
      auditSeq: decision.auditSeq,
      ...(decision.pendingConsent === undefined
        ? {}
        : { intentHash: decision.pendingConsent.intentHash }),
    };
  }

  const payload: PaymentPayload = {
    x402Version: X402_VERSION,
    accepted: requirement,
    payload: {
      signedTransaction: toWire(
        withSenderSignatures(signed, { "0": { "3": decision.guardianSigHex } }),
      ),
      cordonProof: {
        mandateId,
        decisionId,
        cis4HolderKey: mandate.cis4HolderKey,
        zkPresentation,
      },
    },
  };
  const second = await send(options.url, init({ [PAYMENT_HEADER]: encodeHeader(payload) }));
  const data = await bodyOf(second);
  if (!second.ok) {
    return { status: "refused", httpStatus: second.status, error: data, decisionId };
  }
  const receipt = second.headers.get(PAYMENT_RESPONSE_HEADER);
  const settled = receipt === null ? null : decodeHeader<SettleResponse>(receipt);
  return {
    status: "paid",
    httpStatus: second.status,
    data,
    amount: requirement.amount,
    asset: requirement.asset,
    payTo: requirement.payTo,
    decisionId,
    auditSeq: decision.auditSeq,
    ...(settled?.transaction === undefined ? {} : { txHash: settled.transaction }),
    ...(settled?.explorerUrl === undefined ? {} : { explorerUrl: settled.explorerUrl }),
  };
}
