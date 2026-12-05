/**
 * The demo end to end (TECH_SPEC.md, section 6): the purchases that go through, every attack
 * that has to fail closed, the consent gate, the kill switch, and the audit proof.
 *
 *   pnpm e2e --mock     the whole run in one process, on the mock backend
 *   pnpm e2e            against GUARDIAN_URL and MERCHANTS_URL, whatever backend is there
 *
 * On the mock backend the script also plays the principal: it creates the mandate, approves
 * the consent and revokes the branch. On the live one those take the principal's wallet, so
 * the script spends under the mandate the environment names (DEMO_MANDATE_ID,
 * DEMO_AGENT_K2_PRIVKEY_HEX) and skips the steps that are the principal's.
 */
import { pathToFileURL } from "node:url";
import {
  buildPayment,
  formatAmount,
  fromHex,
  GuardianClient,
  KEY_INDEX,
  type PayResult,
  payX402,
  type RejectCode,
  randomHex,
  readPaymentRequired,
  requirementHash,
  SCOPE,
  signWithKey,
  toWire,
  verifyAuditProof,
} from "@cordon/sdk";
import { nonceFor } from "@cordon/sdk/node";
import { mockStack } from "./stack.ts";

export interface DemoEnv {
  readonly guardian: GuardianClient;
  readonly merchantsUrl: string;
  /** Reaches the merchants. */
  readonly fetch: typeof fetch;
  readonly nonce: (account: string) => Promise<bigint>;
  /** An account with no badge, for the leaked-key attack to pay. */
  readonly attacker: string;
  /** The Solana sub-agent's token in the Agent Registry. */
  readonly subAgentTokenId: number;
  /** The mandate to spend under on a live backend, and its agent's key. */
  readonly live?: { readonly mandateId: number; readonly agentKeyHex: string };
  readonly log?: (line: string) => void;
}

export interface Check {
  readonly name: string;
  readonly ok: boolean;
  readonly detail: string;
}

const EUR = (units: number) => String(units * 1_000_000);

function describe(result: PayResult): string {
  switch (result.status) {
    case "paid":
      return `paid ${formatAmount(result.amount)} ${result.asset}${result.txHash === undefined ? "" : `, tx ${result.txHash.slice(0, 12)}`}`;
    case "denied":
      return `denied: ${result.rejectCode}`;
    case "refused":
      return `refused by the merchant: HTTP ${result.httpStatus} ${JSON.stringify(result.error)}`;
    default:
      return `no payment asked: HTTP ${result.httpStatus}`;
  }
}

export async function runDemo(env: DemoEnv): Promise<Check[]> {
  const { guardian } = env;
  const log = env.log ?? console.log;
  const checks: Check[] = [];
  const check = (name: string, ok: boolean, detail: string) => {
    checks.push({ name, ok, detail });
    log(`${ok ? "PASS" : "FAIL"}  ${name}: ${detail}`);
  };
  const skip = (name: string, why: string) => log(`SKIP  ${name}: ${why}`);
  const pay = (path: string, mandateId: number, agentKeyHex: string, method = "GET") =>
    payX402({
      url: `${env.merchantsUrl}${path}`,
      method,
      mandateId,
      agentKeyHex,
      guardian,
      nonce: env.nonce,
      fetch: env.fetch,
    });
  const paid = (name: string, result: PayResult) =>
    check(name, result.status === "paid", describe(result));
  const denied = (name: string, result: PayResult, code: RejectCode) =>
    check(name, result.status === "denied" && result.rejectCode === code, describe(result));

  const health = await guardian.health();
  const mock = health.mock === true;
  log(mock ? "backend: mock (nothing below is on chain)" : `backend: live, ${health.network}`);

  // --- the mandate --------------------------------------------------------------------------
  let mandateId: number;
  let agentKey: string;
  if (mock) {
    const created = await guardian.mockCreateMandate({
      principalAccount: "",
      totalCap: EUR(50),
      maxPerTx: EUR(20),
      dailyLimit: EUR(50),
      humanConsentThreshold: EUR(15),
      expiry: new Date(Date.now() + 7 * 86_400_000).toISOString(),
      allowedScopeMask: SCOPE.data | SCOPE.regulatedGoods,
      maxDepth: 2,
      requireVerifiedMerchant: true,
      label: "Orchestrator",
    });
    mandateId = created.mandate.id;
    agentKey = created.leakedKeyDemo?.privKeyHex ?? "";
  } else if (env.live !== undefined) {
    ({ mandateId, agentKeyHex: agentKey } = env.live);
  } else {
    throw new Error("a live backend needs DEMO_MANDATE_ID and DEMO_AGENT_K2_PRIVKEY_HEX");
  }
  const { mandate } = await guardian.mandate(mandateId);
  check(
    "The lock account holds the money and no CCD",
    mandate.ccdBalance === "0" && BigInt(mandate.pltBalance) > 0n,
    `${formatAmount(mandate.pltBalance)} ${mandate.allowedTokenId}, ${mandate.ccdBalance} CCD`,
  );

  // --- purchases a mandate allows -----------------------------------------------------------
  paid("Merchant A: dataset, 2.00", await pay("/merchant-a/dataset", mandateId, agentKey));
  paid(
    "Merchant B: wine, 12.00, age and residence proven by the agent",
    await pay("/merchant-b/wine", mandateId, agentKey, "POST"),
  );

  // A presentation made for one order, shown for the next: the nonce differs, so it fails.
  {
    const order = (await env.fetch(`${env.merchantsUrl}/merchant-b/wine`, {
      method: "POST",
    })) as Response;
    const first = await readPaymentRequired(order);
    const again = await readPaymentRequired(
      (await env.fetch(`${env.merchantsUrl}/merchant-b/wine`, { method: "POST" })) as Response,
    );
    const asked = first.extra.cordonMandate;
    const { zkPresentation } = await guardian.zkProve({
      cis4HolderKey: mandate.cis4HolderKey,
      merchantOrigin: new URL(env.merchantsUrl).origin,
      payTo: first.payTo,
      amount: first.amount,
      asset: first.asset,
      challengeNonce: asked?.challengeNonce ?? "",
      requiredStatements: asked?.requiredStatements ?? [],
    });
    const payment = await signWithKey(
      buildPayment({
        lockAccount: mandate.lockAccount,
        nonce: await env.nonce(mandate.lockAccount),
        expiry: Math.floor(Date.now() / 1000) + 55,
        sponsor: again.extra.feePayer,
        payTo: again.payTo,
        amount: again.amount,
        tokenId: again.asset,
        decimals: 6,
        memo: {
          mandateId,
          reqHash: await requirementHash(again),
          decisionId: fromHex(randomHex(32)),
        },
      }),
      KEY_INDEX.agent,
      agentKey,
    );
    const decision = await guardian.cosign({
      mandateId,
      paymentRequirements: again,
      partialSignedTx: toWire(payment),
      scopeBit: again.extra.cordonMandate?.scopeBit ?? 0,
      zkPresentation,
    });
    check(
      "A presentation replayed on another order is refused",
      !decision.approved && decision.rejectCode === "INVALID_CHALLENGE",
      decision.approved ? "approved" : `denied: ${decision.rejectCode}`,
    );
  }

  // --- the leaked key -----------------------------------------------------------------------
  for (const [attackType, layer, code] of [
    ["single_sig_transfer", "L1_NODE", null],
    ["update_credential_keys", "GUARDIAN_POLICY", "FORBIDDEN_TX_TYPE"],
  ] as const) {
    const attack = await guardian.attackLeakedKey({
      mandateId,
      attackerAddress: env.attacker,
      amount: EUR(50),
      attackType,
    });
    check(
      attackType === "single_sig_transfer"
        ? "Leaked agent key: a transfer with one signature is refused"
        : "Leaked agent key: changing the account's keys is refused",
      attack.blocked && attack.layer === layer && (code === null || attack.errorCode === code),
      `${attack.layer}: ${attack.errorCode}, balance still ${formatAmount(attack.lockAccountBalanceAfter)}`,
    );
  }

  // --- payees a mandate must not pay --------------------------------------------------------
  denied(
    "Prompt injection: a payee with no badge",
    await pay("/rogue/unverified", mandateId, agentKey),
    "RecipientNotEligible",
  );
  denied(
    "A merchant whose Agent Card changed after registration",
    await pay("/rogue/tampered-card", mandateId, agentKey),
    "CARD_HASH_MISMATCH",
  );
  denied(
    "A clone of Merchant A paid at another account",
    await pay("/rogue/sybil-clone", mandateId, agentKey),
    "PAYTO_WALLET_MISMATCH",
  );

  // --- the principal's part: sub-mandates, consent, the kill switch -------------------------
  if (!mock) {
    skip(
      "Sub-mandate, consent and kill switch",
      "they take the principal's wallet on a live backend",
    );
  } else {
    const child = await guardian.mockSubDelegate({
      parentId: mandateId,
      childAgentAccount: "",
      childAgentTokenId: env.subAgentTokenId,
      childCis4HolderKey: "",
      totalCap: EUR(10),
      maxPerTx: EUR(5),
      dailyLimit: EUR(10),
      humanConsentThreshold: EUR(5),
      expiry: mandate.expiry,
      allowedScopeMask: SCOPE.data,
      recipients: "Any",
      label: "Solana sub-agent",
    });
    check(
      "A sub-mandate of 10.00 for the Solana sub-agent",
      child.ok,
      child.ok ? "created" : child.rejectCode,
    );
    if (child.ok) {
      const childId = child.mandate.id;
      const childKey = child.leakedKeyDemo?.privKeyHex ?? "";
      paid(
        "The sub-agent buys the dataset under its own mandate",
        await pay("/merchant-a/dataset", childId, childKey),
      );
      denied(
        "The sub-agent may not buy what its mandate leaves out",
        await pay("/merchant-b/wine", childId, childKey, "POST"),
        "RecipientCategoryDenied",
      );
      const wider = await guardian.mockSubDelegate({
        parentId: childId,
        childAgentAccount: "",
        childAgentTokenId: env.subAgentTokenId,
        childCis4HolderKey: "",
        totalCap: EUR(20),
        maxPerTx: EUR(5),
        dailyLimit: EUR(10),
        humanConsentThreshold: EUR(5),
        expiry: mandate.expiry,
        allowedScopeMask: SCOPE.data,
        recipients: "Any",
      });
      check(
        "The sub-agent may not delegate more than it has",
        !wider.ok && wider.rejectCode === "AttenuationViolation",
        wider.ok ? "created" : wider.rejectCode,
      );

      const large = await pay("/merchant-b/premium-case", mandateId, agentKey);
      denied("A purchase of 18.00 waits for a person", large, "HumanConsentRequired");
      if (large.status === "denied" && large.intentHash !== undefined) {
        await guardian.approveConsent(large.intentHash, randomHex(32));
        paid(
          "The same purchase goes through once approved",
          await pay("/merchant-b/premium-case", mandateId, agentKey),
        );
      }
      denied(
        "A purchase above what is left of the mandate",
        await pay("/merchant-b/wine", mandateId, agentKey, "POST"),
        "TotalCapExceeded",
      );

      await guardian.revoke(mandateId, { revokeTxHash: randomHex(32) });
      denied(
        "After the kill switch the orchestrator pays nothing",
        await pay("/merchant-a/dataset", mandateId, agentKey),
        "MandateOrAncestorRevoked",
      );
      denied(
        "Nor does the sub-agent below it",
        await pay("/merchant-a/dataset", childId, childKey),
        "MandateOrAncestorRevoked",
      );
      denied(
        "And its credential proves nothing to Merchant B",
        await pay("/merchant-b/wine", mandateId, agentKey, "POST"),
        "CREDENTIAL_REVOKED",
      );
    }
  }

  // --- the audit log ------------------------------------------------------------------------
  const { entries } = await guardian.audit({ mandateId, limit: 200 });
  const blocked = entries.find((entry) => entry.reason === "CARD_HASH_MISMATCH");
  if (blocked === undefined) {
    check("The blocked attack is in the audit log", false, "no such entry");
  } else {
    const anchor = await guardian.anchorAudit();
    const proof = await guardian.auditProof(blocked.seq);
    const forged = { ...proof, entry: { ...proof.entry, entryHash: anchor.merkleRoot } };
    check(
      "The blocked attack's inclusion proof verifies, and a forged entry's does not",
      proof.merkleRoot === anchor.merkleRoot &&
        (await verifyAuditProof(proof)) &&
        !(await verifyAuditProof(forged)),
      `entry ${blocked.seq} of ${anchor.entryCount} under root ${anchor.merkleRoot.slice(0, 12)}`,
    );
  }

  const exported = await guardian.pllExport(mandateId);
  check(
    "The mandate exports as a Protocol 11 lock",
    exported.lockConfigV0.version === 0 && exported.lockConfigV0.variant === "simpleV0",
    `LockConfigV0, ${exported.cborHex.length / 2} bytes of CBOR`,
  );
  return checks;
}

async function main() {
  const inProcess = process.argv.includes("--mock");
  const stack = await mockStack();
  const guardian = inProcess
    ? stack.guardian
    : new GuardianClient({ baseUrl: process.env["GUARDIAN_URL"] ?? "http://localhost:4001" });
  const mandateId = process.env["DEMO_MANDATE_ID"];
  const agentKeyHex = process.env["DEMO_AGENT_K2_PRIVKEY_HEX"];
  const checks = await runDemo({
    guardian,
    merchantsUrl: inProcess
      ? stack.registry.origin
      : (process.env["MERCHANTS_URL"] ?? "http://localhost:4010"),
    fetch: inProcess ? stack.fetch : fetch,
    nonce: await nonceFor(guardian, process.env["CCD_GRPC_ENDPOINT"]),
    attacker: stack.registry.attacker,
    subAgentTokenId: stack.registry.agents["subagent-sol"].tokenId,
    ...(mandateId && agentKeyHex ? { live: { mandateId: Number(mandateId), agentKeyHex } } : {}),
  });
  const failed = checks.filter((c) => !c.ok).length;
  console.log(`\n${checks.length - failed} of ${checks.length} checks passed`);
  process.exit(failed === 0 ? 0 : 1);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  await main();
}
