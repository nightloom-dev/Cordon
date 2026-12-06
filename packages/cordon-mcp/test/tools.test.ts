/** The six tools through a real MCP client, on the mock backend, in one process. */
import { SCOPE } from "@cordon/sdk";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { expect, it } from "vitest";
import { mockStack } from "../../../scripts/stack.ts";
import { createServer } from "../src/index.ts";

it("lets an MCP client spend under a mandate, and only within it", async () => {
  const stack = await mockStack();
  const created = await stack.guardian.mockCreateMandate({
    principalAccount: "",
    totalCap: "50000000",
    maxPerTx: "20000000",
    dailyLimit: "50000000",
    humanConsentThreshold: "15000000",
    expiry: new Date(Date.now() + 86_400_000).toISOString(),
    allowedScopeMask: SCOPE.data | SCOPE.regulatedGoods,
    maxDepth: 2,
    requireVerifiedMerchant: true,
  });
  const mandateId = created.mandate.id;
  const server = createServer({
    guardian: stack.guardian,
    agentKeyHex: created.leakedKeyDemo?.privKeyHex ?? "",
    nonce: (account) => stack.guardian.mockNonce(account),
    // No registry answers in the test: the tool has to say so, not guess.
    registryUrl: "http://registry.invalid",
    fetch: async (input, init) =>
      String(input).startsWith("http://registry.invalid")
        ? new Response("{}", { status: 404 })
        : stack.fetch(input, init),
  });
  const client = new Client({ name: "test", version: "0" });
  const [near, far] = InMemoryTransport.createLinkedPair();
  await Promise.all([server.connect(far), client.connect(near)]);
  const call = async (name: string, args: Record<string, unknown>) => {
    const result = await client.callTool({ name, arguments: args });
    return JSON.parse((result.content as { text: string }[])[0]?.text ?? "null");
  };
  const at = (path: string) => `${stack.registry.origin}${path}`;

  expect((await client.listTools()).tools.map((tool) => tool.name)).toEqual([
    "cordon_get_mandate",
    "cordon_verify_merchant",
    "cordon_pay_x402",
    "cordon_sub_delegate",
    "cordon_request_consent",
    "cordon_get_audit_proof",
  ]);

  expect(
    await call("cordon_pay_x402", { url: at("/merchant-a/dataset"), mandateId }),
  ).toMatchObject({
    status: "paid",
    amount: "2000000",
    data: { merchant: "Verified Data Desk" },
  });
  expect(await call("cordon_get_mandate", { mandateId })).toMatchObject({
    spent: "2.00 EUDemo",
    available: "48.00 EUDemo",
    lockAccountCcd: "0",
  });
  expect(await call("cordon_pay_x402", { url: at("/rogue/sybil-clone"), mandateId })).toMatchObject(
    {
      status: "denied",
      rejectCode: "PAYTO_WALLET_MISMATCH",
    },
  );

  const parked = await call("cordon_request_consent", {
    mandateId,
    url: at("/merchant-b/premium-case"),
    amount: "18000000",
    reason: "a gift for the team",
  });
  expect(parked).toMatchObject({ parked: true });
  await stack.guardian.approveConsent(parked.intentHash, "00".repeat(32));
  expect(
    await call("cordon_pay_x402", { url: at("/merchant-b/premium-case"), mandateId }),
  ).toMatchObject({
    status: "paid",
  });

  const child = await call("cordon_sub_delegate", {
    parentMandateId: mandateId,
    childAgentTokenId: 9002,
    childAgentAccount: "",
    totalCap: "40000000",
    maxPerTx: "5000000",
    scopeMask: SCOPE.data,
    expiryIso: created.mandate.expiry,
  });
  expect(child).toMatchObject({ ok: false, rejectCode: "AttenuationViolation" });

  expect(
    await call("cordon_verify_merchant", { badgeOrUrl: at("/merchant-a/dataset") }),
  ).toMatchObject({
    verified: false,
    reason: "the Agent Registry knows no such badge",
  });

  await stack.guardian.anchorAudit();
  expect(await call("cordon_get_audit_proof", { seq: 2 })).toMatchObject({
    inclusionVerified: true,
    entry: { decision: "DENY", reason: "PAYTO_WALLET_MISMATCH" },
  });
});

it("on the live network, sends sub_delegate as the parent's agent and registers the child", async () => {
  const ORCHESTRATOR = "2xBpaHottqhwFZURMZW4uZduQvpxNDSy46iXMYs9kceNGaPpZX";
  const SUBAGENT = "2y57FyMyqAfY7X1SuSWJ5VMt1Z3ZgxbKt9w5mGoTwqA7YcpbXr";
  const LOCK = "2xdTv8awN1BjgYEw8W1BVXVtiEwG2b29U8KoZQqJrDuEqddseE";
  const HOLDER = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
  const stack = await mockStack();
  const tomorrow = new Date(Date.now() + 86_400_000).toISOString();
  const parent = { id: 1, agentAccount: ORCHESTRATOR, lockAccount: LOCK };
  // Any mandate view will do for the Guardian's answer: the test checks what is sent.
  const child = await stack.guardian.mockCreateMandate({
    principalAccount: "",
    totalCap: "10000000",
    maxPerTx: "5000000",
    dailyLimit: "10000000",
    humanConsentThreshold: "5000000",
    expiry: tomorrow,
    allowedScopeMask: SCOPE.data,
    maxDepth: 1,
    requireVerifiedMerchant: true,
  });
  const sent: { keyExport: string; parameter: Record<string, unknown> }[] = [];
  const registered: unknown[] = [];
  let refuse = false;
  const guardian = {
    health: async () => ({ mock: false, contracts: { cordonMandate: "<9,0>" } }),
    mandate: async () => ({ mandate: parent }),
    registerLocal: async (body: unknown) => {
      registered.push(body);
      return { mandate: child.mandate };
    },
  } as unknown as typeof stack.guardian;
  const input = {
    parentMandateId: 1,
    childAgentTokenId: 8,
    childAgentAccount: SUBAGENT,
    totalCap: "10000000",
    maxPerTx: "5000000",
    scopeMask: SCOPE.data,
    expiryIso: tomorrow,
  };
  const context = {
    guardian,
    agentKeyHex: "",
    nonce: async () => 0n,
    registryUrl: "http://registry.invalid",
    agentKeys: new Map([
      [ORCHESTRATOR, "orchestrator export"],
      [SUBAGENT, "subagent export"],
    ]),
    readKeyExport: (json: string) => ({
      address: "",
      verifyKey: json === "subagent export" ? HOLDER : "",
    }),
    callMandate: async (
      keyExport: string,
      _contract: string,
      _entrypoint: string,
      parameter: object,
    ) => {
      sent.push({ keyExport, parameter: parameter as Record<string, unknown> });
      return refuse
        ? { txHash: "ab".repeat(32), rejectCode: "AttenuationViolation", events: [] }
        : {
            txHash: "cd".repeat(32),
            rejectCode: null,
            events: [{ SubMandateCreated: { mandate_id: 4n } }],
          };
    },
  };
  const { subDelegate } = await import("../src/tools.ts");

  expect(await subDelegate(context, input)).toMatchObject({ ok: true, txHash: "cd".repeat(32) });
  expect(sent[0]?.keyExport).toBe("orchestrator export");
  expect(sent[0]?.parameter).toMatchObject({ parent_id: 1, child_cis4_holder_key: HOLDER });
  expect(registered).toEqual([
    { createTxHash: "cd".repeat(32), mandateId: 4, lockAccount: LOCK, agentPubKey: HOLDER },
  ]);

  refuse = true;
  expect(await subDelegate(context, { ...input, totalCap: "20000000" })).toEqual({
    ok: false,
    rejectCode: "AttenuationViolation",
    txHash: "ab".repeat(32),
  });
  expect(registered).toHaveLength(1);
  expect(await subDelegate({ ...context, agentKeys: new Map() }, input)).toMatchObject({
    ok: false,
    rejectCode: "NoAgentKey",
  });
});
