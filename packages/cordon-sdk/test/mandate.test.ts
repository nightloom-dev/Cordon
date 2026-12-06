/**
 * The principal's contract calls, as a wallet sends them: each parameter must be what the
 * contract's schema reads, byte for byte what the Rust services would write. The accounts are
 * 32 equal bytes each, the keys RFC 8032's public test vectors.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { deserializeTypeValue, Parameter, serializeTypeValue } from "@concordium/web-sdk";
import { describe, expect, it } from "vitest";
import {
  approveConsentParameter,
  type CreateMandateParams,
  consentDigest,
  createMandateParameter,
  MANDATE_ERROR_SCHEMA,
  MANDATE_EVENT_SCHEMA,
  MANDATE_PARAMETER_SCHEMAS,
  type MandateEntrypoint,
  parseContractAddress,
  revokeBranchParameter,
  subDelegateParameter,
} from "../src/index.ts";
import { mandateErrorName, readMandateEvent } from "../src/node.ts";

const contractSchema = JSON.parse(
  readFileSync(
    new URL(
      "../../../contracts/cordon-mandate/concordium-out/cordon_mandate_schema.json",
      import.meta.url,
    ),
    "utf8",
  ),
) as { entrypoints: Record<string, { parameter: string; error: string }>; event: string };

const PRINCIPAL = "2xBpaHottqhwFZURMZW4uZduQvpxNDSy46iXMYs9kceNGaPpZX";
const LOCK = "2xdTv8awN1BjgYEw8W1BVXVtiEwG2b29U8KoZQqJrDuEqddseE";
const AGENT = "2y57FyMyqAfY7X1SuSWJ5VMt1Z3ZgxbKt9w5mGoTwqA7YcpbXr";

const setup = {
  principalAccount: PRINCIPAL,
  lockAccount: LOCK,
  agentAccount: AGENT,
  agentTokenId: 7,
  agentHolderKey: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
  tokenId: "EUDemo",
  vaaTxHash: "ab".repeat(32),
};

const terms: CreateMandateParams = {
  principalAccount: PRINCIPAL,
  totalCap: "50000000",
  maxPerTx: "20000000",
  dailyLimit: "50000000",
  humanConsentThreshold: "15000000",
  expiry: "2026-12-13T00:00:00Z",
  allowedScopeMask: 3,
  maxDepth: 2,
  requireVerifiedMerchant: true,
};

// A copy as a plain ArrayBuffer: what the schema functions take.
const raw = (data: Uint8Array) => new Uint8Array(data).buffer;
const schema = (entrypoint: MandateEntrypoint) =>
  raw(Buffer.from(MANDATE_PARAMETER_SCHEMAS[entrypoint], "base64"));
const bytes = (entrypoint: MandateEntrypoint, value: unknown) =>
  Buffer.from(Parameter.toBuffer(serializeTypeValue(value, schema(entrypoint))));
const read = (entrypoint: MandateEntrypoint, data: Buffer) =>
  deserializeTypeValue(raw(data), schema(entrypoint)) as Record<string, unknown>;

describe("the mandate contract's parameters", () => {
  it("use the schemas the contract was built with", () => {
    for (const [name, schema] of Object.entries(MANDATE_PARAMETER_SCHEMAS)) {
      expect(contractSchema.entrypoints[name]?.parameter, name).toBe(schema);
    }
    for (const [name, entrypoint] of Object.entries(contractSchema.entrypoints)) {
      expect(entrypoint.error, name).toBe(MANDATE_ERROR_SCHEMA);
    }
    expect(contractSchema.event).toBe(MANDATE_EVENT_SCHEMA);
  });

  it("name the contract's refusals and read its events", () => {
    expect(mandateErrorName(-1)).toBe("Unauthorized");
    expect(mandateErrorName(-14)).toBe("AttenuationViolation");
    expect(mandateErrorName(-200)).toBe("error -200");
    const logged = Parameter.toBuffer(
      serializeTypeValue(
        {
          SubMandateCreated: [
            {
              mandate_id: 4,
              parent_id: 1,
              agent_account: AGENT,
              agent_token_id: 8,
              total_cap: 10000000,
              depth: 1,
            },
          ],
        },
        raw(Buffer.from(MANDATE_EVENT_SCHEMA, "base64")),
      ),
    );
    const event = readMandateEvent(logged);
    expect(String(event["SubMandateCreated"]?.["mandate_id"])).toBe("4");
  });

  it("read back as the terms the principal set", async () => {
    const parameter = await createMandateParameter(
      { ...terms, recipients: { Limited: [AGENT] } },
      setup,
    );
    const back = read("create_mandate", bytes("create_mandate", parameter));
    expect(back["lock_account"]).toBe(LOCK);
    expect(back["agent_account"]).toBe(AGENT);
    expect(back["allowed_token_id"]).toBe("EUDemo");
    expect(String(back["total_cap"])).toBe("50000000");
    expect(String(back["human_consent_threshold"])).toBe("15000000");
    expect(back["recipients"]).toEqual({ Limited: [[AGENT]] });
    expect(back["vaa_anchor_hash"]).toBe("ab".repeat(32));
    expect(back["consent_anchor_hash"]).toBe(await consentDigest(terms, setup));
  });

  it("serialize a sub-mandate, a consent and a revocation", () => {
    const child = subDelegateParameter({
      parentId: 1,
      childAgentAccount: AGENT,
      childAgentTokenId: 8,
      childCis4HolderKey: "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
      totalCap: "10000000",
      maxPerTx: "5000000",
      dailyLimit: "10000000",
      humanConsentThreshold: "5000000",
      expiry: "2026-12-13T00:00:00.000Z",
      allowedScopeMask: 1,
      recipients: "Any",
    });
    expect(read("sub_delegate", bytes("sub_delegate", child))["recipients"]).toEqual({ Any: [] });
    expect(bytes("approve_consent", approveConsentParameter("CD".repeat(32))).toString("hex")).toBe(
      "cd".repeat(32),
    );
    expect(bytes("revoke_branch", revokeBranchParameter(3)).toString("hex")).toBe(
      "0300000000000000",
    );
  });

  it("refuse what the contract could not read", async () => {
    await expect(createMandateParameter({ ...terms, totalCap: "1.5" }, setup)).rejects.toThrow(
      /whole number/,
    );
    await expect(
      createMandateParameter(terms, { ...setup, agentHolderKey: "abc" }),
    ).rejects.toThrow(/32 bytes/);
    expect(() => approveConsentParameter("zz")).toThrow(/32 bytes/);
    expect(parseContractAddress("<12345, 0>")).toEqual({ index: 12345n, subindex: 0n });
    expect(() => parseContractAddress("12345")).toThrow();
  });

  it("match the vector the Rust services can check themselves against", async () => {
    const parameter = await createMandateParameter(terms, setup);
    const vector = {
      setup,
      terms,
      consentDigestHex: await consentDigest(terms, setup),
      createMandateParameter: parameter,
      createMandateParameterHex: bytes("create_mandate", parameter).toString("hex"),
    };
    const file = new URL("./fixtures/mandate-vector.json", import.meta.url);
    const text = `${JSON.stringify(vector, null, 2)}\n`;
    if (process.env["CORDON_UPDATE_VECTORS"] === "1") {
      writeFileSync(file, text);
    }
    expect(readFileSync(file, "utf8")).toBe(text);
  });
});
