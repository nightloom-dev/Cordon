//! # cordon-zk
//!
//! Zero-knowledge delegation layer of Cordon (TECH_SPEC §3.3):
//!
//! * [`cis4`] — wire types and parameter builders for the official CIS-4
//!   `credential_registry` contract (`registerCredential`,
//!   `registerRevocationKeys`, `revokeCredentialOther`, `credentialStatus`, …).
//! * [`credential`] — the `cordon-delegation-v1` Web3 ID credential: the
//!   Guardian (issuer) commits to the principal's verified attributes and
//!   the mandate limits, signs the commitments and registers the credential
//!   on the agent's Ed25519 key `k2` (`holderId`).
//! * [`presentation`] — non-interactive Web3 ID verifiable presentations
//!   bound to an x402 payment through
//!   `challenge = SHA-256("cordon:zkp:v1|origin|payTo|amount|asset|nonce")`,
//!   and their verification (cryptography + challenge + statements + holder).
//! * [`va`] — Verify & Access adapter: builds the official
//!   `ConcordiumVerificationRequestDataV1`, the on-chain `CCDVRA` /
//!   `CCDVAA` anchors and the local Verification Audit Record (VAR).

pub mod cis4;
pub mod credential;
pub mod presentation;
pub mod va;

pub use cordon_core::base::web3id::Web3IdAttribute;
pub use cordon_core::base::id::constants::ArCurve;

/// Web3 ID network of a CAIP-2 identifier.
pub fn web3id_network(caip2: &str) -> cordon_core::base::web3id::did::Network {
    if caip2 == cordon_core::MAINNET_CAIP2 {
        cordon_core::base::web3id::did::Network::Mainnet
    } else {
        cordon_core::base::web3id::did::Network::Testnet
    }
}
