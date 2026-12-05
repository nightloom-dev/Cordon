//! Canonical hashes that bind a payment to a decision (TECH_SPEC §3.3–3.4).
//!
//! All of these are re-implemented byte-for-byte in `packages/cordon-sdk`
//! (TypeScript); the test vectors at the bottom are the cross-language
//! contract.
//!
//! * `reqHash      = SHA-256(canonical_json(accepts[0]))`
//! * `decisionId   = SHA-256("cordon:decision:v1|" + lockAccount + "|" + nonce + "|" + mandateId + "|" + hex(reqHash))`
//! * `intentHash   = SHA-256(mandateId u64 LE ‖ payTo (32 bytes) ‖ tokenId utf8 ‖ amount u64 LE ‖ reqHash)`
//! * `zkChallenge  = SHA-256("cordon:zkp:v1|" + merchantOrigin + "|" + payTo + "|" + amount + "|" + asset + "|" + challengeNonce)`
//!
//! Canonical JSON: object keys sorted by UTF-16 code units (== byte order for
//! the ASCII keys x402 uses), no insignificant whitespace, strings escaped as
//! `JSON.stringify` does, numbers printed as JSON integers / shortest floats.

use crate::base::contracts_common::AccountAddress;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub type Hash32 = [u8; 32];

/// SHA-256 of `data`.
pub fn sha256(data: &[u8]) -> Hash32 {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

/// SHA-256 over the concatenation of several byte slices.
pub fn sha256_parts(parts: &[&[u8]]) -> Hash32 {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// Parse a 64-hex-char hash.
pub fn parse_hash32(s: &str) -> anyhow::Result<Hash32> {
    let s = s.trim().trim_start_matches("0x");
    let bytes = hex::decode(s).map_err(|e| anyhow::anyhow!("invalid hex hash {s:?}: {e}"))?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("hash must be exactly 32 bytes: {s:?}"))
}

/// Canonical (sorted-key, compact) JSON serialization.
pub fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&serde_json::to_string(s).expect("string serializes")),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(x, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            // Sort by UTF-16 code units, matching JS `Object.keys(o).sort()`.
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).expect("key serializes"));
                out.push(':');
                write_canonical(&m[k.as_str()], out);
            }
            out.push('}');
        }
    }
}

/// `reqHash` of one `accepts[]` entry of the x402 `PaymentRequirements`.
pub fn req_hash(accepted: &Value) -> Hash32 {
    sha256(canonical_json(accepted).as_bytes())
}

/// Deterministic decision id, known to the agent before it signs (it is put
/// in the CBOR memo) and to the Guardian (journal key, `record_draw` replay
/// protection).
pub fn decision_id(lock_account: &str, nonce: u64, mandate_id: u64, req_hash: &Hash32) -> Hash32 {
    sha256(
        format!(
            "cordon:decision:v1|{lock_account}|{nonce}|{mandate_id}|{}",
            hex::encode(req_hash)
        )
        .as_bytes(),
    )
}

/// Intent hash used by `request_consent` / `check_draw` for the human-consent
/// gate. Independent of the nonce so that an approved consent survives a
/// re-signed retry of the same purchase.
pub fn intent_hash(
    mandate_id: u64,
    pay_to: &AccountAddress,
    token_id: &str,
    amount: u64,
    req_hash: &Hash32,
) -> Hash32 {
    sha256_parts(&[
        &mandate_id.to_le_bytes(),
        &pay_to.0,
        token_id.as_bytes(),
        &amount.to_le_bytes(),
        req_hash,
    ])
}

/// Challenge that a CIS-4 ZK presentation must be bound to (anti-replay).
pub fn zk_challenge(
    merchant_origin: &str,
    pay_to: &str,
    amount: &str,
    asset: &str,
    challenge_nonce: &str,
) -> Hash32 {
    sha256(
        format!("cordon:zkp:v1|{merchant_origin}|{pay_to}|{amount}|{asset}|{challenge_nonce}")
            .as_bytes(),
    )
}

/// Origin (`scheme://host[:port]`) of a URL, as used in the ZK challenge.
pub fn url_origin(url: &str) -> String {
    let (scheme, rest) = match url.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => return url.to_string(),
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    format!("{scheme}://{}", host.to_ascii_lowercase())
}

/// Random 32-hex-char nonce (16 bytes).
pub fn random_nonce_hex() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_json_sorts_and_compacts() {
        let v = json!({"b": 1, "a": {"z": [1, {"y": "x", "c": null}], "a": true}, "A": "é\"q"});
        assert_eq!(
            canonical_json(&v),
            r#"{"A":"é\"q","a":{"a":true,"z":[1,{"c":null,"y":"x"}]},"b":1}"#
        );
    }

    /// Cross-language test vector (mirrored in packages/cordon-sdk tests).
    #[test]
    fn test_vectors() {
        let accepted = json!({
            "scheme": "exact",
            "network": "ccd:4221332d34e1694168c2a0c0b3fd0f27",
            "amount": "2000000",
            "asset": "EUDemo",
            "payTo": "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G",
            "maxTimeoutSeconds": 60,
            "extra": { "cordonMandate": { "merchantTokenId": 1822, "scopeBit": 1, "challengeNonce": "00112233445566778899aabbccddeeff" } }
        });
        let canon = canonical_json(&accepted);
        assert_eq!(
            canon,
            r#"{"amount":"2000000","asset":"EUDemo","extra":{"cordonMandate":{"challengeNonce":"00112233445566778899aabbccddeeff","merchantTokenId":1822,"scopeBit":1}},"maxTimeoutSeconds":60,"network":"ccd:4221332d34e1694168c2a0c0b3fd0f27","payTo":"3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G","scheme":"exact"}"#
        );
        let rh = req_hash(&accepted);
        assert_eq!(rh, sha256(canon.as_bytes()));
        let d = decision_id("3LockAccount", 7, 1, &rh);
        let expected = sha256(
            format!("cordon:decision:v1|3LockAccount|7|1|{}", hex::encode(rh)).as_bytes(),
        );
        assert_eq!(d, expected);
    }

    #[test]
    fn challenge_and_origin() {
        assert_eq!(url_origin("https://Shop.example.com:8443/merchant-b/wine?x=1"), "https://shop.example.com:8443");
        assert_eq!(url_origin("http://localhost:4010/merchant-b/wine"), "http://localhost:4010");
        let c1 = zk_challenge("http://localhost:4010", "3abc", "12000000", "EUDemo", "aa");
        let c2 = zk_challenge("http://localhost:4010", "3abc", "12000000", "EUDemo", "ab");
        assert_ne!(c1, c2);
        assert_eq!(
            c1,
            sha256(b"cordon:zkp:v1|http://localhost:4010|3abc|12000000|EUDemo|aa")
        );
    }

    #[test]
    fn intent_hash_layout() {
        let pay_to = AccountAddress([7u8; 32]);
        let rh = [9u8; 32];
        let mut buf = vec![];
        buf.extend_from_slice(&5u64.to_le_bytes());
        buf.extend_from_slice(&[7u8; 32]);
        buf.extend_from_slice(b"EUDemo");
        buf.extend_from_slice(&18_000_000u64.to_le_bytes());
        buf.extend_from_slice(&[9u8; 32]);
        assert_eq!(intent_hash(5, &pay_to, "EUDemo", 18_000_000, &rh), sha256(&buf));
    }
}
