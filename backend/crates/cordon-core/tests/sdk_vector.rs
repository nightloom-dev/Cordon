//! The cross-implementation vector of `docs/WIRE.md`
//! (`packages/cordon-sdk/test/fixtures/payment-vector.json`): a requirement,
//! its canonical JSON and hash, and a payment signed by `@concordium/web-sdk`.
//! The Rust side must read the same bytes, sign the same digest and write
//! the same JSON.

use cordon_core::hashing::{canonical_json, req_hash};
use cordon_core::tx::{ParsedTx, SignedTransactionJson};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::Value;

const VECTOR: &str = include_str!("../../../../packages/cordon-sdk/test/fixtures/payment-vector.json");

fn vector() -> Value {
    serde_json::from_str(VECTOR).unwrap()
}

#[test]
fn requirement_hash_matches_the_sdk() {
    let v = vector();
    assert_eq!(canonical_json(&v["requirement"]), v["requirementCanonicalJson"].as_str().unwrap());
    assert_eq!(hex::encode(req_hash(&v["requirement"])), v["reqHashHex"].as_str().unwrap());
}

#[test]
fn sdk_transaction_parses_signs_and_round_trips() {
    let v = vector();
    let json: SignedTransactionJson = serde_json::from_value(v["signedTransaction"].clone()).unwrap();
    let tx = json.parse().unwrap();
    // The digest every signer signs.
    assert_eq!(hex::encode(tx.sign_hash()), v["signDigestHex"].as_str().unwrap());
    // The agent's signature (key 2 of credential 0) verifies over it.
    let pk: [u8; 32] = hex::decode(v["agentPublicKeyHex"].as_str().unwrap()).unwrap().try_into().unwrap();
    let sig: [u8; 64] = tx.sender_signature_at(0, 2).unwrap().try_into().unwrap();
    VerifyingKey::from_bytes(&pk)
        .unwrap()
        .verify(&tx.sign_hash(), &Signature::from_bytes(&sig))
        .unwrap();
    // What the transaction says.
    let req = &v["requirement"];
    let t = tx.inspect().unwrap();
    assert_eq!(t.token_id, "EUDemo");
    assert_eq!(t.amount, 12_000_000);
    assert_eq!(t.decimals, 6);
    assert_eq!(t.recipient.to_string(), req["payTo"].as_str().unwrap());
    assert_eq!(tx.sponsor().unwrap().to_string(), req["extra"]["feePayer"].as_str().unwrap());
    assert_eq!((tx.nonce(), tx.expiry_secs(), tx.execution_energy()), (7, 1_796_574_120, 400));
    // 400 to execute, plus 275 bytes and 3 signatures.
    assert_eq!(tx.energy(), 975);
    let memo = ParsedTx::cordon_memo(&t).unwrap();
    assert_eq!(memo.mandate_id, 1);
    assert_eq!(hex::encode(memo.req_hash), v["reqHashHex"].as_str().unwrap());
    assert_eq!(memo.decision_id, [0xbb; 32]);
    // Written back, it is the SDK's JSON, byte for byte.
    assert_eq!(serde_json::to_value(tx.to_json()).unwrap(), v["signedTransaction"]);
}

