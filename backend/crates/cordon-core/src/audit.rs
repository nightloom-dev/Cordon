//! EU AI Act Art. 12 decision journal: an append-only hash chain of every
//! ALLOW and DENY decision, batched into Merkle roots that are anchored on
//! chain (`register_data` + `cordon_mandate.anchor_audit_root`).
//!
//! `entryHash = SHA-256(canonical_json({amount, asset, createdAt, decision,
//! decisionId, lockAccount, mandateId, merchantTokenId, payTo, prevHash,
//! reason, seq, txDigest}))` — reproducible in the browser.

use crate::cbor::Cbor;
use crate::hashing::{canonical_json, parse_hash32, sha256, Hash32};
use serde::{Deserialize, Serialize};
use serde_json::json;

pub const GENESIS_PREV_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    pub fn as_str(&self) -> &'static str {
        match self {
            Decision::Allow => "ALLOW",
            Decision::Deny => "DENY",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ALLOW" => Some(Decision::Allow),
            "DENY" => Some(Decision::Deny),
            _ => None,
        }
    }
}

/// One journal row (mirrors the `audit_entries` SQLite table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub seq: u64,
    pub decision_id: String,
    pub mandate_id: Option<u64>,
    pub lock_account: Option<String>,
    pub merchant_token_id: Option<u64>,
    pub pay_to: Option<String>,
    pub asset: Option<String>,
    /// Raw token amount as a decimal string.
    pub amount: Option<String>,
    pub decision: Decision,
    /// `rejectCode` for DENY, `"OK"` (or a note) for ALLOW.
    pub reason: String,
    /// SHA-256 of the transaction sign-hash / request the decision is about.
    pub tx_digest: Option<String>,
    pub prev_hash: String,
    pub entry_hash: String,
    /// Milliseconds since epoch.
    pub created_at: u64,
}

/// Fields of a new entry before it is chained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewAuditEntry {
    pub decision_id: String,
    pub mandate_id: Option<u64>,
    pub lock_account: Option<String>,
    pub merchant_token_id: Option<u64>,
    pub pay_to: Option<String>,
    pub asset: Option<String>,
    pub amount: Option<u64>,
    pub reason: String,
    pub tx_digest: Option<String>,
}

impl AuditEntry {
    /// Chain a new entry onto `prev_hash` at position `seq`.
    pub fn chain(
        seq: u64,
        e: NewAuditEntry,
        decision: Decision,
        prev_hash: &str,
        created_at: u64,
    ) -> Self {
        let mut entry = AuditEntry {
            seq,
            decision_id: e.decision_id,
            mandate_id: e.mandate_id,
            lock_account: e.lock_account,
            merchant_token_id: e.merchant_token_id,
            // Always strings, as the SDK's `AuditEntry` has them: a decision
            // about a transaction with no transfer pays nobody nothing.
            pay_to: Some(e.pay_to.unwrap_or_default()),
            asset: Some(e.asset.unwrap_or_default()),
            amount: Some(e.amount.unwrap_or(0).to_string()),
            decision,
            reason: e.reason,
            tx_digest: e.tx_digest,
            prev_hash: prev_hash.to_string(),
            entry_hash: String::new(),
            created_at,
        };
        entry.entry_hash = hex::encode(entry.compute_hash());
        entry
    }

    pub fn preimage(&self) -> String {
        canonical_json(&json!({
            "seq": self.seq,
            "decisionId": self.decision_id,
            "mandateId": self.mandate_id,
            "lockAccount": self.lock_account,
            "merchantTokenId": self.merchant_token_id,
            "payTo": self.pay_to,
            "asset": self.asset,
            "amount": self.amount,
            "decision": self.decision.as_str(),
            "reason": self.reason,
            "txDigest": self.tx_digest,
            "prevHash": self.prev_hash,
            "createdAt": self.created_at,
        }))
    }

    pub fn compute_hash(&self) -> Hash32 {
        sha256(self.preimage().as_bytes())
    }

    pub fn entry_hash_bytes(&self) -> anyhow::Result<Hash32> {
        parse_hash32(&self.entry_hash)
    }
}

/// Verify a contiguous slice of the chain (hashes and links).
pub fn verify_chain(entries: &[AuditEntry]) -> Result<(), String> {
    for (i, e) in entries.iter().enumerate() {
        if hex::encode(e.compute_hash()) != e.entry_hash {
            return Err(format!("entry {} hash mismatch", e.seq));
        }
        if i > 0 && entries[i - 1].entry_hash != e.prev_hash {
            return Err(format!("entry {} does not link to entry {}", e.seq, entries[i - 1].seq));
        }
    }
    Ok(())
}

/// The `register_data` payload of an anchor (CBOR, ≤ 256 bytes):
/// `{"t": "cordon-art12/v1", "epoch": n, "from": seq, "to": seq, "root": h'…'}`.
pub fn anchor_register_data(epoch: u64, from_seq: u64, to_seq: u64, root: &Hash32) -> Vec<u8> {
    Cbor::text_map([
        ("t", Cbor::text("cordon-art12/v1")),
        ("epoch", Cbor::Uint(epoch)),
        ("from", Cbor::Uint(from_seq)),
        ("to", Cbor::Uint(to_seq)),
        ("root", Cbor::Bytes(root.to_vec())),
    ])
    .encode()
}

/// The `register_data` payload of a consent / V&A anchor.
pub fn consent_register_data(kind: &str, mandate_id: Option<u64>, digest: &Hash32) -> Vec<u8> {
    let mut entries = vec![
        ("t", Cbor::text(format!("cordon-{kind}/v1"))),
        ("digest", Cbor::Bytes(digest.to_vec())),
    ];
    if let Some(m) = mandate_id {
        entries.push(("mandateId", Cbor::Uint(m)));
    }
    Cbor::text_map(entries).encode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_links_and_detects_tampering() {
        let mut prev = GENESIS_PREV_HASH.to_string();
        let mut entries = vec![];
        for i in 1..=4u64 {
            let e = AuditEntry::chain(
                i,
                NewAuditEntry {
                    decision_id: format!("{i:064x}"),
                    mandate_id: Some(1),
                    reason: if i % 2 == 0 { "OK".into() } else { "FORBIDDEN_TX_TYPE".into() },
                    amount: Some(2_000_000),
                    ..Default::default()
                },
                if i % 2 == 0 { Decision::Allow } else { Decision::Deny },
                &prev,
                1_796_000_000_000 + i,
            );
            prev = e.entry_hash.clone();
            entries.push(e);
        }
        verify_chain(&entries).unwrap();
        entries[2].reason = "OK".into();
        assert!(verify_chain(&entries).is_err());
    }

    #[test]
    fn anchor_payload_fits_register_data() {
        let d = anchor_register_data(u64::MAX, u64::MAX, u64::MAX, &[0xff; 32]);
        assert!(d.len() <= 256);
        let v = Cbor::decode(&d).unwrap();
        assert_eq!(v.get(&Cbor::text("t")).unwrap().as_text(), Some("cordon-art12/v1"));
    }
}
