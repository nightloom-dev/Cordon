/**
 * What `cordon-mcp` lets an agent do (TECH_SPEC.md, 4.4): read its mandate, check a merchant,
 * pay an x402 resource, delegate a share of its budget, ask its principal for consent, and
 * fetch the proof of a past decision. Each tool is a function of plain JSON, so it is tested
 * without a transport.
 */
import {
  CORDON_NETWORK,
  formatAmount,
  type GuardianClient,
  type MandateView,
  payX402,
  readPaymentRequired,
  requirementHash,
  subDelegateParameter,
  toHex,
  verifyAuditProof,
} from "@cordon/sdk";

export interface ToolContext {
  readonly guardian: GuardianClient;
  /** The agent's private key (index 2 of the lock account), in hex. It never leaves here. */
  readonly agentKeyHex: string;
  readonly nonce: (account: string) => Promise<bigint>;
  /** The hosted Agent Registry's REST API. */
  readonly registryUrl: string;
  readonly decimals?: number;
  readonly fetch?: typeof fetch;
  /**
   * The live network only: the agents' account key exports, by address, and what sends their
   * calls to the mandate contract (`mandateCaller` of `@cordon/sdk/node`).
   */
  readonly agentKeys?: ReadonlyMap<string, string>;
  readonly callMandate?: (
    keyExport: string,
    contract: string,
    entrypoint: "sub_delegate",
    parameter: object,
  ) => Promise<{
    readonly txHash: string;
    readonly rejectCode: string | null;
    readonly events: readonly Record<string, Record<string, unknown>>[];
  }>;
  /** Reads an account key export's address and first public key. */
  readonly readKeyExport?: (json: string) => {
    readonly address: string;
    readonly verifyKey: string;
  };
}

const amount = (units: string, mandate: MandateView) =>
  `${formatAmount(units)} ${mandate.allowedTokenId}`;

function summary(mandate: MandateView): Record<string, unknown> {
  return {
    mandateId: mandate.id,
    label: mandate.label,
    status: mandate.effectiveRevoked ? "Revoked" : mandate.status,
    available: amount(mandate.available, mandate),
    spent: amount(mandate.spent, mandate),
    totalCap: amount(mandate.totalCap, mandate),
    maxPerPayment: amount(mandate.maxPerTx, mandate),
    dailyLimit: amount(mandate.dailyLimit, mandate),
    spentToday: amount(mandate.dailySpent, mandate),
    needsHumanConsentAbove: amount(mandate.humanConsentThreshold, mandate),
    expires: mandate.expiry,
    verifiedMerchantsOnly: mandate.requireVerifiedMerchant,
    lockAccount: mandate.lockAccount,
    lockAccountBalance: amount(mandate.pltBalance, mandate),
    lockAccountCcd: mandate.ccdBalance,
    mayDelegateLevels: mandate.maxDepthRemaining,
    subMandates: mandate.children.map(summary),
  };
}

export async function getMandate(context: ToolContext, input: { mandateId: number }) {
  const { mandate, pendingConsents } = await context.guardian.mandate(input.mandateId);
  return { ...summary(mandate), pendingConsents };
}

/**
 * Checks a merchant against the Agent Registry: by its badge, or by the URL of a resource it
 * sells, whose 402 names the badge and the account to pay.
 */
export async function verifyMerchant(context: ToolContext, input: { badgeOrUrl: string }) {
  const send = context.fetch ?? fetch;
  let badge = input.badgeOrUrl;
  let payTo: string | undefined;
  if (/^https?:\/\//.test(input.badgeOrUrl)) {
    const response = await send(input.badgeOrUrl);
    if (response.status !== 402) {
      return { verified: false, reason: `the URL asks for no payment (HTTP ${response.status})` };
    }
    const requirement = await readPaymentRequired(response);
    const claimed = requirement.extra.cordonMandate?.merchantBadge;
    if (claimed === undefined) {
      return { verified: false, payTo: requirement.payTo, reason: "the merchant names no badge" };
    }
    badge = claimed;
    payTo = requirement.payTo;
  }
  const network = CORDON_NETWORK === "ccd:4221332d34e1694168c2a0c0b3fd0f27" ? "testnet" : "mainnet";
  const read = async (path: string) => {
    const response = await send(
      `${context.registryUrl}/v1/${path}/${encodeURIComponent(badge)}?network=${network}`,
    );
    return { status: response.status, body: (await response.json().catch(() => null)) as never };
  };
  const [check, card] = await Promise.all([read("check-badge"), read("get-badge-JSON")]);
  const checked = check.body as {
    badge_valid?: boolean;
    checks?: Record<string, unknown>;
    on_chain?: { owner_account?: string; status?: string };
    issues?: unknown[];
  } | null;
  const agentWallet = (card.body as { agent_wallet?: string } | null)?.agent_wallet;
  if (check.status !== 200 || checked?.checks === undefined) {
    return {
      verified: false,
      badge,
      reason: "the Agent Registry knows no such badge",
      registry: checked,
    };
  }
  const walletMatches = payTo === undefined ? undefined : payTo === agentWallet;
  return {
    verified: checked.badge_valid === true && walletMatches !== false,
    badge,
    owner: checked.on_chain?.owner_account,
    status: checked.on_chain?.status,
    agentWallet,
    ...(payTo === undefined ? {} : { payTo, payToIsAgentWallet: walletMatches }),
    checks: checked.checks,
    issues: checked.issues,
  };
}

export async function payX402Tool(
  context: ToolContext,
  input: { url: string; method?: string | undefined; body?: unknown; mandateId: number },
) {
  return payX402({
    url: input.url,
    mandateId: input.mandateId,
    agentKeyHex: context.agentKeyHex,
    guardian: context.guardian,
    nonce: context.nonce,
    ...(input.method === undefined ? {} : { method: input.method }),
    ...(input.body === undefined ? {} : { body: input.body }),
    ...(context.decimals === undefined ? {} : { decimals: context.decimals }),
    ...(context.fetch === undefined ? {} : { fetch: context.fetch }),
  });
}

export async function subDelegate(
  context: ToolContext,
  input: {
    parentMandateId: number;
    childAgentTokenId: number;
    childAgentAccount: string;
    totalCap: string;
    maxPerTx: string;
    scopeMask: number;
    expiryIso: string;
    label?: string | undefined;
  },
) {
  const health = await context.guardian.health();
  if (health.mock !== true) {
    return liveSubDelegate(context, health.contracts.cordonMandate, input);
  }
  const result = await context.guardian.mockSubDelegate({
    parentId: input.parentMandateId,
    childAgentAccount: input.childAgentAccount,
    childAgentTokenId: input.childAgentTokenId,
    childCis4HolderKey: "",
    totalCap: input.totalCap,
    maxPerTx: input.maxPerTx,
    dailyLimit: input.totalCap,
    humanConsentThreshold: input.maxPerTx,
    expiry: input.expiryIso,
    allowedScopeMask: input.scopeMask,
    recipients: "Any",
    ...(input.label === undefined ? {} : { label: input.label }),
  });
  // The child's key goes to the child agent, not into the model's context.
  return result.ok ? { ok: true, subMandate: summary(result.mandate) } : result;
}

/**
 * On the live network the parent's agent account sends `sub_delegate` itself; the Guardian then
 * issues the child's credential. A refusal is a transaction too, with the contract's code.
 */
async function liveSubDelegate(
  context: ToolContext,
  contract: string,
  input: Parameters<typeof subDelegate>[1],
) {
  const { mandate: parent } = await context.guardian.mandate(input.parentMandateId);
  const senderKey = context.agentKeys?.get(parent.agentAccount);
  const childKey = context.agentKeys?.get(input.childAgentAccount);
  if (!context.callMandate || !context.readKeyExport || !senderKey || !childKey) {
    return {
      ok: false,
      rejectCode: "NoAgentKey",
      reason: `CORDON_AGENT_KEYS must hold the key exports of ${parent.agentAccount} (the parent's agent) and ${input.childAgentAccount || "the child agent"}`,
    };
  }
  const holderKey = context.readKeyExport(childKey).verifyKey;
  const call = await context.callMandate(
    senderKey,
    contract,
    "sub_delegate",
    subDelegateParameter({
      parentId: input.parentMandateId,
      childAgentAccount: input.childAgentAccount,
      childAgentTokenId: input.childAgentTokenId,
      childCis4HolderKey: holderKey,
      totalCap: input.totalCap,
      maxPerTx: input.maxPerTx,
      dailyLimit: input.totalCap,
      humanConsentThreshold: input.maxPerTx,
      expiry: input.expiryIso,
      allowedScopeMask: input.scopeMask,
      recipients: "Any",
    }),
  );
  if (call.rejectCode !== null) {
    return { ok: false, rejectCode: call.rejectCode, txHash: call.txHash };
  }
  const created = call.events.find((e) => e["SubMandateCreated"] !== undefined);
  const childId = Number(created?.["SubMandateCreated"]?.["mandate_id"]);
  if (!Number.isSafeInteger(childId)) {
    return { ok: false, rejectCode: "NoEvent", txHash: call.txHash };
  }
  const { mandate } = await context.guardian.registerLocal({
    createTxHash: call.txHash,
    mandateId: childId,
    lockAccount: parent.lockAccount,
    agentPubKey: holderKey,
  });
  return { ok: true, txHash: call.txHash, subMandate: summary(mandate) };
}

export async function requestConsent(
  context: ToolContext,
  input: { mandateId: number; url: string; amount: string; reason: string },
) {
  const response = await (context.fetch ?? fetch)(input.url);
  if (response.status !== 402) {
    return { parked: false, reason: `the URL asks for no payment (HTTP ${response.status})` };
  }
  const requirement = await readPaymentRequired(response);
  if (requirement.amount !== input.amount) {
    return {
      parked: false,
      reason: `the merchant asks ${requirement.amount}, not ${input.amount}: consent is for an exact amount`,
    };
  }
  const merchantTokenId = requirement.extra.cordonMandate?.merchantTokenId;
  const consent = await context.guardian.requestConsent({
    mandateId: input.mandateId,
    payTo: requirement.payTo,
    tokenId: requirement.asset,
    amount: requirement.amount,
    reqHash: toHex(await requirementHash(requirement)),
    reason: input.reason,
    ...(merchantTokenId === undefined ? {} : { merchantTokenId }),
  });
  return { parked: true, ...consent, next: "pay again once the principal has approved" };
}

export async function getAuditProof(context: ToolContext, input: { seq: number }) {
  const proof = await context.guardian.auditProof(input.seq);
  return {
    ...proof,
    // Checked here, from the entry and the proof alone.
    inclusionVerified: await verifyAuditProof(proof),
  };
}
