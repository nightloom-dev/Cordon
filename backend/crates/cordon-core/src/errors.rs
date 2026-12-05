//! Frozen reject-code vocabulary shared by the contract, the Guardian, the
//! Facilitator and the TypeScript side (TECH_SPEC §3.2 / §4.1).
//!
//! * Contract codes (`Unauthorized` … `AlreadyReclaimed`) mirror
//!   `cordon_mandate::CordonError`; their on-chain reject code is
//!   `-(position + 1)` (concordium-std `#[derive(Reject)]`).
//! * Guardian-layer codes (`FORBIDDEN_TX_TYPE`, `CARD_HASH_MISMATCH`, …) are
//!   produced off-chain by the co-signer before it ever touches `k3`.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! reject_codes {
    (
        contract { $($cv:ident = $cc:literal),* $(,)? }
        guardian { $($gv:ident => $gs:literal : $gcat:ident),* $(,)? }
    ) => {
        /// Every reason a payment or protocol action can be refused.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum RejectCode {
            $($cv,)*
            $(#[serde(rename = $gs)] $gv,)*
        }

        impl RejectCode {
            /// All codes, in declaration order.
            pub const ALL: &'static [RejectCode] = &[$(RejectCode::$cv,)* $(RejectCode::$gv,)*];

            /// Wire name (`"PerTxLimitExceeded"`, `"FORBIDDEN_TX_TYPE"`, …).
            pub fn as_str(&self) -> &'static str {
                match self {
                    $(RejectCode::$cv => stringify!($cv),)*
                    $(RejectCode::$gv => $gs,)*
                }
            }

            /// Parse a wire name.
            pub fn parse(s: &str) -> Option<Self> {
                match s {
                    $(stringify!($cv) => Some(RejectCode::$cv),)*
                    $($gs => Some(RejectCode::$gv),)*
                    _ => None,
                }
            }

            /// The on-chain reject code (`i32`) for contract-level codes.
            pub fn contract_code(&self) -> Option<i32> {
                match self {
                    $(RejectCode::$cv => Some($cc),)*
                    _ => None,
                }
            }

            /// Map an on-chain reject code of `cordon_mandate` back to a code.
            pub fn from_contract_code(code: i32) -> Option<Self> {
                match code {
                    $($cc => Some(RejectCode::$cv),)*
                    _ => None,
                }
            }

            /// The contract-level category this code belongs to. Guardian-layer
            /// codes are refinements of a contract category (e.g.
            /// `CARD_HASH_MISMATCH` is a `RecipientNotEligible`).
            pub fn category(&self) -> RejectCode {
                match self {
                    $(RejectCode::$cv => RejectCode::$cv,)*
                    $(RejectCode::$gv => RejectCode::$gcat,)*
                }
            }

            /// Whether this code is produced by the on-chain predicate.
            pub fn is_contract_code(&self) -> bool {
                self.contract_code().is_some()
            }
        }
    };
}

reject_codes! {
    contract {
        Unauthorized = -1,
        MandateNotFound = -2,
        LockSendNotAuthorized = -3,
        LockTokenNotPermitted = -4,
        LockReleaseNotAuthorized = -5,
        LockCancelNotAuthorized = -6,
        LockExpired = -7,
        PerTxLimitExceeded = -8,
        DailyLimitExceeded = -9,
        TotalCapExceeded = -10,
        RecipientNotEligible = -11,
        RecipientCategoryDenied = -12,
        MandateOrAncestorRevoked = -13,
        AttenuationViolation = -14,
        MaxDepthExceeded = -15,
        HumanConsentRequired = -16,
        ConsentNotFoundOrExpired = -17,
        DuplicateDecisionId = -18,
        Cis8004CallFailed = -19,
        ParseParams = -20,
        LogFull = -21,
        LogMalformed = -22,
        InvalidParams = -23,
        NotRevoked = -24,
        AlreadyReclaimed = -25,
    }
    guardian {
        // --- transaction shape (Guardian strict V1 parser) ---
        ForbiddenTxType => "FORBIDDEN_TX_TYPE" : LockSendNotAuthorized,
        MalformedTx => "MALFORMED_TX" : LockSendNotAuthorized,
        SenderMismatch => "SENDER_MISMATCH" : LockSendNotAuthorized,
        SponsorMismatch => "SPONSOR_MISMATCH" : LockSendNotAuthorized,
        ExpiryTooFar => "EXPIRY_TOO_FAR" : LockSendNotAuthorized,
        TxExpired => "TX_EXPIRED" : LockSendNotAuthorized,
        NonceMismatch => "NONCE_MISMATCH" : LockSendNotAuthorized,
        NonceBusy => "NONCE_BUSY" : LockSendNotAuthorized,
        AgentSignatureInvalid => "AGENT_SIGNATURE_INVALID" : Unauthorized,
        LockAccountMisconfigured => "LOCK_ACCOUNT_MISCONFIGURED" : LockSendNotAuthorized,
        // --- binding between the tx and the x402 requirements ---
        RequirementsMismatch => "REQUIREMENTS_MISMATCH" : InvalidParams,
        NetworkMismatch => "NETWORK_MISMATCH" : InvalidParams,
        MemoMismatch => "MEMO_MISMATCH" : InvalidParams,
        ScopeMismatch => "SCOPE_MISMATCH" : RecipientCategoryDenied,
        // --- CIS-8004 merchant badge (5 checks) ---
        BadgeMalformed => "BADGE_MALFORMED" : RecipientNotEligible,
        UntrustedRegistry => "UNTRUSTED_REGISTRY" : RecipientNotEligible,
        BadgeNotFound => "BADGE_NOT_FOUND" : RecipientNotEligible,
        BadgeRevoked => "BADGE_REVOKED" : RecipientNotEligible,
        CardFetchFailed => "CARD_FETCH_FAILED" : RecipientNotEligible,
        CardHashMismatch => "CARD_HASH_MISMATCH" : RecipientNotEligible,
        PaytoWalletMismatch => "PAYTO_WALLET_MISMATCH" : RecipientNotEligible,
        MerchantTokenMismatch => "MERCHANT_TOKEN_MISMATCH" : RecipientNotEligible,
        // --- CIS-4 / ZK delegation credential ---
        ZkPresentationRequired => "ZK_PRESENTATION_REQUIRED" : Unauthorized,
        ZkPresentationInvalid => "ZK_PRESENTATION_INVALID" : Unauthorized,
        InvalidChallenge => "INVALID_CHALLENGE" : Unauthorized,
        ChallengeReplayed => "CHALLENGE_REPLAYED" : Unauthorized,
        CredentialRevoked => "CREDENTIAL_REVOKED" : MandateOrAncestorRevoked,
        CredentialExpired => "CREDENTIAL_EXPIRED" : LockExpired,
        CredentialNotFound => "CREDENTIAL_NOT_FOUND" : Unauthorized,
        StatementNotSatisfied => "STATEMENT_NOT_SATISFIED" : Unauthorized,
        // --- funds / settlement ---
        InsufficientBalance => "INSUFFICIENT_BALANCE" : TotalCapExceeded,
        // --- infrastructure (always fail closed) ---
        ChainUnavailable => "CHAIN_UNAVAILABLE" : Cis8004CallFailed,
        InternalError => "INTERNAL_ERROR" : InvalidParams,
    }
}

impl fmt::Display for RejectCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A rejection with its human-readable detail. `reason` is formatted as
/// `"<Category>: <CODE> — <detail>"` so the dashboard can show both the
/// protocol category and the precise code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejection {
    pub code: RejectCode,
    pub detail: String,
}

impl Rejection {
    pub fn new(code: RejectCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub fn reason(&self) -> String {
        let cat = self.code.category();
        if cat == self.code {
            format!("{}: {}", self.code, self.detail)
        } else {
            format!("{}: {} — {}", cat, self.code, self.detail)
        }
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason())
    }
}

impl std::error::Error for Rejection {}

/// Shorthand constructor.
pub fn reject<T>(code: RejectCode, detail: impl Into<String>) -> Result<T, Rejection> {
    Err(Rejection::new(code, detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_codes_match_derive_reject_positions() {
        // concordium-std's #[derive(Reject)] assigns -1, -2, ... by position.
        let contract: Vec<_> = RejectCode::ALL
            .iter()
            .filter(|c| c.is_contract_code())
            .collect();
        for (i, c) in contract.iter().enumerate() {
            assert_eq!(c.contract_code(), Some(-(i as i32) - 1), "{c}");
            assert_eq!(RejectCode::from_contract_code(-(i as i32) - 1), Some(**c));
        }
        assert_eq!(contract.len(), 25);
    }

    #[test]
    fn wire_names_roundtrip() {
        for c in RejectCode::ALL {
            assert_eq!(RejectCode::parse(c.as_str()), Some(*c));
            let json = serde_json::to_string(c).unwrap();
            assert_eq!(json, format!("\"{}\"", c.as_str()));
        }
        assert_eq!(RejectCode::ForbiddenTxType.as_str(), "FORBIDDEN_TX_TYPE");
        assert_eq!(
            RejectCode::CardHashMismatch.category(),
            RejectCode::RecipientNotEligible
        );
    }

    #[test]
    fn reason_format() {
        let r = Rejection::new(RejectCode::PaytoWalletMismatch, "payTo 4Abc != agentWallet 3Xyz");
        assert_eq!(
            r.reason(),
            "RecipientNotEligible: PAYTO_WALLET_MISMATCH — payTo 4Abc != agentWallet 3Xyz"
        );
    }
}
