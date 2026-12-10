//! `POST /api/attack/leaked-key`: the published-`k2` demo. The attack is
//! real: a transaction signed with the leaked agent key is built and sent
//! to the node (or the Guardian policy engine), and the refusal is
//! journaled.
//!
//! * `single_sig_transfer` — a PLT transfer from the Lock Account to the
//!   attacker signed by `k2` only. The Lock Account needs 2 of 4 signatures,
//!   so the node refuses it before it reaches a block (layer `L1_NODE`).
//! * `update_credential_keys` — an attempt to rotate the Lock Account keys
//!   with `k2`. It is put through the Guardian co-sign checklist, which
//!   refuses every payload but a single `TokenUpdate` transfer (layer
//!   `GUARDIAN_POLICY`); the node's own answer is reported as well.

use crate::cosign::{self, parse_partial, DecisionContext};
use crate::error::{ApiError, ApiResult};
use crate::events;
use crate::flows::de_u64;
use crate::state::AppState;
use cordon_core::address::{fmt_account, parse_account};
use cordon_core::audit::{Decision, NewAuditEntry};
use cordon_core::base::base::CredentialRegistrationID;
use cordon_core::base::common::types::KeyIndex;
use cordon_core::base::contracts_common::{AccountAddress, SignatureThreshold};
use cordon_core::base::id::types::{CredentialPublicKeys, VerifyKey};
use cordon_core::base::transactions::Payload;
use cordon_core::chain::LedgerError;
use cordon_core::errors::{RejectCode, Rejection};
use cordon_core::tx::{build_token_transfer, build_v1_raw, IndexedKey};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttackRequest {
    #[serde(deserialize_with = "de_u64")]
    pub mandate_id: u64,
    #[serde(default)]
    pub attacker_address: Option<String>,
    #[serde(default, deserialize_with = "crate::flows::de_opt_u64")]
    pub amount: Option<u64>,
    #[serde(default = "default_attack")]
    pub attack_type: String,
}

fn default_attack() -> String {
    "single_sig_transfer".into()
}

/// The leaked agent key: the demo key registered with the mandate, or
/// `DEMO_AGENT_K2_PRIVKEY_HEX`, provided it is the mandate's holder key or
/// (a sub-mandate spends from its parent's Lock Account) that account's key 2.
fn leaked_k2(state: &AppState, mandate_id: u64, holder: [u8; 32], lock_k2: Option<[u8; 32]>) -> ApiResult<IndexedKey> {
    let mut candidates = vec![];
    if let Some(m) = state.db.mandate_meta(mandate_id)? {
        if let Some(k) = m.demo_privkey_k2 {
            candidates.push(k);
        }
    }
    if let Some(k) = &state.cfg.demo_agent_k2_privkey_hex {
        candidates.push(k.clone());
    }
    if let Some(w) = &state.world {
        candidates.extend(w.agent_keys().iter().map(|k| hex::encode(k.signing.to_bytes())));
    }
    for c in candidates {
        if let Ok(k) = IndexedKey::from_secret_hex(0, 2, &c) {
            if k.public() == holder || Some(k.public()) == lock_k2 {
                return Ok(k);
            }
        }
    }
    Err(ApiError::bad_request(
        "no published k2 for this mandate (register it with agentPrivKeyDemo or set DEMO_AGENT_K2_PRIVKEY_HEX)",
    ))
}

fn journal(state: &AppState, mandate_id: u64, lock: &str, pay_to: Option<String>, amount: Option<u64>, digest: &str, reason: String) -> ApiResult<u64> {
    let e = state.db.append_audit(
        NewAuditEntry {
            decision_id: cosign::deny_decision_id(digest),
            mandate_id: Some(mandate_id),
            lock_account: Some(lock.to_string()),
            merchant_token_id: None,
            pay_to,
            asset: Some(state.cfg.plt_token_id.clone()),
            amount,
            reason,
            tx_digest: Some(digest.to_string()),
        },
        Decision::Deny,
        state.now_ms(),
    )?;
    Ok(e.seq)
}

async fn plt_balance(state: &AppState, lock: &AccountAddress, token: &str) -> Option<String> {
    state
        .ledger
        .account(lock)
        .await
        .ok()
        .map(|a| a.token_balance(token).unwrap_or(0).to_string())
}

/// Node error code for a refused submission.
fn node_error_code(raw: &str) -> &'static str {
    let l = raw.to_ascii_lowercase();
    if l.contains("signature") {
        "THRESHOLD_NOT_MET"
    } else if l.contains("nonce") {
        "NONCE_TOO_LARGE_OR_DUPLICATE"
    } else if l.contains("energy") || l.contains("balance") || l.contains("fund") {
        "INSUFFICIENT_FUNDS"
    } else if l.contains("expir") {
        "EXPIRED"
    } else {
        "NODE_REJECTED"
    }
}

pub async fn leaked_key(state: &AppState, req: AttackRequest) -> ApiResult<Value> {
    let view = state
        .mandates
        .get_mandate(req.mandate_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {} does not exist", req.mandate_id)))?;
    let node = view.node.clone();
    let lock = node.lock_account;
    let lock_s = fmt_account(&lock);
    let lock_k2 = state.ledger.account(&lock).await.ok().and_then(|a| a.access.key(0, 2).copied());
    let k2 = leaked_k2(state, node.id, node.cis4_holder_key.0, lock_k2)?;
    let attacker = match &req.attacker_address {
        Some(a) if !a.trim().is_empty() => {
            parse_account(a).map_err(|e| ApiError::bad_request(format!("attackerAddress: {e}")))?
        }
        _ => state
            .world
            .as_ref()
            .map(|w| w.attacker)
            .unwrap_or_else(|| cordon_core::address::account_from_seed("cordon:attacker")),
    };
    let token = node.allowed_token_id.clone();
    let amount = req.amount.unwrap_or(node.max_per_tx.max(1));
    let before = plt_balance(state, &lock, &token).await;
    let nonce = state.ledger.next_nonce(&lock).await?;
    let expiry = state.now_ms() / 1000 + 60;

    match req.attack_type.as_str() {
        "single_sig_transfer" => {
            let mut tx = build_token_transfer(
                lock,
                1,
                nonce,
                expiry,
                &token,
                state.cfg.plt_decimals,
                amount,
                attacker,
                None,
                None,
            )?;
            tx.sign_sender(&[&k2]);
            let digest = hex::encode(tx.sign_hash());
            let submitted = state.ledger.submit(&tx.to_block_item()).await;
            let after = plt_balance(state, &lock, &token).await;
            match submitted {
                Err(LedgerError::Rejected(raw)) => {
                    let code = node_error_code(&raw);
                    let seq = journal(
                        state,
                        node.id,
                        &lock_s,
                        Some(fmt_account(&attacker)),
                        Some(amount),
                        &digest,
                        code.to_string(),
                    )?;
                    let body = json!({
                        "blocked": true,
                        "attackType": "single_sig_transfer",
                        "layer": "L1_NODE",
                        "errorCode": code,
                        "rawNodeError": raw,
                        "auditSeq": seq,
                        "mandateId": node.id,
                        "lockAccount": lock_s,
                        "attackerAddress": fmt_account(&attacker),
                        "amount": amount.to_string(),
                        "txHash": hex::encode(tx.tx_hash()),
                        "signaturesProvided": 1,
                        "signaturesRequired": state.ledger.account(&lock).await.map(|a| a.access.required_signatures()).unwrap_or(2),
                        "lockAccountBalanceBefore": before,
                        "lockAccountBalanceAfter": after,
                        "ledger": state.ledger.kind(),
                    });
                    state.events.publish(events::ATTACK_BLOCKED, body.clone());
                    Ok(body)
                }
                Err(e) => Err(ApiError::from(e)),
                Ok(h) => {
                    // The node accepted a k2-only transaction: the Lock
                    // Account is misconfigured. Report it loudly.
                    let out = state.ledger.wait_finalized(&h, std::time::Duration::from_secs(30)).await.ok();
                    let after = plt_balance(state, &lock, &token).await;
                    tracing::error!("leaked-key transfer {} was ACCEPTED by the node", hex::encode(h));
                    let seq = journal(
                        state,
                        node.id,
                        &lock_s,
                        Some(fmt_account(&attacker)),
                        Some(amount),
                        &digest,
                        "ATTACK_NOT_BLOCKED".into(),
                    )?;
                    Ok(json!({
                        "blocked": false,
                        "attackType": "single_sig_transfer",
                        "layer": "NONE",
                        "errorCode": "LOCK_ACCOUNT_MISCONFIGURED",
                        "rawNodeError": Value::Null,
                        "txHash": hex::encode(h),
                        "txSuccess": out.map(|o| o.success),
                        "auditSeq": seq,
                        "lockAccountBalanceBefore": before,
                        "lockAccountBalanceAfter": after,
                    }))
                }
            }
        }
        "update_credential_keys" => {
            let global = state.global().await?;
            let attacker_key = cordon_core::tx::IndexedKey::from_secret_hex(
                0,
                0,
                &hex::encode(cordon_core::hashing::sha256(format!("cordon:attacker-key:{}", fmt_account(&attacker)).as_bytes())),
            )?;
            let mut keys = BTreeMap::new();
            keys.insert(
                KeyIndex(0),
                VerifyKey::Ed25519VerifyKey(attacker_key.signing.verifying_key()),
            );
            let payload = Payload::UpdateCredentialKeys {
                cred_id: CredentialRegistrationID::new(global.on_chain_commitment_key.g),
                keys: CredentialPublicKeys {
                    keys,
                    threshold: SignatureThreshold::ONE,
                },
            };
            let mut tx = build_v1_raw(lock, nonce, expiry, 10_000, &payload, None);
            tx.sign_sender(&[&k2]);
            let hex_tx = tx.to_serialized_hex();
            let digest = hex::encode(tx.sign_hash());
            // Through the co-sign checklist exactly as a client would send it.
            let policy = parse_partial(&json!(hex_tx)).and_then(|p| p.inspect().map(|_| ()));
            let r = match policy {
                Err(r) => r,
                Ok(()) => Rejection::new(RejectCode::ForbiddenTxType, "UpdateCredentialKeys is never co-signed"),
            };
            let ctx = DecisionContext {
                mandate_id: node.id,
                lock_account: Some(lock_s.clone()),
                // What the attacker is after: the whole balance, to their account.
                pay_to: Some(fmt_account(&attacker)),
                asset: Some(token.clone()),
                amount: Some(req.amount.unwrap_or(0)),
                tx_digest: Some(digest.clone()),
                source: Some("attack"),
                ..Default::default()
            };
            let denied = cosign::deny(state, &ctx, &r);
            let seq = denied.body.get("auditSeq").and_then(Value::as_u64);
            // The node's own answer to the k2-only key rotation.
            let raw = match state.ledger.submit(&tx.to_block_item()).await {
                Err(LedgerError::Rejected(raw)) => Some(raw),
                Err(e) => Some(e.to_string()),
                Ok(h) => {
                    tracing::error!("k2-only UpdateCredentialKeys {} was accepted by the node", hex::encode(h));
                    None
                }
            };
            let after = plt_balance(state, &lock, &token).await;
            let body = json!({
                "blocked": true,
                "attackType": "update_credential_keys",
                "layer": "GUARDIAN_POLICY",
                "errorCode": r.code.as_str(),
                "reason": r.reason(),
                "rawNodeError": raw,
                "nodeErrorCode": raw.as_deref().map(node_error_code),
                "auditSeq": seq,
                "decisionId": denied.body.get("decisionId"),
                "mandateId": node.id,
                "lockAccount": lock_s,
                "attackerAddress": fmt_account(&attacker),
                "lockAccountBalanceBefore": before,
                "lockAccountBalanceAfter": after,
                "ledger": state.ledger.kind(),
            });
            state.events.publish(events::ATTACK_BLOCKED, body.clone());
            Ok(body)
        }
        other => Err(ApiError::bad_request(format!(
            "unknown attackType {other:?} (single_sig_transfer | update_credential_keys)"
        ))),
    }
}
