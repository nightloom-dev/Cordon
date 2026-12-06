/**
 * The principal's calls to the `cordon_mandate` contract, as a wallet sends them: each
 * parameter in the JSON form the contract's schema reads, and the schema to read it with.
 * On the simulated chain the Guardian makes these calls itself; on testnet the principal's
 * wallet signs them.
 */
import type { CreateMandateParams, SubDelegateParams } from "./types.ts";
import { canonicalJson, sha256, toHex } from "./wire.ts";

/**
 * Each entrypoint's parameter schema, base64, from
 * `contracts/cordon-mandate/concordium-out/cordon_mandate_schema.json` (a test keeps them equal).
 */
export const MANDATE_PARAMETER_SCHEMAS = {
  create_mandate:
    "FAAQAAAADAAAAGxvY2tfYWNjb3VudAsNAAAAYWdlbnRfYWNjb3VudAsOAAAAYWdlbnRfdG9rZW5faWQFDwAAAGNpczRfaG9sZGVyX2tleR4gAAAAEAAAAGFsbG93ZWRfdG9rZW5faWQWAgkAAAB0b3RhbF9jYXAFCgAAAG1heF9wZXJfdHgFCwAAAGRhaWx5X2xpbWl0BRcAAABodW1hbl9jb25zZW50X3RocmVzaG9sZAUGAAAAZXhwaXJ5DQkAAABtYXhfZGVwdGgCEgAAAGFsbG93ZWRfc2NvcGVfbWFzawUKAAAAcmVjaXBpZW50cxUCAAAAAwAAAEFueQIHAAAATGltaXRlZAEBAAAAEAILGQAAAHJlcXVpcmVfdmVyaWZpZWRfbWVyY2hhbnQBEwAAAGNvbnNlbnRfYW5jaG9yX2hhc2geIAAAAA8AAAB2YWFfYW5jaG9yX2hhc2geIAAAAA==",
  sub_delegate:
    "FAALAAAACQAAAHBhcmVudF9pZAUTAAAAY2hpbGRfYWdlbnRfYWNjb3VudAsUAAAAY2hpbGRfYWdlbnRfdG9rZW5faWQFFQAAAGNoaWxkX2NpczRfaG9sZGVyX2tleR4gAAAACQAAAHRvdGFsX2NhcAUKAAAAbWF4X3Blcl90eAULAAAAZGFpbHlfbGltaXQFFwAAAGh1bWFuX2NvbnNlbnRfdGhyZXNob2xkBQYAAABleHBpcnkNEgAAAGFsbG93ZWRfc2NvcGVfbWFzawUKAAAAcmVjaXBpZW50cxUCAAAAAwAAAEFueQIHAAAATGltaXRlZAEBAAAAEAIL",
  approve_consent: "FAABAAAACwAAAGludGVudF9oYXNoHiAAAAA=",
  revoke_branch: "FAABAAAACgAAAG1hbmRhdGVfaWQF",
} as const;

/** The contract's `CordonError`, every entrypoint's: code -1 is the first variant. */
export const MANDATE_ERROR_SCHEMA =
  "FRkAAAAMAAAAVW5hdXRob3JpemVkAg8AAABNYW5kYXRlTm90Rm91bmQCFQAAAExvY2tTZW5kTm90QXV0aG9yaXplZAIVAAAATG9ja1Rva2VuTm90UGVybWl0dGVkAhgAAABMb2NrUmVsZWFzZU5vdEF1dGhvcml6ZWQCFwAAAExvY2tDYW5jZWxOb3RBdXRob3JpemVkAgsAAABMb2NrRXhwaXJlZAISAAAAUGVyVHhMaW1pdEV4Y2VlZGVkAhIAAABEYWlseUxpbWl0RXhjZWVkZWQCEAAAAFRvdGFsQ2FwRXhjZWVkZWQCFAAAAFJlY2lwaWVudE5vdEVsaWdpYmxlAhcAAABSZWNpcGllbnRDYXRlZ29yeURlbmllZAIYAAAATWFuZGF0ZU9yQW5jZXN0b3JSZXZva2VkAhQAAABBdHRlbnVhdGlvblZpb2xhdGlvbgIQAAAATWF4RGVwdGhFeGNlZWRlZAIUAAAASHVtYW5Db25zZW50UmVxdWlyZWQCGAAAAENvbnNlbnROb3RGb3VuZE9yRXhwaXJlZAITAAAARHVwbGljYXRlRGVjaXNpb25JZAIRAAAAQ2lzODAwNENhbGxGYWlsZWQCCwAAAFBhcnNlUGFyYW1zAgcAAABMb2dGdWxsAgwAAABMb2dNYWxmb3JtZWQCDQAAAEludmFsaWRQYXJhbXMCCgAAAE5vdFJldm9rZWQCEAAAAEFscmVhZHlSZWNsYWltZWQC";

/** The contract's `CordonEvent`, as its calls log it. */
export const MANDATE_EVENT_SCHEMA =
  "FQgAAAAOAAAATWFuZGF0ZUNyZWF0ZWQBAQAAABQABwAAAAoAAABtYW5kYXRlX2lkBQ4AAAByb290X3ByaW5jaXBhbAsMAAAAbG9ja19hY2NvdW50Cw0AAABhZ2VudF9hY2NvdW50Cw4AAABhZ2VudF90b2tlbl9pZAUJAAAAdG90YWxfY2FwBQYAAABleHBpcnkNEQAAAFN1Yk1hbmRhdGVDcmVhdGVkAQEAAAAUAAYAAAAKAAAAbWFuZGF0ZV9pZAUJAAAAcGFyZW50X2lkBQ0AAABhZ2VudF9hY2NvdW50Cw4AAABhZ2VudF90b2tlbl9pZAUJAAAAdG90YWxfY2FwBQUAAABkZXB0aAIQAAAAQ29uc2VudFJlcXVlc3RlZAEBAAAAFAAFAAAACwAAAGludGVudF9oYXNoHiAAAAAKAAAAbWFuZGF0ZV9pZAUGAAAAcGF5X3RvCwYAAABhbW91bnQFCgAAAGV4cGlyZXNfYXQNDwAAAENvbnNlbnRBcHByb3ZlZAEBAAAAFAADAAAACwAAAGludGVudF9oYXNoHiAAAAAKAAAAbWFuZGF0ZV9pZAUKAAAAZXhwaXJlc19hdA0MAAAARHJhd1JlY29yZGVkAQEAAAAUAAUAAAAKAAAAbWFuZGF0ZV9pZAULAAAAZGVjaXNpb25faWQeIAAAAAYAAABhbW91bnQFBwAAAHR4X2hhc2geIAAAAAYAAABwYXlfdG8LDQAAAEJyYW5jaFJldm9rZWQBAQAAABQAAwAAAAoAAABtYW5kYXRlX2lkBQoAAAByZXZva2VkX2F0DQoAAAByZXZva2VkX2J5Cw8AAABCdWRnZXRSZWNsYWltZWQBAQAAABQAAwAAAAgAAABjaGlsZF9pZAUJAAAAcGFyZW50X2lkBQYAAABhbW91bnQFEQAAAEF1ZGl0Um9vdEFuY2hvcmVkAQEAAAAUAAMAAAAFAAAAZXBvY2gFCwAAAG1lcmtsZV9yb290HiAAAAALAAAAZW50cnlfY291bnQF";

export type MandateEntrypoint = keyof typeof MANDATE_PARAMETER_SCHEMAS;

/** The contract's name in a receive name: `cordon_mandate.<entrypoint>`. */
export const MANDATE_CONTRACT_NAME = "cordon_mandate";

/** What the testnet bootstrap set up for the demo, which the principal's terms don't name. */
export interface MandateSetup {
  /** The principal: the wallet's account that signs `create_mandate`. */
  readonly principalAccount: string;
  /** The lock account, 4 keys and threshold 2, that holds the stablecoin. */
  readonly lockAccount: string;
  /** The agent's account and its token in the CIS-8004 registry. */
  readonly agentAccount: string;
  readonly agentTokenId: number;
  /** The agent's key `k2` (index 2 of the lock account), hex: the CIS-4 credential's holder. */
  readonly agentHolderKey: string;
  /** The stablecoin the mandate spends, `EUDemo` on testnet. */
  readonly tokenId: string;
  /** The `VAA` transaction of the principal's Verify & Access, when there is one. */
  readonly vaaTxHash?: string | null;
}

type Recipients = { readonly Any: readonly [] } | { readonly Limited: readonly [string[]] };

const ZERO_HASH = "00".repeat(32);

function recipients(value: CreateMandateParams["recipients"]): Recipients {
  if (value === undefined || value === "Any") {
    return { Any: [] };
  }
  return { Limited: [[...value.Limited]] };
}

/** An ISO time as the schema's `Timestamp`: RFC 3339 in UTC, to the millisecond. */
function timestamp(iso: string): string {
  const ms = Date.parse(iso);
  if (Number.isNaN(ms)) {
    throw new Error(`expiry is not a time: ${iso}`);
  }
  return new Date(ms).toISOString();
}

function amount(name: string, value: string): number {
  const n = Number(value);
  if (!Number.isSafeInteger(n) || n < 0) {
    throw new Error(`${name} must be a whole number of token units: ${value}`);
  }
  return n;
}

function hash32(name: string, hex: string): string {
  if (!/^[0-9a-f]{64}$/i.test(hex)) {
    throw new Error(`${name} must be 32 bytes of hex`);
  }
  return hex.toLowerCase();
}

/**
 * The hash of the consent the principal gives, as the Guardian anchors it: SHA-256 of the
 * canonical JSON of the terms that bind the agent.
 */
export async function consentDigest(
  terms: CreateMandateParams,
  setup: MandateSetup,
): Promise<string> {
  return toHex(
    await sha256(
      canonicalJson({
        type: "CordonHumanConsent/v1",
        principal: setup.principalAccount,
        lockAccount: setup.lockAccount,
        agentTokenId: setup.agentTokenId,
        totalCap: terms.totalCap,
        maxPerTx: terms.maxPerTx,
        humanConsentThreshold: terms.humanConsentThreshold,
        scopeMask: terms.allowedScopeMask,
        token: setup.tokenId,
      }),
    ),
  );
}

/** `create_mandate`'s parameter: the principal's terms on the demo's lock account and agent. */
export async function createMandateParameter(terms: CreateMandateParams, setup: MandateSetup) {
  return {
    lock_account: setup.lockAccount,
    agent_account: setup.agentAccount,
    agent_token_id: setup.agentTokenId,
    cis4_holder_key: hash32("agentHolderKey", setup.agentHolderKey),
    allowed_token_id: setup.tokenId,
    total_cap: amount("totalCap", terms.totalCap),
    max_per_tx: amount("maxPerTx", terms.maxPerTx),
    daily_limit: amount("dailyLimit", terms.dailyLimit),
    human_consent_threshold: amount("humanConsentThreshold", terms.humanConsentThreshold),
    expiry: timestamp(terms.expiry),
    max_depth: terms.maxDepth,
    allowed_scope_mask: terms.allowedScopeMask,
    recipients: recipients(terms.recipients),
    require_verified_merchant: terms.requireVerifiedMerchant,
    consent_anchor_hash: await consentDigest(terms, setup),
    vaa_anchor_hash: hash32("vaaTxHash", setup.vaaTxHash ?? ZERO_HASH),
  };
}

/** `sub_delegate`'s parameter. */
export function subDelegateParameter(p: SubDelegateParams) {
  return {
    parent_id: p.parentId,
    child_agent_account: p.childAgentAccount,
    child_agent_token_id: p.childAgentTokenId,
    child_cis4_holder_key: hash32("childCis4HolderKey", p.childCis4HolderKey),
    total_cap: amount("totalCap", p.totalCap),
    max_per_tx: amount("maxPerTx", p.maxPerTx),
    daily_limit: amount("dailyLimit", p.dailyLimit),
    human_consent_threshold: amount("humanConsentThreshold", p.humanConsentThreshold),
    expiry: timestamp(p.expiry),
    allowed_scope_mask: p.allowedScopeMask,
    recipients: recipients(p.recipients),
  };
}

/** `approve_consent`'s parameter: the intent the principal lets through. */
export function approveConsentParameter(intentHash: string) {
  return { intent_hash: hash32("intentHash", intentHash) };
}

/** `revoke_branch`'s parameter: the mandate whose branch stops, with everything below it. */
export function revokeBranchParameter(mandateId: number) {
  return { mandate_id: mandateId };
}

/** A contract address as the Guardian reports it, `<index,subindex>`. */
export function parseContractAddress(text: string): { index: bigint; subindex: bigint } {
  const match = /^<\s*(\d+)\s*,\s*(\d+)\s*>$/.exec(text.trim());
  if (match === null) {
    throw new Error(`not a contract address: ${text}`);
  }
  return { index: BigInt(match[1] as string), subindex: BigInt(match[2] as string) };
}
