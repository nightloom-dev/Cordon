//! Guardian flows behind the REST endpoints: mandate registration (CIS-4
//! issuance + consent anchor), Human Consent, Emergency Kill Branch, the
//! ZK prover / verifier, Verify & Access sessions and settlement callbacks.

use crate::chain_ops::{outcome_rejection, parse_hash_hex, CIS4_UPDATE_ENERGY, MANDATE_UPDATE_ENERGY};
use crate::cosign::{iso_ms, park_consent};
use crate::db::{MandateMeta, VaSessionRow};
use crate::error::{ApiError, ApiResult};
use crate::events;
use crate::state::AppState;
use axum::http::StatusCode;
use cordon_core::address::{fmt_account, parse_account};
use cordon_core::audit::consent_register_data;
use cordon_core::base::web3id::v1::anchor::VerificationRequest;
use cordon_core::errors::{RejectCode, Rejection};
use cordon_core::hashing::{intent_hash, zk_challenge, Hash32};
use cordon_core::mandate::{to_param, LockBalances, MandateView, RecordDrawParams, HashSha2256};
use cordon_core::tx::IndexedKey;
use cordon_core::x402::RequiredStatement;
use cordon_zk::cis4::{self, codes};
use cordon_zk::credential::{self, credential_info, DelegationAttributes};
use cordon_zk::{presentation, va};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

/// Accept a u64 as a JSON number or a decimal string.
pub fn de_u64<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    match Value::deserialize(d)? {
        Value::Number(n) => n.as_u64().ok_or_else(|| serde::de::Error::custom("expected an unsigned integer")),
        Value::String(s) => s.trim().parse().map_err(serde::de::Error::custom),
        other => Err(serde::de::Error::custom(format!("expected a number, got {other}"))),
    }
}

pub fn de_opt_u64<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    match Option::<Value>::deserialize(d)? {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_u64().map(Some).ok_or_else(|| serde::de::Error::custom("expected an unsigned integer")),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s.trim().parse().map(Some).map_err(serde::de::Error::custom),
        Some(other) => Err(serde::de::Error::custom(format!("expected a number, got {other}"))),
    }
}

fn hash_arg(name: &str, s: &str) -> ApiResult<Hash32> {
    parse_hash_hex(s).ok_or_else(|| ApiError::bad_request(format!("{name} must be 32 bytes of hex")))
}

fn account_arg(name: &str, s: &str) -> ApiResult<cordon_core::base::contracts_common::AccountAddress> {
    parse_account(s).map_err(|e| ApiError::bad_request(format!("{name}: {e}")))
}

/// Wait (bounded) for a client-submitted transaction; `Err` if it is known
/// to have failed.
async fn await_client_tx(state: &AppState, name: &str, tx: Option<&str>) -> ApiResult<()> {
    let Some(h) = tx.and_then(parse_hash_hex) else { return Ok(()) };
    match tokio::time::timeout(Duration::from_secs(45), state.ledger.wait_finalized(&h, Duration::from_secs(45))).await {
        Ok(Ok(out)) if !out.success => Err(ApiError::conflict(format!(
            "{name} {} failed on chain: {}",
            out.tx_hash,
            out.reject_reason.unwrap_or_default()
        ))),
        _ => Ok(()),
    }
}

/// Mandate view JSON with Lock Account balances and Guardian metadata.
pub async fn mandate_json(state: &AppState, view: &MandateView, cache: &mut HashMap<String, LockBalances>) -> Value {
    let lock = view.node.lock_account;
    let key = fmt_account(&lock);
    let balances = match cache.get(&key) {
        Some(b) => b.clone(),
        None => {
            let b = match state.ledger.account(&lock).await {
                Ok(a) => LockBalances {
                    plt_balance: Some(a.token_balance(&view.node.allowed_token_id).unwrap_or(0).to_string()),
                    ccd_balance: Some(a.ccd_micro.to_string()),
                },
                Err(_) => LockBalances::default(),
            };
            cache.insert(key, b.clone());
            b
        }
    };
    let mut v = view.to_json(&balances);
    if let Ok(Some(meta)) = state.db.mandate_meta(view.node.id) {
        v["registered"] = json!(true);
        v["cis4CredentialTxHash"] = json!(meta.cis4_tx_hash);
        v["consentAnchorTxHash"] = json!(meta.consent_tx_hash);
        v["createTxHash"] = json!(meta.create_tx_hash);
    } else {
        v["registered"] = json!(false);
    }
    v["pltDecimals"] = json!(state.cfg.plt_decimals);
    if let Ok(Some(label)) = state.db.mandate_label(view.node.id) {
        v["label"] = json!(label);
    }
    v
}

async fn ensure_revocation_key(state: &AppState, key: [u8; 32]) -> ApiResult<()> {
    if cis4::revocation_key_nonce(state.ledger.as_ref(), state.contracts.cis4, key)
        .await
        .map_err(|e| ApiError::unavailable(format!("{e:#}")))?
        .is_some()
    {
        return Ok(());
    }
    let out = state
        .guardian_update(
            state.contracts.cis4,
            &format!("{}.registerRevocationKeys", cis4::CONTRACT_NAME),
            cis4::register_revocation_keys_param(&[key]),
            CIS4_UPDATE_ENERGY,
        )
        .await?;
    if !out.success && out.reject_code != Some(codes::KEY_ALREADY_EXISTS) {
        return Err(ApiError::internal(format!(
            "registerRevocationKeys failed: {:?} {}",
            out.reject_code,
            out.reject_reason.unwrap_or_default()
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// POST /api/mandates/register-local
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterLocalRequest {
    #[serde(default)]
    pub create_tx_hash: Option<String>,
    #[serde(deserialize_with = "de_u64")]
    pub mandate_id: u64,
    pub lock_account: String,
    pub agent_pub_key: String,
    #[serde(default)]
    pub agent_priv_key_demo: Option<String>,
}

pub async fn register_local(state: &AppState, req: RegisterLocalRequest) -> ApiResult<Value> {
    await_client_tx(state, "createTxHash", req.create_tx_hash.as_deref()).await?;
    let view = state
        .mandates
        .get_mandate(req.mandate_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {} does not exist on chain", req.mandate_id)))?;
    let node = view.node.clone();
    let lock = account_arg("lockAccount", &req.lock_account)?;
    if lock != node.lock_account {
        return Err(ApiError::bad_request(format!(
            "lockAccount {} is not the mandate's Lock Account {}",
            req.lock_account,
            fmt_account(&node.lock_account)
        )));
    }
    let agent_pub = hash_arg("agentPubKey", &req.agent_pub_key)?;
    if agent_pub != node.cis4_holder_key.0 {
        return Err(ApiError::bad_request("agentPubKey is not the mandate's cis4_holder_key"));
    }
    if view.effective_revoked {
        return Err(ApiError::conflict(format!("mandate {} is revoked", node.id)));
    }
    if let Some(pk) = &req.agent_priv_key_demo {
        let k = IndexedKey::from_secret_hex(0, 2, pk).map_err(|e| ApiError::bad_request(format!("agentPrivKeyDemo: {e}")))?;
        if k.public() != agent_pub {
            return Err(ApiError::bad_request("agentPrivKeyDemo does not match agentPubKey"));
        }
    }
    let holder_hex = hex::encode(agent_pub);
    let existing_meta = state.db.mandate_meta(node.id)?;

    // 1. Human consent anchor (register_data with the consent digest).
    let consent_tx = match existing_meta.as_ref().and_then(|m| m.consent_tx_hash.clone()) {
        Some(h) => h,
        None => {
            state
                .register_data(consent_register_data("consent", Some(node.id), &node.consent_anchor_hash.0))
                .await?
                .tx_hash
        }
    };

    // 2. Revocation keys: the principal's k0 (Lock Account key 0) and the
    //    Guardian emergency key.
    let access = state.ledger.account(&lock).await?.access;
    if let Some(k0) = access.key(0, 0).copied() {
        ensure_revocation_key(state, k0).await?;
    }
    ensure_revocation_key(state, state.guardian_pubkey()).await?;

    // 3. The delegation credential on k2.
    let existing_cred = state
        .db
        .credential(&holder_hex)?
        .filter(|c| c.mandate_id == node.id && c.revoke_tx_hash.is_none());
    let (cred_tx, cred_json) = match existing_cred {
        Some(c) => (c.register_tx_hash, c.credential_json),
        None => {
            let principal = fmt_account(&node.root_principal);
            let va_attrs = state
                .db
                .latest_verified_va(&principal)?
                .and_then(|s| s.attributes)
                .unwrap_or_else(|| json!({}));
            let flag = |k: &str| va_attrs.get(k).and_then(Value::as_bool).unwrap_or(false);
            let attrs = DelegationAttributes {
                principal_age_over18: flag(credential::ATTR_AGE_OVER_18),
                principal_eu_resident: flag(credential::ATTR_EU_RESIDENT),
                principal_not_sanctioned: flag(credential::ATTR_NOT_SANCTIONED),
                mandate_id: node.id,
                max_per_tx_micro: node.max_per_tx,
                consent_anchor_tx: consent_tx.clone(),
                vaa_anchor_tx: hex::encode(node.vaa_anchor_hash.0),
            };
            let global = state.global().await?;
            let now = state.now_ms();
            // The credential (its randomness) is not `Send`: keep it out of
            // any `.await`.
            let (info, j) = {
                let cred = state.issuer.issue(
                    global,
                    agent_pub,
                    &attrs,
                    now.saturating_sub(60_000),
                    Some(node.expiry.timestamp_millis()),
                )?;
                let info = credential_info(
                    &cred,
                    &format!("{}/credentials/{holder_hex}.json", state.settings.public_url),
                );
                (info, credential::to_json(&cred)?)
            };
            let out = state
                .guardian_update(
                    state.contracts.cis4,
                    &format!("{}.registerCredential", cis4::CONTRACT_NAME),
                    cis4::register_credential_param(info),
                    CIS4_UPDATE_ENERGY,
                )
                .await?;
            if !out.success {
                return Err(if out.reject_code == Some(codes::CREDENTIAL_ALREADY_EXISTS) {
                    ApiError::conflict(format!("a CIS-4 credential for holder {holder_hex} already exists"))
                } else {
                    ApiError::internal(format!(
                        "registerCredential failed: {:?} {}",
                        out.reject_code,
                        out.reject_reason.unwrap_or_default()
                    ))
                });
            }
            state.db.insert_credential(&holder_hex, node.id, &j, Some(&out.tx_hash))?;
            (Some(out.tx_hash), j)
        }
    };
    // 4. Index.
    state.db.upsert_mandate_meta(&MandateMeta {
        mandate_id: node.id,
        lock_account: fmt_account(&lock),
        agent_pubkey: holder_hex.clone(),
        cis4_holder_key: holder_hex.clone(),
        cis4_tx_hash: cred_tx.clone(),
        consent_tx_hash: Some(consent_tx.clone()),
        demo_privkey_k2: req.agent_priv_key_demo.clone().filter(|_| state.settings.expose_demo_keys),
        create_tx_hash: req.create_tx_hash.clone(),
        root_principal: Some(fmt_account(&node.root_principal)),
    })?;
    let mv = mandate_json(state, &view, &mut HashMap::new()).await;
    state.events.publish(
        events::MANDATE_UPDATED,
        json!({ "mandateId": node.id, "reason": "registered", "mandate": mv }),
    );
    let cred = credential::from_json(&cred_json)?;
    Ok(json!({
        "mandate": mv,
        "cis4CredentialTxHash": cred_tx,
        "consentAnchorTxHash": consent_tx,
        "credential": credential::public_view(&cred),
        "credentialAttributes": {
            "principalAgeOver18": flag_attr(&cred, credential::ATTR_AGE_OVER_18),
            "principalEuResident": flag_attr(&cred, credential::ATTR_EU_RESIDENT),
            "principalNotSanctioned": flag_attr(&cred, credential::ATTR_NOT_SANCTIONED),
        },
    }))
}

/// A boolean delegation attribute (encoded as `1` / `0`).
fn flag_attr(cred: &credential::DelegationCredential, name: &str) -> Option<bool> {
    cred.values.get(name).map(|v| {
        let s = v.to_string();
        s == "1" || s.eq_ignore_ascii_case("true")
    })
}

// ---------------------------------------------------------------------------
// Human consent
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentRequestBody {
    #[serde(deserialize_with = "de_u64")]
    pub mandate_id: u64,
    pub pay_to: String,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub merchant_token_id: Option<u64>,
    #[serde(default)]
    pub token_id: Option<String>,
    #[serde(deserialize_with = "de_u64")]
    pub amount: u64,
    /// Accepted for TECH_SPEC compatibility; the intent does not depend on
    /// it (docs/WIRE.md: the retry of a purchase carries a fresh 402).
    #[serde(default)]
    pub req_hash: Option<String>,
}

pub async fn request_consent(state: &AppState, b: ConsentRequestBody) -> ApiResult<Value> {
    let pay_to = account_arg("payTo", &b.pay_to)?;
    if let Some(rh) = &b.req_hash {
        hash_arg("reqHash", rh)?;
    }
    let token = b.token_id.clone().unwrap_or_else(|| state.cfg.plt_token_id.clone());
    let intent = intent_hash(b.mandate_id, &pay_to, &token, b.amount);
    let v = park_consent(state, b.mandate_id, pay_to, b.merchant_token_id, &token, b.amount, intent)
        .await
        .map_err(|r| ApiError::rejection(StatusCode::CONFLICT, &r))?;
    Ok(v)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveBody {
    #[serde(default)]
    pub approve_tx_hash: Option<String>,
}

pub async fn approve_consent(state: &AppState, intent_hex: &str, b: ApproveBody) -> ApiResult<Value> {
    let intent = hash_arg("intentHash", intent_hex)?;
    await_client_tx(state, "approveTxHash", b.approve_tx_hash.as_deref()).await?;
    let c = state
        .mandates
        .get_consent(intent)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("no pending consent for intent {intent_hex}")))?;
    if !c.approved {
        return Err(ApiError::conflict(
            "the consent is not approved on chain (approve_consent must be signed by the root principal)",
        ));
    }
    let exp = c.expires_at.timestamp_millis();
    state.db.upsert_consent(
        &hex::encode(intent),
        c.mandate_id,
        "approved",
        None,
        b.approve_tx_hash.as_deref(),
        Some(c.amount),
        Some(&fmt_account(&c.pay_to)),
    )?;
    state.events.publish(
        events::CONSENT_APPROVED,
        json!({
            "intentHash": hex::encode(intent),
            "mandateId": c.mandate_id,
            "approveTxHash": b.approve_tx_hash,
            "amount": c.amount.to_string(),
            "payTo": fmt_account(&c.pay_to),
            "expiresAt": iso_ms(exp),
        }),
    );
    Ok(json!({
        "ok": true,
        "intentHash": hex::encode(intent),
        "approved": true,
        "mandateId": c.mandate_id,
        "expiresAt": iso_ms(exp),
    }))
}

// ---------------------------------------------------------------------------
// Emergency Kill Branch
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevokeBody {
    #[serde(default)]
    pub revoke_tx_hash: Option<String>,
    #[serde(default)]
    pub cis4_revoke_tx_hash: Option<String>,
}

/// Revoke a delegation credential with the Guardian emergency revocation
/// key (`revokeCredentialOther`), or as issuer if that key is not
/// registered. Returns the transaction hash.
pub async fn revoke_credential(state: &AppState, holder: [u8; 32], reason: &str) -> ApiResult<String> {
    let registry = state.contracts.cis4;
    let nonce = cis4::revocation_key_nonce(state.ledger.as_ref(), registry, state.guardian_pubkey())
        .await
        .ok()
        .flatten();
    let out = match nonce {
        Some(n) => {
            let param = cis4::revoke_other_param(
                registry,
                holder,
                &state.k3.signing,
                n,
                state.now_ms() + 300_000,
                Some(reason),
            );
            state
                .guardian_update(registry, &format!("{}.revokeCredentialOther", cis4::CONTRACT_NAME), param, CIS4_UPDATE_ENERGY)
                .await?
        }
        None => {
            state
                .guardian_update(
                    registry,
                    &format!("{}.revokeCredentialIssuer", cis4::CONTRACT_NAME),
                    cis4::revoke_issuer_param(holder, Some(reason)),
                    CIS4_UPDATE_ENERGY,
                )
                .await?
        }
    };
    if !out.success {
        return Err(ApiError::internal(format!(
            "credential revocation failed: {:?} {}",
            out.reject_code,
            out.reject_reason.unwrap_or_default()
        )));
    }
    Ok(out.tx_hash)
}

pub async fn revoke(state: &AppState, mandate_id: u64, b: RevokeBody) -> ApiResult<Value> {
    await_client_tx(state, "revokeTxHash", b.revoke_tx_hash.as_deref()).await?;
    await_client_tx(state, "cis4RevokeTxHash", b.cis4_revoke_tx_hash.as_deref()).await?;
    let view = state
        .mandates
        .get_mandate(mandate_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {mandate_id} does not exist")))?;
    if !view.effective_revoked {
        return Err(ApiError::conflict(format!(
            "mandate {mandate_id} is not revoked on chain: submit revoke_branch (root principal) first"
        )));
    }
    let subtree = state.mandates.subtree(&view).await?;
    let mut creds = vec![];
    let mut branch_root_revoke_tx = b.cis4_revoke_tx_hash.clone();
    for v in &subtree {
        let holder = v.node.cis4_holder_key.0;
        let holder_hex = hex::encode(holder);
        match cis4::credential_status(state.ledger.as_ref(), state.contracts.cis4, holder).await {
            Ok(cordon_core::base::cis4_types::CredentialStatus::Active) => {
                let tx = revoke_credential(state, holder, "Cordon Emergency Kill Branch").await?;
                state.db.set_credential_revoked(&holder_hex, &tx).ok();
                if v.node.id == mandate_id && branch_root_revoke_tx.is_none() {
                    branch_root_revoke_tx = Some(tx.clone());
                }
                creds.push(json!({ "mandateId": v.node.id, "holderKey": holder_hex, "status": "Revoked", "txHash": tx }));
            }
            Ok(s) => {
                if v.node.id == mandate_id {
                    if let Some(tx) = &b.cis4_revoke_tx_hash {
                        state.db.set_credential_revoked(&holder_hex, tx).ok();
                    }
                }
                creds.push(json!({ "mandateId": v.node.id, "holderKey": holder_hex, "status": cis4::status_str(s) }));
            }
            Err(r) if r.code == RejectCode::CredentialNotFound => {
                creds.push(json!({ "mandateId": v.node.id, "holderKey": holder_hex, "status": "NotFound" }));
            }
            Err(r) => return Err(ApiError::rejection(StatusCode::SERVICE_UNAVAILABLE, &r)),
        }
    }
    let revoked_at = view.revoked_at.map(|t| iso_ms(t.timestamp_millis()));
    let ids: Vec<u64> = subtree.iter().map(|v| v.node.id).collect();
    for id in &ids {
        for r in state.db.active_reservations(&fmt_account(&view.node.lock_account), state.now_ms())? {
            if r.mandate_id == *id {
                state.db.set_reservation_status(&r.decision_id, "cancelled", None)?;
            }
        }
    }
    state.events.publish(
        events::BRANCH_REVOKED,
        json!({
            "mandateId": mandate_id,
            "revokedAt": revoked_at,
            "revokeTxHash": b.revoke_tx_hash,
            "cis4RevokeTxHash": branch_root_revoke_tx,
            "revokedMandates": ids,
            "credentials": creds,
        }),
    );
    Ok(json!({
        "ok": true,
        "mandateId": mandate_id,
        "revokedAt": revoked_at,
        "cis4RevokeTxHash": branch_root_revoke_tx,
        "revokedMandates": ids,
        "credentials": creds,
    }))
}

// ---------------------------------------------------------------------------
// ZK prover / verifier
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProveRequest {
    pub cis4_holder_key: String,
    pub merchant_origin: String,
    pub pay_to: String,
    pub amount: Value,
    pub asset: String,
    pub challenge_nonce: String,
    #[serde(default)]
    pub required_statements: Vec<RequiredStatement>,
    /// Holder key override (otherwise the registered demo key is used).
    #[serde(default)]
    pub agent_priv_key_hex: Option<String>,
}

fn amount_string(v: &Value) -> ApiResult<String> {
    match v {
        Value::String(s) => Ok(s.trim().to_string()),
        Value::Number(n) if n.is_u64() => Ok(n.to_string()),
        _ => Err(ApiError::bad_request("amount must be a decimal string")),
    }
}

/// The holder's signing key: explicit, the demo key registered with the
/// mandate, or `DEMO_AGENT_K2_PRIVKEY_HEX`.
fn holder_signer(state: &AppState, holder: [u8; 32], explicit: Option<&str>) -> ApiResult<ed25519_dalek::SigningKey> {
    let mut candidates = vec![];
    if let Some(k) = explicit {
        candidates.push(k.to_string());
    }
    if let Some(k) = state.db.demo_privkey_for_holder(&hex::encode(holder))? {
        candidates.push(k);
    }
    if let Some(k) = &state.cfg.demo_agent_k2_privkey_hex {
        candidates.push(k.clone());
    }
    if let Some(w) = &state.world {
        candidates.extend(w.agent_keys().iter().map(|k| hex::encode(k.signing.to_bytes())));
        candidates.extend(w.subagent_keys().iter().map(|k| hex::encode(k.to_bytes())));
    }
    for c in candidates {
        if let Ok(k) = IndexedKey::from_secret_hex(0, 2, &c) {
            if k.public() == holder {
                return Ok(k.signing);
            }
        }
    }
    Err(ApiError::bad_request(
        "the Guardian holds no signing key for this holder; pass agentPrivKeyHex",
    ))
}

pub async fn zk_prove(state: &AppState, req: ProveRequest) -> ApiResult<Value> {
    let holder = hash_arg("cis4HolderKey", &req.cis4_holder_key)?;
    let row = state
        .db
        .credential(&hex::encode(holder))?
        .ok_or_else(|| ApiError::not_found("no delegation credential was issued for this holder key"))?;
    let status = cis4::credential_status(state.ledger.as_ref(), state.contracts.cis4, holder)
        .await
        .map_err(|r| ApiError::rejection(StatusCode::FORBIDDEN, &r))?;
    cis4::require_active(status).map_err(|r| ApiError::rejection(StatusCode::FORBIDDEN, &r))?;
    let signer = holder_signer(state, holder, req.agent_priv_key_hex.as_deref())?;
    let amount = amount_string(&req.amount)?;
    let challenge = zk_challenge(&req.merchant_origin, &req.pay_to, &amount, &req.asset, &req.challenge_nonce);
    let global = state.global().await?;
    let cred = credential::from_json(&row.credential_json)?;
    let pres = presentation::prove(global, &cred, &signer, &challenge, &req.required_statements)
        .map_err(|r| ApiError::rejection(StatusCode::UNPROCESSABLE_ENTITY, &r))?;
    Ok(json!({
        "challengeHex": hex::encode(challenge),
        "zkPresentation": pres,
        "holderKey": hex::encode(holder),
        "credentialStatus": cis4::status_str(status),
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyRequest {
    pub cis4_holder_key: String,
    pub challenge_hex: String,
    #[serde(default)]
    pub required_statements: Vec<RequiredStatement>,
    pub zk_presentation: Value,
}

pub async fn zk_verify(state: &AppState, req: VerifyRequest) -> ApiResult<Value> {
    let holder = hash_arg("cis4HolderKey", &req.cis4_holder_key)?;
    let challenge = hash_arg("challengeHex", &req.challenge_hex)?;
    let status = cis4::credential_status(state.ledger.as_ref(), state.contracts.cis4, holder).await;
    let status_s = match &status {
        Ok(s) => cis4::status_str(*s).to_string(),
        Err(r) if r.code == RejectCode::CredentialNotFound => "NotFound".into(),
        Err(r) => return Err(ApiError::rejection(StatusCode::SERVICE_UNAVAILABLE, r)),
    };
    let global = state.global().await?;
    let issuer_key = state.issuer_key().await;
    let crypto = presentation::verify(
        global,
        &req.zk_presentation,
        &challenge,
        state.contracts.cis4,
        issuer_key,
        Some(holder),
        &req.required_statements,
    );
    let status_check: Result<(), Rejection> = match status {
        Ok(s) => cis4::require_active(s),
        Err(r) => Err(r),
    };
    let (valid, detail, code) = match (&crypto, &status_check) {
        (Ok(_), Ok(())) => (true, None, None),
        (Err(r), _) | (Ok(_), Err(r)) => (false, Some(r.reason()), Some(r.code.as_str())),
    };
    // `reason` is the code (a merchant answers its customer with it), `detail` the text.
    Ok(json!({
        "valid": valid,
        "credentialStatus": status_s,
        "reason": code,
        "rejectCode": code,
        "detail": detail,
        "verified": crypto.ok(),
    }))
}

// ---------------------------------------------------------------------------
// Verify & Access
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaSessionRequest {
    pub principal_account: String,
    #[serde(default)]
    pub statements: Vec<String>,
    /// The WalletConnect topic the ID App was reached over; the request is bound
    /// to it. Without one, to the session id (demo attestation).
    #[serde(default)]
    pub connection_id: Option<String>,
}

pub async fn va_create(state: &AppState, req: VaSessionRequest) -> ApiResult<Value> {
    // On the simulated chain an empty principal is the world's.
    let principal = match (&state.world, req.principal_account.trim()) {
        (Some(w), "") => w.principal.address,
        _ => account_arg("principalAccount", &req.principal_account)?,
    };
    let statements = if req.statements.is_empty() {
        vec!["age18".to_string(), "eu".to_string(), "notSanctioned".to_string()]
    } else {
        req.statements.clone()
    };
    let stmts = va::parse_statements(&statements).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let connection = req.connection_id.as_deref().map(str::trim).filter(|c| !c.is_empty());
    if connection.is_some_and(|c| c.len() > 128) {
        return Err(ApiError::bad_request("connectionId: at most 128 characters"));
    }
    let id = cordon_core::hashing::random_nonce_hex();
    let mut nonce = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut nonce);
    let today = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(state.now_ms() as i64)
        .unwrap_or_else(chrono::Utc::now)
        .date_naive();
    let data = va::request_data(&stmts, nonce, connection.unwrap_or(&id), &state.va_policy, today);
    let vra = state.register_data(va::vra_payload(&data)?).await?;
    let vra_hash = hash_arg("vraTxHash", &vra.tx_hash)?;
    let request = va::verification_request(&data, &vra_hash);
    let request_json = serde_json::to_value(&request).map_err(|e| ApiError::internal(e.to_string()))?;
    let live = state.ledger.grpc_client().is_some();
    let row = VaSessionRow {
        id: id.clone(),
        principal_account: Some(fmt_account(&principal)),
        status: "pending".into(),
        vra_tx_hash: Some(vra.tx_hash.clone()),
        vaa_tx_hash: None,
        attributes: None,
        created_at: state.now_ms(),
        statements: stmts.iter().map(|s| s.as_str().to_string()).collect(),
        request: Some(request_json.clone()),
        mode: Some(if live { "live" } else { "demo" }.into()),
        failure_reason: None,
    };
    state.db.insert_va_session(&row)?;
    let base = &state.settings.public_url;
    let deeplink = format!("{base}/api/va/session/{id}/request");
    Ok(json!({
        "sessionId": id,
        "qrPayload": deeplink,
        "deeplink": deeplink,
        "request": request_json,
        "vraTxHash": vra.tx_hash,
        "vraExplorerUrl": state.explorer_tx(&vra.tx_hash),
        "statements": row.statements,
        "mode": row.mode,
        "presentationUrl": format!("{base}/api/va/session/{id}/presentation"),
        "demoAttestUrl": (state.settings.allow_demo_attest || state.world.is_some()).then(|| format!("{base}/api/va/session/{id}/demo-attest")),
    }))
}

pub fn va_status_json(s: &VaSessionRow) -> Value {
    json!({
        "sessionId": s.id,
        "status": s.status,
        "principalAccount": s.principal_account,
        "statements": s.statements,
        "vraTxHash": s.vra_tx_hash,
        "vaaTxHash": s.vaa_tx_hash,
        // By statement (`age18`, `eu`, `notSanctioned`), as the SDK reads them.
        "verifiedAttributes": (s.status == "verified")
            .then(|| s.statements.iter().map(|st| (st.clone(), Value::Bool(true))).collect::<serde_json::Map<_, _>>()),
        // As the CIS-4 credential carries them.
        "credentialAttributes": s.attributes,
        "mode": s.mode,
        "failureReason": s.failure_reason,
        "createdAt": s.created_at,
    })
}

fn pending_session(state: &AppState, id: &str) -> ApiResult<(VaSessionRow, VerificationRequest, Vec<va::VaStatement>)> {
    let s = state
        .db
        .va_session(id)?
        .ok_or_else(|| ApiError::not_found(format!("no V&A session {id}")))?;
    if s.status != "pending" {
        return Err(ApiError::conflict(format!("session {id} is already {}", s.status)));
    }
    let request: VerificationRequest = serde_json::from_value(s.request.clone().unwrap_or(Value::Null))
        .map_err(|e| ApiError::internal(format!("stored request: {e}")))?;
    let stmts = va::parse_statements(&s.statements).map_err(|e| ApiError::internal(format!("{e:#}")))?;
    Ok((s, request, stmts))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresentationBody {
    pub presentation: Value,
}

pub async fn va_presentation(state: &AppState, id: &str, b: PresentationBody) -> ApiResult<Value> {
    let (_s, request, stmts) = pending_session(state, id)?;
    let mut client = state.ledger.grpc_client().ok_or_else(|| {
        ApiError::bad_request("live V&A verification needs a Concordium node; use demo-attest on the simulator")
    })?;
    let pres = va::parse_presentation(&b.presentation).map_err(|e| ApiError::bad_request(format!("{e:#}")))?;
    let result = va::verify_on_node(&mut client, state.va_policy.network, &request, &pres)
        .await
        .map_err(|e| ApiError::unavailable(format!("{e:#}")))?;
    if !result.is_success() {
        let reason = format!("{result:?}");
        state.db.complete_va_session(id, "failed", None, None, None, "live", Some(&reason))?;
    } else {
        let record = va::audit_record(id, request, pres);
        let vaa = state.register_data(va::vaa_payload(&record)?).await?;
        let attrs = va::verified_attributes(&stmts);
        let var = serde_json::to_value(&record).unwrap_or(Value::Null);
        state
            .db
            .complete_va_session(id, "verified", Some(&vaa.tx_hash), Some(&attrs), Some(&var), "live", None)?;
    }
    // As `GET /api/va/session/:id` answers.
    let row = state.db.va_session(id)?.ok_or_else(|| ApiError::not_found(format!("no V&A session {id}")))?;
    Ok(va_status_json(&row))
}

pub async fn va_demo_attest(state: &AppState, id: &str) -> ApiResult<Value> {
    if !state.settings.allow_demo_attest && state.world.is_none() {
        return Err(ApiError::forbidden(
            "demo attestation is disabled (set GUARDIAN_ALLOW_DEMO_ATTEST=1 to enable it)",
        ));
    }
    let (s, request, stmts) = pending_session(state, id)?;
    let principal = s.principal_account.clone().unwrap_or_default();
    let var = va::demo_audit_record(id, &request, &principal, &stmts, state.now_ms());
    let vaa = state.register_data(va::demo_vaa_payload(&var)?).await?;
    let attrs = va::verified_attributes(&stmts);
    state.db.complete_va_session(
        id,
        "verified",
        Some(&vaa.tx_hash),
        Some(&attrs),
        Some(&var),
        "demo-attestation",
        None,
    )?;
    Ok(json!({
        "sessionId": id,
        "status": "verified",
        "vaaTxHash": vaa.tx_hash,
        "vaaExplorerUrl": state.explorer_tx(&vaa.tx_hash),
        "verifiedAttributes": attrs,
        "mode": "demo-attestation",
    }))
}

// ---------------------------------------------------------------------------
// Settlement callback from the facilitator
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettledBody {
    pub decision_id: String,
    #[serde(default)]
    pub tx_hash: Option<String>,
    #[serde(default = "default_true")]
    pub success: bool,
    #[serde(default)]
    pub error: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Book a finalized payment: `record_draw` from the Guardian account and
/// release the reservation.
pub async fn settled(state: &AppState, b: SettledBody) -> ApiResult<Value> {
    let res = state
        .db
        .reservation(&b.decision_id)?
        .ok_or_else(|| ApiError::not_found(format!("no reservation for decision {}", b.decision_id)))?;
    if res.status == "settled" {
        return Ok(json!({ "ok": true, "decisionId": b.decision_id, "alreadySettled": true }));
    }
    if !b.success {
        state.db.set_reservation_status(&b.decision_id, "failed", b.tx_hash.as_deref())?;
        return Ok(json!({ "ok": true, "decisionId": b.decision_id, "status": "failed", "error": b.error }));
    }
    let tx_hex = b
        .tx_hash
        .clone()
        .or_else(|| res.tx_hash.clone())
        .ok_or_else(|| ApiError::bad_request("txHash is required"))?;
    let tx_hash = hash_arg("txHash", &tx_hex)?;
    // Only book transactions that actually finalized successfully.
    let out = state.ledger.wait_finalized(&tx_hash, Duration::from_secs(30)).await?;
    if !out.success {
        state.db.set_reservation_status(&b.decision_id, "failed", Some(&tx_hex))?;
        return Err(ApiError::conflict(format!("transaction {tx_hex} did not succeed")));
    }
    let decision = hash_arg("decisionId", &b.decision_id)?;
    let pay_to = res
        .pay_to
        .as_deref()
        .map(parse_account)
        .transpose()
        .map_err(|e| ApiError::internal(format!("stored payTo: {e}")))?
        .ok_or_else(|| ApiError::internal("reservation has no payTo"))?;
    let intent = res.intent_hash.as_deref().and_then(parse_hash_hex).map(HashSha2256);
    let p = RecordDrawParams {
        mandate_id: res.mandate_id,
        decision_id: HashSha2256(decision),
        amount: res.amount,
        tx_hash: HashSha2256(tx_hash),
        pay_to,
        intent_hash: intent,
    };
    let rd = state
        .guardian_update(state.contracts.mandate, "cordon_mandate.record_draw", to_param(&p), MANDATE_UPDATE_ENERGY)
        .await?;
    let duplicate = rd.reject_code == RejectCode::DuplicateDecisionId.contract_code();
    if !rd.success && !duplicate {
        let r = outcome_rejection(&rd);
        tracing::error!("record_draw for {} failed: {}", b.decision_id, r.reason());
        return Err(ApiError::rejection(StatusCode::BAD_GATEWAY, &r));
    }
    state.db.set_reservation_status(&b.decision_id, "settled", Some(&tx_hex))?;
    if let Some(i) = &res.intent_hash {
        state.db.upsert_consent(i, res.mandate_id, "consumed", None, None, None, None)?;
    }
    let ev = json!({
        "decisionId": b.decision_id,
        "mandateId": res.mandate_id,
        "txHash": tx_hex,
        "explorerUrl": state.explorer_tx(&tx_hex),
        "amount": res.amount.to_string(),
        "payTo": res.pay_to,
        "lockAccount": res.lock_account,
        "recordDrawTxHash": rd.tx_hash,
        "auditSeq": res.audit_seq,
    });
    state.events.publish(events::PAYMENT_SETTLED, ev.clone());
    if let Ok(Some(v)) = state.mandates.get_mandate(res.mandate_id).await {
        let mv = mandate_json(state, &v, &mut HashMap::new()).await;
        state.events.publish(events::MANDATE_UPDATED, json!({ "mandateId": res.mandate_id, "reason": "draw_recorded", "mandate": mv }));
    }
    Ok(json!({ "ok": true, "recordDrawTxHash": rd.tx_hash, "settled": ev }))
}
