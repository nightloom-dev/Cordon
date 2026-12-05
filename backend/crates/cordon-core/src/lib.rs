//! # cordon-core
//!
//! Shared protocol core for the Cordon backend (Guardian `:4001`, Facilitator
//! `:4002`, CLI):
//!
//! * [`errors`] — the frozen reject-code vocabulary (`CordonError` from the
//!   contract + Guardian-layer codes such as `FORBIDDEN_TX_TYPE`).
//! * [`hashing`] — canonical JSON, `reqHash`, `decisionId`, `intentHash` and
//!   the ZK presentation challenge.
//! * [`x402`] — x402 v2 `PaymentRequirements` / `PaymentPayload` with the
//!   `cordonMandate` extension.
//! * [`memo`] — the compact CBOR memo carried inside the PLT transfer.
//! * [`tx`] — strict V1 (sponsored) `TokenUpdate` codec: JSON <-> binary,
//!   sign-hash, per-key signature verification, builder.
//! * [`mandate`] — host-side mirror of the `cordon_mandate` contract wire types.
//! * [`p11`] — P11 `LockConfigV0` (`simpleV0`) canonical CBOR + JSON export.
//! * [`merkle`] / [`audit`] — EU AI Act Art. 12 hash chain and Merkle proofs.
//! * [`badge`] — CIS-2 token addresses and the 5-check CIS-8004 badge verifier.
//! * [`chain`] — the [`chain::Ledger`] abstraction with a gRPC implementation
//!   (live Concordium node) and an in-memory simulator for tests / offline demo.

pub mod address;
pub mod audit;
pub mod badge;
pub mod cbor;
pub mod chain;
pub mod config;
pub mod errors;
pub mod hashing;
pub mod mandate;
pub mod memo;
pub mod merkle;
pub mod p11;
pub mod tx;
pub mod x402;

pub use concordium_rust_sdk as sdk;
pub use concordium_rust_sdk::base;

/// CAIP-2 identifier of Concordium testnet.
pub const TESTNET_CAIP2: &str = "ccd:4221332d34e1694168c2a0c0b3fd0f27";
/// CAIP-2 identifier of Concordium mainnet.
pub const MAINNET_CAIP2: &str = "ccd:9dd9ca4d19e9393877d2c44b70f89acb";

/// Current wall clock in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

/// Current wall clock in seconds since the Unix epoch.
pub fn now_secs() -> u64 {
    now_ms() / 1000
}
