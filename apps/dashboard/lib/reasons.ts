/** Why a payment was refused, for a person. The code stays beside it for whoever audits. */
const REASONS: Readonly<Record<string, string>> = {
  THRESHOLD_NOT_MET: "One key is not enough to move the money",
  FORBIDDEN_TX_TYPE: "Not a purchase: the co-signer signs nothing else",
  INVALID_SIGNATURE: "Not signed by the agent",
  REQUIREMENTS_MISMATCH: "Not the payment the merchant asked for",
  RecipientNotEligible: "The payee is not a verified merchant",
  BADGE_NOT_ACTIVE: "The merchant's verification was withdrawn",
  CARD_HASH_MISMATCH: "The merchant's public profile was altered",
  PAYTO_WALLET_MISMATCH: "Not the merchant's registered account",
  RecipientCategoryDenied: "Not a kind of purchase this agent may make",
  PerTxLimitExceeded: "Above the limit per purchase",
  DailyLimitExceeded: "Above today's limit",
  TotalCapExceeded: "Above what is left of the budget",
  HumanConsentRequired: "Held until you approve",
  MandateOrAncestorRevoked: "The agent was stopped",
  LockExpired: "The allowance has expired",
  LockTokenNotPermitted: "Not the currency of the allowance",
  MISSING_ZK_PRESENTATION: "The proof the shop asks for was missing",
  INVALID_CHALLENGE: "A proof made for another order",
  CREDENTIAL_REVOKED: "The agent's credential was withdrawn",
  DuplicateDecisionId: "A repeated request",
};

export function reasonFor(code: string): string {
  return REASONS[code] ?? code;
}
