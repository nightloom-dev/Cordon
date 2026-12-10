/**
 * The contract between Cordon's services (TECH_SPEC.md, sections 3.4 and 4): the x402 wire
 * formats and the JSON of `cordon-guardian` (:4001) and `cordon-facilitator` (:4002).
 *
 * Money is always a decimal string of atomic units (EUDemo and EURR have 6 decimals, so
 * "12000000" is 12.00), never a float.
 */

/** Concordium testnet, as CAIP-2. */
export const CORDON_NETWORK = "ccd:4221332d34e1694168c2a0c0b3fd0f27";
export const X402_VERSION = 2;

/** What a mandate may be spent on: bits of `allowedScopeMask`. */
export const SCOPE = { data: 1, regulatedGoods: 2, compute: 4 } as const;

/** The mandate contract's rejections (`cordon_mandate::CordonError`). */
export const CORDON_ERRORS = [
  "Unauthorized",
  "MandateNotFound",
  "LockSendNotAuthorized",
  "LockTokenNotPermitted",
  "LockReleaseNotAuthorized",
  "LockCancelNotAuthorized",
  "LockExpired",
  "PerTxLimitExceeded",
  "DailyLimitExceeded",
  "TotalCapExceeded",
  "RecipientNotEligible",
  "RecipientCategoryDenied",
  "MandateOrAncestorRevoked",
  "AttenuationViolation",
  "MaxDepthExceeded",
  "HumanConsentRequired",
  "ConsentNotFoundOrExpired",
  "DuplicateDecisionId",
  "Cis8004CallFailed",
] as const;
export type CordonError = (typeof CORDON_ERRORS)[number];

/** What the Guardian refuses before the contract is asked. */
export const GUARDIAN_ERRORS = [
  "FORBIDDEN_TX_TYPE",
  "INVALID_SIGNATURE",
  "REQUIREMENTS_MISMATCH",
  "BADGE_NOT_ACTIVE",
  "CARD_HASH_MISMATCH",
  "PAYTO_WALLET_MISMATCH",
  "INVALID_CHALLENGE",
  "CREDENTIAL_REVOKED",
  "MISSING_ZK_PRESENTATION",
] as const;
export type GuardianError = (typeof GUARDIAN_ERRORS)[number];
export type RejectCode = CordonError | GuardianError;

// --- x402 ---------------------------------------------------------------------------------

/** A statement about the principal a merchant asks proof of. */
export interface RequiredStatement {
  readonly attribute: "principalAgeOver18" | "principalEuResident" | "principalNotSanctioned";
  readonly eq: boolean;
}

/** Cordon's extension of an x402 requirement: who the merchant is and what it asks proof of. */
export interface CordonMandateExtension {
  /** The merchant's Verified by Concordium badge: its token address in the Agent Registry. */
  readonly merchantBadge: string;
  readonly merchantTokenId: number;
  readonly scopeBit: number;
  /** 32 hex characters, fresh for every 402: a presentation is bound to it. */
  readonly challengeNonce: string;
  readonly requiredStatements?: readonly RequiredStatement[];
}

/** One way to pay: an entry of `accepts`. */
export interface PaymentRequirement {
  readonly scheme: "exact";
  readonly network: string;
  readonly amount: string;
  readonly asset: string;
  readonly payTo: string;
  readonly maxTimeoutSeconds: number;
  readonly extra: {
    /** The account that sponsors the transaction's fee: the facilitator's. */
    readonly feePayer: string;
    readonly cordonMandate?: CordonMandateExtension;
  };
}

/** The body of `402 Payment Required`. */
export interface PaymentRequired {
  readonly x402Version: typeof X402_VERSION;
  readonly accepts: readonly PaymentRequirement[];
  readonly error?: string;
  readonly resource?: { readonly url: string; readonly description?: string };
}

/**
 * A sponsored (version 1) account transaction as `@concordium/web-sdk` writes it
 * (`Transaction.toJSON`), which is what the official x402 scheme for Concordium carries.
 * `payload.operations` is the CBOR of the token operations, in hex.
 */
export interface SignedTransactionJson {
  readonly version: 1;
  readonly header: {
    readonly sender: string;
    readonly nonce: number;
    readonly expiry: number;
    readonly executionEnergyAmount: number;
    readonly numSignatures: number;
    readonly sponsor: { readonly account: string; readonly numSignatures: number };
  };
  readonly payload: {
    readonly type: "tokenUpdate";
    readonly tokenId: string;
    readonly operations: string;
  };
  readonly signatures: {
    /** Credential index, then key index, then the Ed25519 signature in hex. */
    readonly sender: Readonly<Record<string, Readonly<Record<string, string>>>>;
    readonly sponsor?: Readonly<Record<string, Readonly<Record<string, string>>>>;
  };
}

/** A presentation of the delegation credential. Opaque to TypeScript: `cordon-zk` makes and checks it. */
export type ZkPresentation = Readonly<Record<string, unknown>>;

export interface CordonProof {
  readonly mandateId: number;
  readonly decisionId: string;
  readonly cis4HolderKey: string;
  readonly zkPresentation: ZkPresentation | null;
}

/** What the client sends back in `PAYMENT-SIGNATURE` (or `X-PAYMENT`), base64 of this JSON. */
export interface PaymentPayload {
  readonly x402Version: typeof X402_VERSION;
  readonly accepted: PaymentRequirement;
  readonly payload: {
    readonly signedTransaction: SignedTransactionJson;
    readonly cordonProof: CordonProof;
  };
}

// --- cordon-guardian (:4001) --------------------------------------------------------------

export type MandateStatus = "Active" | "Paused" | "Revoked";

export interface MandateView {
  readonly id: number;
  readonly parentId: number | null;
  readonly ancestorIds: readonly number[];
  readonly rootPrincipal: string;
  readonly lockAccount: string;
  readonly agentAccount: string;
  readonly agentTokenId: number;
  readonly cis4HolderKey: string;
  readonly allowedTokenId: string;
  readonly totalCap: string;
  readonly spent: string;
  readonly reservedToChildren: string;
  readonly maxPerTx: string;
  readonly dailyLimit: string;
  readonly dailySpent: string;
  readonly humanConsentThreshold: string;
  /** ISO 8601. */
  readonly expiry: string;
  readonly maxDepthRemaining: number;
  readonly allowedScopeMask: number;
  readonly recipients: "Any" | { readonly Limited: readonly string[] };
  readonly requireVerifiedMerchant: boolean;
  readonly status: MandateStatus;
  /** Revoked itself or through an ancestor. */
  readonly effectiveRevoked: boolean;
  /** What may still be drawn: the cap less what is spent and what children hold. */
  readonly available: string;
  /** The lock account's balances: the token's, and CCD, which stays at zero. */
  readonly pltBalance: string;
  readonly ccdBalance: string;
  readonly children: readonly MandateView[];
  /** A label for people: the agent's name from its Agent Card, when known. */
  readonly label?: string;
}

export interface PendingConsentView {
  readonly intentHash: string;
  readonly mandateId: number;
  readonly payTo: string;
  readonly merchantTokenId: number | null;
  readonly tokenId: string;
  readonly amount: string;
  readonly approved: boolean;
  readonly expiresAt: string;
  readonly reason?: string;
}

export interface AuditEntry {
  readonly seq: number;
  readonly decisionId: string;
  readonly mandateId: number;
  readonly lockAccount: string;
  readonly merchantTokenId: number | null;
  readonly payTo: string;
  readonly asset: string;
  readonly amount: string;
  readonly decision: "ALLOW" | "DENY";
  readonly reason: string;
  readonly txDigest: string;
  readonly prevHash: string;
  readonly entryHash: string;
  readonly createdAt: number;
}

export interface AuditAnchor {
  readonly epoch: number;
  readonly merkleRoot: string;
  readonly registerDataTxHash: string;
  readonly entryCount: number;
}

export interface MerkleStep {
  /** The side the sibling is on. */
  readonly position: "left" | "right";
  readonly hash: string;
}

export interface AuditProof {
  readonly entry: AuditEntry;
  readonly merkleRoot: string;
  readonly proof: readonly MerkleStep[];
  readonly registerDataTxHash: string;
  readonly verifiedOnChain: boolean;
}

export interface GuardianHealth {
  readonly ok: boolean;
  readonly network: string;
  readonly contracts: {
    readonly cordonMandate: string;
    readonly cis4: string;
    readonly cis8004: string;
    readonly cis8: string;
  };
  readonly sponsorAddress: string;
  readonly guardianPubKey: string;
  /** Set by the mock backend only: nothing it reports is on a chain. */
  readonly mock?: boolean;
  /** The Guardian opens demo sessions: a visitor needs no wallet (`demoSession*`). */
  readonly demoSessions?: boolean;
}

export interface CosignRequest {
  readonly mandateId: number;
  readonly paymentRequirements: PaymentRequirement;
  readonly partialSignedTx: SignedTransactionJson;
  readonly scopeBit: number;
  readonly zkPresentation?: ZkPresentation | null;
}

export type CosignResponse =
  | {
      readonly approved: true;
      readonly decisionId: string;
      readonly guardianSigHex: string;
      readonly fullSenderSignatures: SignedTransactionJson["signatures"]["sender"];
      readonly auditSeq: number;
    }
  | {
      readonly approved: false;
      readonly decisionId: string;
      readonly rejectCode: RejectCode;
      readonly reason: string;
      readonly auditSeq: number;
      readonly pendingConsent?: { readonly intentHash: string };
    };

export interface ZkProveRequest {
  readonly cis4HolderKey: string;
  readonly merchantOrigin: string;
  readonly payTo: string;
  readonly amount: string;
  readonly asset: string;
  readonly challengeNonce: string;
  readonly requiredStatements: readonly RequiredStatement[];
}

export interface AttackResult {
  readonly blocked: boolean;
  readonly layer: "L1_NODE" | "GUARDIAN_POLICY";
  readonly errorCode: string;
  readonly rawNodeError: string;
  readonly auditSeq: number;
  readonly lockAccountBalanceAfter: string;
}

export interface LockConfigV0 {
  readonly version: 0;
  readonly variant: "simpleV0";
  readonly holders: readonly string[];
  readonly roles: readonly { readonly account: string; readonly roles: readonly string[] }[];
  readonly tokens: readonly string[];
  readonly recipients: "Any" | { readonly Limited: readonly string[] };
  readonly expiry: string;
  readonly metadata: {
    readonly mandateId: number;
    readonly consentAnchorTx: string;
    readonly enhancedPredicateContract: string;
  };
}

/** The names of the Guardian's server-sent events. */
export const GUARDIAN_EVENTS = [
  "mandate_updated",
  "cosign_allow",
  "cosign_deny",
  "payment_settled",
  "consent_requested",
  "consent_approved",
  "branch_revoked",
  "audit_anchored",
  "attack_blocked",
] as const;
export type GuardianEventName = (typeof GUARDIAN_EVENTS)[number];
export interface GuardianEvent {
  readonly event: GuardianEventName;
  readonly data: Readonly<Record<string, unknown>>;
}

// --- cordon-facilitator (:4002) -----------------------------------------------------------

export interface VerifyResponse {
  readonly isValid: boolean;
  readonly invalidReason?: string;
  readonly payer?: string;
}

export interface SettleResponse {
  readonly success: boolean;
  readonly transaction?: string;
  readonly network: string;
  readonly payer?: string;
  readonly errorReason?: string;
  readonly explorerUrl?: string;
}

/** A sub-mandate's terms: never wider than its parent's. */
export interface SubDelegateParams {
  readonly parentId: number;
  readonly childAgentAccount: string;
  readonly childAgentTokenId: number;
  readonly childCis4HolderKey: string;
  readonly totalCap: string;
  readonly maxPerTx: string;
  readonly dailyLimit: string;
  readonly humanConsentThreshold: string;
  readonly expiry: string;
  readonly allowedScopeMask: number;
  readonly recipients: "Any" | { readonly Limited: readonly string[] };
  readonly label?: string;
}

/** A root mandate's terms. On the live network the principal's wallet sends them to the contract. */
export interface CreateMandateParams {
  readonly principalAccount: string;
  readonly totalCap: string;
  readonly maxPerTx: string;
  readonly dailyLimit: string;
  readonly humanConsentThreshold: string;
  /** ISO 8601. */
  readonly expiry: string;
  readonly allowedScopeMask: number;
  /** How many levels of sub-mandates may hang below. */
  readonly maxDepth: number;
  readonly requireVerifiedMerchant: boolean;
  readonly recipients?: "Any" | { readonly Limited: readonly string[] };
  readonly label?: string;
  /** The `VAA` transaction of the principal's Verify & Access, anchored in the mandate. */
  readonly vaaTxHash?: string;
}
