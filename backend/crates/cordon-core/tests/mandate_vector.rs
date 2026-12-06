//! The principal's `create_mandate` as the dashboard sends it through the wallet
//! (`packages/cordon-sdk/test/fixtures/mandate-vector.json`): the parameter the
//! SDK writes from JSON by the contract's schema must be the bytes `to_param`
//! writes here, and the consent digest the one the Guardian anchors.

use cordon_core::address::parse_account;
use cordon_core::base::contracts_common::PublicKeyEd25519;
use cordon_core::hashing::{canonical_json, sha256};
use cordon_core::mandate::{hash, to_param, ts_ms, CreateMandateParams, P11LockRecipients};
use serde_json::{json, Value};

const VECTOR: &str = include_str!("../../../../packages/cordon-sdk/test/fixtures/mandate-vector.json");

fn bytes32(v: &Value) -> [u8; 32] {
    hex::decode(v.as_str().unwrap()).unwrap().try_into().unwrap()
}

fn units(v: &Value) -> u64 {
    v.as_str().unwrap().parse().unwrap()
}

#[test]
fn create_mandate_parameter_matches_the_sdk() {
    let v: Value = serde_json::from_str(VECTOR).unwrap();
    let (setup, terms) = (&v["setup"], &v["terms"]);

    let digest = sha256(
        canonical_json(&json!({
            "type": "CordonHumanConsent/v1",
            "principal": setup["principalAccount"],
            "lockAccount": setup["lockAccount"],
            "agentTokenId": setup["agentTokenId"],
            "totalCap": terms["totalCap"],
            "maxPerTx": terms["maxPerTx"],
            "humanConsentThreshold": terms["humanConsentThreshold"],
            "scopeMask": terms["allowedScopeMask"],
            "token": setup["tokenId"],
        }))
        .as_bytes(),
    );
    assert_eq!(hex::encode(digest), v["consentDigestHex"].as_str().unwrap());

    // 2026-12-13T00:00:00Z
    let expiry_ms = 1_797_120_000_000;
    let params = CreateMandateParams {
        lock_account: parse_account(setup["lockAccount"].as_str().unwrap()).unwrap(),
        agent_account: parse_account(setup["agentAccount"].as_str().unwrap()).unwrap(),
        agent_token_id: setup["agentTokenId"].as_u64().unwrap(),
        cis4_holder_key: PublicKeyEd25519(bytes32(&setup["agentHolderKey"])),
        allowed_token_id: setup["tokenId"].as_str().unwrap().to_string(),
        total_cap: units(&terms["totalCap"]),
        max_per_tx: units(&terms["maxPerTx"]),
        daily_limit: units(&terms["dailyLimit"]),
        human_consent_threshold: units(&terms["humanConsentThreshold"]),
        expiry: ts_ms(expiry_ms),
        max_depth: terms["maxDepth"].as_u64().unwrap() as u8,
        allowed_scope_mask: terms["allowedScopeMask"].as_u64().unwrap(),
        recipients: P11LockRecipients::Any,
        require_verified_merchant: terms["requireVerifiedMerchant"].as_bool().unwrap(),
        consent_anchor_hash: hash(digest),
        vaa_anchor_hash: hash(bytes32(&setup["vaaTxHash"])),
    };
    assert_eq!(hex::encode(to_param(&params)), v["createMandateParameterHex"].as_str().unwrap());
}
