//! `/api/dev/*`: drives the simulated world on the in-memory ledger (only
//! mounted when the Guardian runs on it). Lets the dashboard and the tests
//! play the principal, the agents and the merchants without wallets:
//! create + register a mandate, sub-delegate, approve consents, revoke,
//! advance the clock, and run a complete x402 purchase in-process.

use crate::agent;
use crate::cosign::{self, CosignRequest};
use crate::demo::{demo_offers, DemoMandateParams, DemoWorld};
use crate::error::{ApiError, ApiResult};
use crate::flows::{self, de_opt_u64};
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use cordon_core::address::{fmt_account, parse_account};
use cordon_core::mandate::P11LockRecipients;
use cordon_core::errors::RejectCode;
use cordon_core::tx::SignedTransactionJson;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

type S = State<Arc<AppState>>;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/dev/world", get(world))
        .route("/api/dev/offers", get(offers))
        .route("/api/dev/payment-required", get(payment_required))
        .route("/api/dev/mandates", post(create_mandate))
        .route("/api/dev/mandates/:id/sub-delegate", post(sub_delegate))
        .route("/api/dev/mandates/:id/revoke", post(revoke))
        .route("/api/dev/consents/:intent/approve", post(approve))
        .route("/api/dev/time/advance", post(advance_time))
        .route("/api/dev/purchase", post(purchase))
        // The SDK's mock-backend endpoints (`GuardianClient.mock*`): what the
        // principal's wallet and the node do on the live network.
        .route("/mock/mandates", post(mock_create_mandate))
        .route("/mock/sub-delegate", post(mock_sub_delegate))
        .route("/mock/nonce/:account", get(mock_nonce))
}

fn world_of(s: &AppState) -> ApiResult<Arc<DemoWorld>> {
    s.world
        .clone()
        .ok_or_else(|| ApiError::not_found("dev endpoints exist only on the in-memory ledger"))
}

async fn world(State(s): S) -> ApiResult<Json<Value>> {
    let w = world_of(&s)?;
    let mut v = w.world_json();
    v["nowMs"] = json!(s.now_ms());
    v["lockAccountBalance"] = json!(s
        .ledger
        .account(&w.lock_account)
        .await
        .ok()
        .map(|a| a.token_balance(&s.cfg.plt_token_id).unwrap_or(0).to_string()));
    Ok(Json(v))
}

async fn offers(State(s): S) -> ApiResult<Json<Value>> {
    let w = world_of(&s)?;
    let list: Vec<Value> = demo_offers()
        .into_iter()
        .map(|o| {
            json!({
                "path": o.path,
                "merchant": o.merchant,
                "amount": o.amount.to_string(),
                "scopeBit": o.scope_bit,
                "requiredStatements": o.required_statements.iter().map(|(a, v)| json!({ "attribute": a, "eq": v })).collect::<Vec<_>>(),
                "paymentRequired": w.payment_required(o.path, None).ok(),
            })
        })
        .collect();
    Ok(Json(json!({ "offers": list })))
}

#[derive(Debug, Deserialize)]
struct PrQuery {
    path: String,
    nonce: Option<String>,
}

async fn payment_required(State(s): S, Query(q): Query<PrQuery>) -> ApiResult<Json<Value>> {
    let w = world_of(&s)?;
    Ok(Json(w.payment_required(&q.path, q.nonce.as_deref())?))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevMandateBody {
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub total_cap: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub max_per_tx: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub daily_limit: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub human_consent_threshold: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub expiry_ms: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub allowed_scope_mask: Option<u64>,
    #[serde(default)]
    pub require_verified_merchant: Option<bool>,
    /// Skip the automatic Verify & Access demo attestation.
    #[serde(default)]
    pub skip_va: bool,
    /// ISO 8601, in place of `expiryMs` (the SDK's `CreateMandateParams`).
    #[serde(default)]
    pub expiry: Option<String>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub max_depth: Option<u64>,
    /// `"Any"` or `{ "Limited": [accounts] }`.
    #[serde(default)]
    pub recipients: Option<Value>,
    #[serde(default)]
    pub label: Option<String>,
    /// The principal is the simulated world's: accepted and ignored.
    #[serde(default)]
    pub principal_account: Option<String>,
}

fn iso_ms(name: &str, s: &str) -> ApiResult<u64> {
    chrono::DateTime::parse_from_rfc3339(s.trim())
        .map(|d| d.timestamp_millis().max(0) as u64)
        .map_err(|e| ApiError::bad_request(format!("{name} is not an ISO 8601 date: {e}")))
}

fn recipients_arg(v: Option<&Value>) -> ApiResult<Option<P11LockRecipients>> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s == "Any" => Ok(Some(P11LockRecipients::Any)),
        Some(Value::Object(o)) if o.get("Limited").is_some_and(Value::is_array) => {
            let list = o["Limited"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    a.as_str()
                        .ok_or_else(|| ApiError::bad_request("recipients.Limited holds account addresses"))
                        .and_then(|a| parse_account(a).map_err(|e| ApiError::bad_request(format!("recipients: {e}"))))
                })
                .collect::<ApiResult<Vec<_>>>()?;
            Ok(Some(P11LockRecipients::Limited(list)))
        }
        Some(other) => Err(ApiError::bad_request(format!("recipients must be \"Any\" or {{\"Limited\": [...]}}, got {other}"))),
    }
}

/// Verify & Access (demo attestation) + `create_mandate` + register-local:
/// everything the dashboard's onboarding does with the principal's wallet.
pub async fn dev_create_mandate(s: &AppState, b: DevMandateBody) -> ApiResult<Value> {
    let w = world_of(s)?;
    let principal = fmt_account(&w.principal.address);
    let mut va = Value::Null;
    let mut vaa_hash = None;
    if !b.skip_va {
        va = match s.db.latest_verified_va(&principal)? {
            Some(row) => flows::va_status_json(&row),
            None => {
                let created = flows::va_create(
                    s,
                    flows::VaSessionRequest {
                        principal_account: principal.clone(),
                        statements: vec!["age18".into(), "eu".into(), "notSanctioned".into()],
                        connection_id: None,
                    },
                )
                .await?;
                let id = created["sessionId"].as_str().unwrap_or_default().to_string();
                flows::va_demo_attest(s, &id).await?
            }
        };
        vaa_hash = va["vaaTxHash"].as_str().and_then(crate::chain_ops::parse_hash_hex);
    }
    let d = DemoMandateParams::default();
    let expiry_ms = match (&b.expiry_ms, &b.expiry) {
        (Some(ms), _) => Some(*ms),
        (None, Some(iso)) => Some(iso_ms("expiry", iso)?),
        (None, None) => None,
    };
    let recipients = recipients_arg(b.recipients.as_ref())?.unwrap_or_else(|| d.recipients.clone());
    let p = DemoMandateParams {
        total_cap: b.total_cap.unwrap_or(d.total_cap),
        max_per_tx: b.max_per_tx.unwrap_or(d.max_per_tx),
        daily_limit: b.daily_limit.unwrap_or(d.daily_limit),
        human_consent_threshold: b.human_consent_threshold.unwrap_or(d.human_consent_threshold),
        expiry_ms,
        max_depth: b.max_depth.map(|v| v.min(u8::MAX as u64) as u8).unwrap_or(d.max_depth),
        recipients,
        allowed_scope_mask: b.allowed_scope_mask.unwrap_or(d.allowed_scope_mask),
        require_verified_merchant: b.require_verified_merchant.unwrap_or(d.require_verified_merchant),
        vaa_anchor_hash: vaa_hash,
        ..d
    };
    // The first root mandate takes the world's Lock Account; each further
    // one a new Lock Account (its `k2` holds one CIS-4 credential).
    let (lock, k2) = if s.db.credential(&hex::encode(w.k2.public()))?.is_none() {
        (w.lock_account, w.k2.clone())
    } else {
        w.new_lock()?
    };
    let p = DemoMandateParams { lock: Some((lock, k2.clone())), ..p };
    let (id, out) = w.create_mandate(&p)?;
    let reg = flows::register_local(
        s,
        flows::RegisterLocalRequest {
            create_tx_hash: Some(out.tx_hash.clone()),
            mandate_id: id,
            lock_account: fmt_account(&lock),
            agent_pub_key: hex::encode(k2.public()),
            agent_priv_key_demo: Some(hex::encode(k2.signing.to_bytes())),
        },
    )
    .await?;
    if let Some(l) = b.label.as_deref().filter(|l| !l.trim().is_empty()) {
        s.db.set_mandate_label(id, l.trim())?;
    }
    Ok(json!({
        "mandateId": id,
        "createTxHash": out.tx_hash,
        "va": va,
        "registration": reg,
    }))
}

async fn create_mandate(State(s): S, Json(b): Json<DevMandateBody>) -> ApiResult<Json<Value>> {
    Ok(Json(dev_create_mandate(&s, b).await?))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevSubDelegateBody {
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub total_cap: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub max_per_tx: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub scope_mask: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub expiry_ms: Option<u64>,
}

/// The orchestrator sub-delegates to the cross-chain sub-agent; the child
/// gets its own CIS-4 credential on the sub-agent's key.
pub async fn dev_sub_delegate(s: &AppState, parent: u64, b: DevSubDelegateBody) -> ApiResult<Value> {
    let w = world_of(s)?;
    let parent_view = s
        .mandates
        .get_mandate(parent)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {parent} does not exist")))?;
    let sender = parent_view.node.agent_account;
    let expiry = b
        .expiry_ms
        .unwrap_or_else(|| (s.now_ms() + 86_400_000).min(parent_view.node.expiry.timestamp_millis()));
    let out = w.sub_delegate(
        sender,
        parent,
        w.subagent.address,
        w.subagent_token_id,
        w.subagent_key.verifying_key().to_bytes(),
        b.total_cap.unwrap_or(10_000_000),
        b.max_per_tx.unwrap_or(2_000_000),
        b.scope_mask.unwrap_or(1),
        expiry,
    )?;
    if !out.success {
        let r = crate::chain_ops::outcome_rejection(&out);
        return Err(ApiError::rejection(axum::http::StatusCode::UNPROCESSABLE_ENTITY, &r));
    }
    let rv = out.return_value.clone().unwrap_or_default();
    let child: u64 = cordon_core::mandate::from_return(&hex::decode(rv).map_err(|e| ApiError::internal(e.to_string()))?)?;
    let reg = flows::register_local(
        s,
        flows::RegisterLocalRequest {
            create_tx_hash: Some(out.tx_hash.clone()),
            mandate_id: child,
            lock_account: fmt_account(&w.lock_account),
            agent_pub_key: hex::encode(w.subagent_key.verifying_key().to_bytes()),
            agent_priv_key_demo: None,
        },
    )
    .await?;
    Ok(json!({ "mandateId": child, "parentId": parent, "subDelegateTxHash": out.tx_hash, "registration": reg }))
}

async fn sub_delegate(State(s): S, Path(id): Path<u64>, Json(b): Json<DevSubDelegateBody>) -> ApiResult<Json<Value>> {
    Ok(Json(dev_sub_delegate(&s, id, b).await?))
}

/// The principal's Emergency Kill Branch: `revoke_branch` on chain, the
/// branch credential revoked with the principal's revocation key, then the
/// Guardian revokes the rest of the subtree.
pub async fn dev_revoke(s: &AppState, id: u64) -> ApiResult<Value> {
    let w = world_of(s)?;
    let out = w.revoke_branch(id)?;
    if !out.success {
        let r = crate::chain_ops::outcome_rejection(&out);
        return Err(ApiError::rejection(axum::http::StatusCode::UNPROCESSABLE_ENTITY, &r));
    }
    let view = s
        .mandates
        .get_mandate(id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {id} does not exist")))?;
    let cis4_tx = match w
        .revoke_credential_other(view.node.cis4_holder_key.0, "principal Emergency Kill Branch")
        .await
    {
        Ok(o) if o.success => Some(o.tx_hash),
        Ok(o) => {
            tracing::warn!("principal revokeCredentialOther failed: {:?}", o.reject_reason);
            None
        }
        Err(e) => {
            tracing::warn!("principal revokeCredentialOther: {e:#}");
            None
        }
    };
    flows::revoke(
        s,
        id,
        flows::RevokeBody {
            revoke_tx_hash: Some(out.tx_hash),
            cis4_revoke_tx_hash: cis4_tx,
        },
    )
    .await
}

async fn revoke(State(s): S, Path(id): Path<u64>) -> ApiResult<Json<Value>> {
    Ok(Json(dev_revoke(&s, id).await?))
}

pub async fn dev_approve(s: &AppState, intent_hex: &str) -> ApiResult<Value> {
    let w = world_of(s)?;
    let intent = crate::chain_ops::parse_hash_hex(intent_hex)
        .ok_or_else(|| ApiError::bad_request("intentHash must be 32 bytes of hex"))?;
    let out = w.approve_consent(intent)?;
    if !out.success {
        let r = crate::chain_ops::outcome_rejection(&out);
        return Err(ApiError::rejection(axum::http::StatusCode::UNPROCESSABLE_ENTITY, &r));
    }
    flows::approve_consent(s, intent_hex, flows::ApproveBody { approve_tx_hash: Some(out.tx_hash) }).await
}

async fn approve(State(s): S, Path(intent): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(dev_approve(&s, &intent).await?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdvanceBody {
    #[serde(default, deserialize_with = "de_opt_u64")]
    ms: Option<u64>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    seconds: Option<u64>,
}

async fn advance_time(State(s): S, Json(b): Json<AdvanceBody>) -> ApiResult<Json<Value>> {
    let w = world_of(&s)?;
    let ms = b.ms.unwrap_or(0) + b.seconds.unwrap_or(0) * 1000;
    w.ledger.advance_time(ms);
    Ok(Json(json!({ "nowMs": s.now_ms(), "advancedMs": ms })))
}

// ---------------------------------------------------------------------------
// In-process purchase (agent + facilitator roles)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseBody {
    pub path: String,
    #[serde(deserialize_with = "flows::de_u64")]
    pub mandate_id: u64,
    /// Approve a `HumanConsentRequired` as the principal and retry.
    #[serde(default)]
    pub auto_approve: bool,
    /// Skip the ZK presentation even if the merchant requires one.
    #[serde(default)]
    pub skip_zk: bool,
}

/// Run one purchase end to end: 402 → (ZK proof) → k2 → co-sign → sponsor
/// signature → submit → finalization → `record_draw`.
pub async fn dev_purchase(s: &AppState, b: PurchaseBody) -> ApiResult<Value> {
    let w = world_of(s)?;
    let pr = w.payment_required(&b.path, None)?;
    let view = s
        .mandates
        .get_mandate(b.mandate_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {} does not exist", b.mandate_id)))?;
    let lock = view.node.lock_account;
    let holder_hex = hex::encode(view.node.cis4_holder_key.0);
    let mut steps = vec![];
    let mut consent = Value::Null;
    for attempt in 0..2 {
        let nonce = crate::api::expected_nonce(s, &lock)
            .await
            .ok_or_else(|| ApiError::unavailable("cannot read the Lock Account nonce"))?;
        let k2 = w.k2_for(&lock).unwrap_or_else(|| w.k2.clone());
        let draft = agent::draft_payment(&pr, lock, nonce, s.now_ms() / 1000 + 50, b.mandate_id, s.cfg.plt_decimals, &k2)?;
        let mut zk = None;
        if !b.skip_zk {
            if let Some(req) = draft.prove_request(&holder_hex) {
                let req: flows::ProveRequest = serde_json::from_value(req).map_err(|e| ApiError::internal(e.to_string()))?;
                match flows::zk_prove(s, req).await {
                    Ok(p) => {
                        steps.push(json!({ "step": "zk_prove", "ok": true, "challengeHex": p["challengeHex"] }));
                        zk = Some(p["zkPresentation"].clone());
                    }
                    Err(e) => steps.push(json!({ "step": "zk_prove", "ok": false, "error": e.body })),
                }
            }
        }
        let r = cosign::cosign(
            s,
            CosignRequest {
                mandate_id: b.mandate_id,
                payment_requirements: pr.clone(),
                partial_signed_tx: serde_json::to_value(draft.tx.to_json()).unwrap_or(Value::Null),
                scope_bit: draft.requirement.mandate_ext().map(|e| e.scope_bit),
                zk_presentation: zk.clone(),
                resource_url: draft.resource_url.clone(),
            },
        )
        .await;
        steps.push(json!({ "step": "cosign", "status": r.status.as_u16(), "body": r.body }));
        if !r.status.is_success() {
            let code = r.body["rejectCode"].as_str().unwrap_or_default();
            if attempt == 0 && b.auto_approve && code == RejectCode::HumanConsentRequired.as_str() {
                let intent = r.body["pendingConsent"]["intentHash"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| draft.intent_hash_hex());
                consent = dev_approve(s, &intent).await?;
                steps.push(json!({ "step": "approve_consent", "ok": true, "intentHash": intent }));
                continue;
            }
            return Ok(json!({ "ok": false, "path": b.path, "denied": r.body, "steps": steps }));
        }
        // Facilitator role: sponsor signature, submit, finalization.
        let signed: SignedTransactionJson = serde_json::from_value(r.body["signedTransaction"].clone())
            .map_err(|e| ApiError::internal(format!("signedTransaction: {e}")))?;
        let mut tx = signed.parse().map_err(|r| ApiError::internal(r.reason()))?;
        let sponsor_key = w
            .sponsor
            .key_at(0, 0)
            .ok_or_else(|| ApiError::internal("sponsor key missing"))?;
        tx.sign_sponsor(&[sponsor_key]);
        let hash = s.ledger.submit(&tx.to_block_item()).await?;
        let out = s.ledger.wait_finalized(&hash, Duration::from_secs(30)).await?;
        let decision = r.body["decisionId"].as_str().unwrap_or_default().to_string();
        let settled = flows::settled(
            s,
            flows::SettledBody {
                decision_id: decision.clone(),
                tx_hash: Some(out.tx_hash.clone()),
                success: out.success,
                error: out.reject_reason.clone(),
            },
        )
        .await?;
        steps.push(json!({ "step": "settle", "txHash": out.tx_hash, "success": out.success }));
        let payload = agent::payment_payload(&draft, &r.body, &holder_hex, zk)?;
        return Ok(json!({
            "ok": out.success,
            "path": b.path,
            "decisionId": decision,
            "txHash": out.tx_hash,
            "auditSeq": r.body["auditSeq"],
            "consent": consent,
            "settled": settled,
            "xPayment": payload.to_header(),
            "steps": steps,
        }));
    }
    Ok(json!({ "ok": false, "path": b.path, "steps": steps }))
}

async fn purchase(State(s): S, Json(b): Json<PurchaseBody>) -> ApiResult<Json<Value>> {
    Ok(Json(dev_purchase(&s, b).await?))
}

// ---------------------------------------------------------------------------
// The SDK's mock-backend endpoints
// ---------------------------------------------------------------------------

/// `POST /mock/mandates` (`CreateMandateParams`): the principal creates and
/// registers a root mandate. Answers like `GET /api/mandates/:id`.
async fn mock_create_mandate(State(s): S, crate::api::Body(b): crate::api::Body<DevMandateBody>) -> ApiResult<Json<Value>> {
    let created = dev_create_mandate(&s, b).await?;
    let id = created["mandateId"]
        .as_u64()
        .ok_or_else(|| ApiError::internal("create_mandate returned no id"))?;
    Ok(Json(crate::api::mandate_details(&s, id).await?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MockSubDelegateBody {
    #[serde(deserialize_with = "flows::de_u64")]
    pub parent_id: u64,
    /// Empty: the simulated sub-agent's account.
    #[serde(default)]
    pub child_agent_account: Option<String>,
    #[serde(default, deserialize_with = "de_opt_u64")]
    pub child_agent_token_id: Option<u64>,
    /// Empty: the simulated sub-agent's key (the Guardian can prove with it).
    #[serde(default)]
    pub child_cis4_holder_key: Option<String>,
    #[serde(deserialize_with = "flows::de_u64")]
    pub total_cap: u64,
    #[serde(deserialize_with = "flows::de_u64")]
    pub max_per_tx: u64,
    #[serde(deserialize_with = "flows::de_u64")]
    pub daily_limit: u64,
    #[serde(deserialize_with = "flows::de_u64")]
    pub human_consent_threshold: u64,
    /// ISO 8601.
    pub expiry: String,
    #[serde(deserialize_with = "flows::de_u64")]
    pub allowed_scope_mask: u64,
    #[serde(default)]
    pub recipients: Option<Value>,
    #[serde(default)]
    pub label: Option<String>,
}

/// `POST /mock/sub-delegate`: the parent's agent calls `sub_delegate`. The
/// contract's refusal is an answer (`409 { ok: false, rejectCode, reason }`).
async fn mock_sub_delegate(State(s): S, crate::api::Body(b): crate::api::Body<MockSubDelegateBody>) -> ApiResult<Json<Value>> {
    let w = world_of(&s)?;
    let parent = s
        .mandates
        .get_mandate(b.parent_id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {} does not exist", b.parent_id)))?;
    let child_account = match b.child_agent_account.as_deref().filter(|a| !a.trim().is_empty()) {
        Some(a) => parse_account(a).map_err(|e| ApiError::bad_request(format!("childAgentAccount: {e}")))?,
        None => w.subagent.address,
    };
    let holder: [u8; 32] = match b.child_cis4_holder_key.as_deref().filter(|k| !k.trim().is_empty()) {
        Some(k) => crate::chain_ops::parse_hash_hex(k)
            .ok_or_else(|| ApiError::bad_request("childCis4HolderKey must be 32 bytes of hex"))?,
        // The sub-agent's key, or a new one once it holds a credential.
        None => {
            let first = w.subagent_key.verifying_key().to_bytes();
            if s.db.credential(&hex::encode(first))?.is_none() {
                first
            } else {
                w.new_subagent_key()?.verifying_key().to_bytes()
            }
        }
    };
    let p = cordon_core::mandate::SubDelegateParams {
        parent_id: b.parent_id,
        child_agent_account: child_account,
        child_agent_token_id: b.child_agent_token_id.unwrap_or(w.subagent_token_id),
        child_cis4_holder_key: cordon_core::base::contracts_common::PublicKeyEd25519(holder),
        total_cap: b.total_cap,
        max_per_tx: b.max_per_tx,
        daily_limit: b.daily_limit,
        human_consent_threshold: b.human_consent_threshold,
        expiry: cordon_core::mandate::ts_ms(iso_ms("expiry", &b.expiry)?),
        allowed_scope_mask: b.allowed_scope_mask,
        recipients: recipients_arg(b.recipients.as_ref())?.unwrap_or(P11LockRecipients::Any),
    };
    let out = w.sub_delegate_params(parent.node.agent_account, &p)?;
    if !out.success {
        let r = crate::chain_ops::outcome_rejection(&out);
        return Err(ApiError {
            status: axum::http::StatusCode::CONFLICT,
            body: json!({ "ok": false, "rejectCode": r.code.as_str(), "reason": r.reason() }),
        });
    }
    let rv = out.return_value.clone().unwrap_or_default();
    let child: u64 = cordon_core::mandate::from_return(&hex::decode(rv).map_err(|e| ApiError::internal(e.to_string()))?)?;
    flows::register_local(
        &s,
        flows::RegisterLocalRequest {
            create_tx_hash: Some(out.tx_hash.clone()),
            mandate_id: child,
            lock_account: fmt_account(&parent.node.lock_account),
            agent_pub_key: hex::encode(holder),
            agent_priv_key_demo: None,
        },
    )
    .await?;
    if let Some(l) = b.label.as_deref().filter(|l| !l.trim().is_empty()) {
        s.db.set_mandate_label(child, l.trim())?;
    }
    let mut v = crate::api::mandate_details(&s, child).await?;
    v["ok"] = json!(true);
    v["subDelegateTxHash"] = json!(out.tx_hash);
    Ok(Json(v))
}

/// `GET /mock/nonce/:account`: the next nonce the Guardian will accept (the
/// chain's, plus the payments it co-signed that are still in flight).
async fn mock_nonce(State(s): S, Path(account): Path<String>) -> ApiResult<Json<Value>> {
    let a = parse_account(&account).map_err(|e| ApiError::bad_request(format!("account: {e}")))?;
    let nonce = crate::api::expected_nonce(&s, &a)
        .await
        .ok_or_else(|| ApiError::unavailable("cannot read the account's nonce"))?;
    Ok(Json(json!({ "account": fmt_account(&a), "nonce": nonce })))
}
