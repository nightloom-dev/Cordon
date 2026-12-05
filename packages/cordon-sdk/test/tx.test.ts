/**
 * The payment transaction and its wire formats. The keys are RFC 8032's first test vector
 * and its neighbours: public test keys, never an account's.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { AccountAddress } from "@concordium/web-sdk";
import { describe, expect, it } from "vitest";
import {
  buildPayment,
  canonicalJson,
  decodeHeader,
  encodeHeader,
  formatAmount,
  fromHex,
  KEY_INDEX,
  merkleRootFromProof,
  merkleTree,
  type PaymentRequirement,
  readPayment,
  requirementHash,
  sha256,
  signDigest,
  signWithKey,
  toHex,
  toWire,
  verifyAuditProof,
  withSenderSignatures,
  zkChallenge,
} from "../src/index.ts";

// Public test keys: the secret keys of RFC 8032, section 7.1, tests 1 and 2. They guard nothing.
const AGENT_KEY = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const GUARDIAN_KEY = "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb";
const account = (byte: number) =>
  AccountAddress.fromBuffer(new Uint8Array(32).fill(byte).buffer).address;
const [LOCK, SPONSOR, MERCHANT] = [account(1), account(2), account(3)] as [string, string, string];

const requirement: PaymentRequirement = {
  scheme: "exact",
  network: "ccd:4221332d34e1694168c2a0c0b3fd0f27",
  amount: "12000000",
  asset: "EUDemo",
  payTo: MERCHANT,
  maxTimeoutSeconds: 60,
  extra: {
    feePayer: SPONSOR,
    cordonMandate: {
      merchantBadge: "Mf22soLh1NuZYFgBK8iSs",
      merchantTokenId: 1822,
      scopeBit: 2,
      challengeNonce: "9f86d081884c7d659a2feaa0c55ad015",
      requiredStatements: [
        { attribute: "principalAgeOver18", eq: true },
        { attribute: "principalEuResident", eq: true },
      ],
    },
  },
};

async function payment() {
  return buildPayment({
    lockAccount: LOCK,
    nonce: 7n,
    expiry: 1_796_574_120,
    sponsor: SPONSOR,
    payTo: MERCHANT,
    amount: requirement.amount,
    tokenId: "EUDemo",
    decimals: 6,
    memo: {
      mandateId: 1,
      reqHash: await requirementHash(requirement),
      decisionId: new Uint8Array(32).fill(0xbb),
    },
  });
}

describe("the payment transaction", () => {
  it("is one sponsored token transfer that reads back as it was built", async () => {
    const signed = await signWithKey(await payment(), KEY_INDEX.agent, AGENT_KEY);
    const wire = toWire(signed);
    expect(wire.header).toMatchObject({
      sender: LOCK,
      nonce: 7,
      numSignatures: 2,
      sponsor: { account: SPONSOR, numSignatures: 1 },
    });
    expect(Object.keys(wire.signatures.sender["0"] ?? {})).toEqual(["2"]);
    const facts = readPayment(JSON.parse(JSON.stringify(wire)));
    expect(facts).toMatchObject({
      sender: LOCK,
      sponsor: SPONSOR,
      nonce: 7n,
      expiry: 1_796_574_120,
      tokenId: "EUDemo",
      payTo: MERCHANT,
      amount: "12000000",
      decimals: 6,
      digestHex: toHex(signDigest(signed)),
    });
    expect(facts.memo.mandateId).toBe(1);
    expect(toHex(facts.memo.reqHash)).toBe(toHex(await requirementHash(requirement)));
  });

  it("takes the Guardian's signature beside the agent's, over the same digest", async () => {
    const unsigned = await payment();
    const agent = await signWithKey(unsigned, KEY_INDEX.agent, AGENT_KEY);
    const guardian = toWire(await signWithKey(unsigned, KEY_INDEX.guardian, GUARDIAN_KEY));
    const both = toWire(withSenderSignatures(agent, guardian.signatures.sender));
    expect(Object.keys(both.signatures.sender["0"] ?? {})).toEqual(["2", "3"]);
    expect(toHex(signDigest(agent))).toBe(readPayment(both).digestHex);
  });

  it("matches the vector the Rust services can check themselves against", async () => {
    const signed = toWire(await signWithKey(await payment(), KEY_INDEX.agent, AGENT_KEY));
    const vector = {
      requirement,
      requirementCanonicalJson: canonicalJson(requirement),
      reqHashHex: toHex(await requirementHash(requirement)),
      agentPublicKeyHex: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
      signedTransaction: signed,
      signDigestHex: readPayment(signed).digestHex,
    };
    const file = new URL("./fixtures/payment-vector.json", import.meta.url);
    const text = `${JSON.stringify(vector, null, 2)}\n`;
    if (process.env["CORDON_UPDATE_VECTORS"] === "1") {
      writeFileSync(file, text);
    }
    expect(readFileSync(file, "utf8")).toBe(text);
  });
});

describe("wire helpers", () => {
  it("hash a requirement by its canonical JSON, whatever the order of its keys", async () => {
    const shuffled = JSON.parse(JSON.stringify(requirement, Object.keys(requirement).reverse()));
    expect(canonicalJson({ b: 1, a: [true, null, "x"] })).toBe('{"a":[true,null,"x"],"b":1}');
    expect(toHex(await requirementHash({ ...shuffled, extra: requirement.extra }))).toBe(
      toHex(await requirementHash(requirement)),
    );
  });

  it("bind a challenge to the merchant, the payee, the amount and the nonce", async () => {
    const order = {
      merchantOrigin: "https://wine.example",
      payTo: MERCHANT,
      amount: "12000000",
      asset: "EUDemo",
      challengeNonce: "9f86d081884c7d659a2feaa0c55ad015",
    };
    const challenge = toHex(await zkChallenge(order));
    expect(challenge).toBe(
      toHex(
        await sha256(
          `cordon:zkp:v1|https://wine.example|${MERCHANT}|12000000|EUDemo|9f86d081884c7d659a2feaa0c55ad015`,
        ),
      ),
    );
    expect(toHex(await zkChallenge({ ...order, amount: "18000000" }))).not.toBe(challenge);
  });

  it("carry a payload through a header, and say an amount for people", () => {
    expect(decodeHeader(encodeHeader({ x402Version: 2, note: "é" }))).toEqual({
      x402Version: 2,
      note: "é",
    });
    expect(() => decodeHeader("not base64 json")).toThrow(TypeError);
    expect(formatAmount("12000000")).toBe("12.00");
    expect(formatAmount("1999999")).toBe("1.99");
    expect(toHex(fromHex("00ff10"))).toBe("00ff10");
  });
});

describe("the audit log's Merkle proofs", () => {
  it("lead every leaf of a tree to its root, and no other leaf", async () => {
    const leaves = await Promise.all(
      ["a", "b", "c", "d", "e"].map(async (entry) => toHex(await sha256(entry))),
    );
    const { root, proofs } = await merkleTree(leaves);
    for (const [index, leaf] of leaves.entries()) {
      expect(await merkleRootFromProof(leaf, proofs[index] ?? [])).toBe(root);
    }
    const entry = { entryHash: leaves[1] } as Parameters<typeof verifyAuditProof>[0]["entry"];
    const proof = {
      entry,
      merkleRoot: root,
      proof: proofs[1] ?? [],
      registerDataTxHash: "",
      verifiedOnChain: false,
    };
    expect(await verifyAuditProof(proof)).toBe(true);
    expect(
      await verifyAuditProof({ ...proof, entry: { ...entry, entryHash: leaves[2] as string } }),
    ).toBe(false);
    expect(await verifyAuditProof({ ...proof, entry: { ...entry, entryHash: "zz" } })).toBe(false);
  });
});
