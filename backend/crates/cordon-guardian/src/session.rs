//! `/api/demo/session*`: a visitor without a wallet tries Cordon on the live
//! network (mounted when `GUARDIAN_DEMO_SESSIONS` is on).
//!
//! A session is a sub-mandate of the demo's mandate, on its own CIS-4 holder
//! key and with a small budget. The demo's root principal is the Guardian's
//! own account, so the Guardian signs what the principal's wallet would:
//! `sub_delegate`, `approve_consent`, `revoke_branch`. That makes this a
//! guided demo and not self-custody; the token given at the start is the only
//! thing that speaks for a session's mandate.
//!
//! The session's agent signs payments with the Lock Account's published `k2`,
//! as every sub-mandate of that account does: one visitor cannot reach past
//! their own budget with it, the Guardian co-signs per mandate.

use crate::api::Body;
use crate::chain_ops::{outcome_rejection, parse_hash_hex, MandateClient, MANDATE_UPDATE_ENERGY};
use crate::cosign::iso_ms;
use crate::db::DemoSession;
use crate::error::{ApiError, ApiResult};
use crate::flows;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use cordon_core::address::fmt_account;
use cordon_core::base::contracts_common::PublicKeyEd25519;
use cordon_core::chain::TxOutcome;
use cordon_core::hashing::sha256;
use cordon_core::mandate::{
    to_param, ts_ms, ApproveConsentParams, HashSha2256, ReclaimParams, RevokeBranchParams, SubDelegateParams,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

type S = State<Arc<AppState>>;

/// How long a session's mandate lasts.
const TTL_MS: u64 = 60 * 60 * 1000;
/// Sessions open at once, in all and for one address: each holds its budget
/// out of the parent's, and costs the Guardian three transactions to open.
const MAX_OPEN: usize = 20;
const MAX_OPEN_PER_IP: usize = 2;

/// One session opens at a time: the limits are read and written under this.
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/demo/session", post(start))
        .route("/api/demo/session/:id/approve", post(approve))
        .route("/api/demo/session/:id/revoke", post(revoke))
}

/// A call of the mandate contract as the demo's principal. On the simulated
/// chain that is the world's principal; on the live one, the Guardian.
async fn principal_update(s: &AppState, entry: &str, param: Vec<u8>) -> ApiResult<TxOutcome> {
    let name = MandateClient::receive_name(entry);
    let out = match &s.world {
        Some(w) => w.ledger.update_as(w.principal.address, s.contracts.mandate, &name, param)?,
        None => s.guardian_update(s.contracts.mandate, &name, param, MANDATE_UPDATE_ENERGY).await?,
    };
    if !out.success {
        return Err(ApiError::rejection(StatusCode::UNPROCESSABLE_ENTITY, &outcome_rejection(&out)));
    }
    Ok(out)
}

/// The caller as the proxy in front reports them: the last hop of
/// `X-Forwarded-For`, which the proxy wrote itself.
fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "direct".into())
}

fn random_hex() -> ([u8; 32], String) {
    let mut bytes = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    (bytes, hex::encode(bytes))
}

fn token_hash(token: &str) -> String {
    hex::encode(sha256(token.as_bytes()))
}

fn busy(message: &str) -> ApiError {
    ApiError::new(StatusCode::TOO_MANY_REQUESTS, "DEMO_BUSY", message)
}

/// `POST /api/demo/session`: a sub-mandate for the caller, registered and
/// ready to spend. Answers `{ mandateId, token, expiresAt }`.
async fn start(State(s): S, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let terms = s
        .settings
        .demo_sessions
        .ok_or_else(|| ApiError::not_found("demo sessions are off"))?;
    let _one = OPENING.lock().await;
    let now = s.now_ms();
    let ip = client_ip(&headers);
    let open: Vec<DemoSession> = s.db.open_demo_sessions()?.into_iter().filter(|o| o.expires_at > now).collect();
    if open.len() >= MAX_OPEN {
        return Err(busy("every demo session is taken; one frees up within the hour"));
    }
    if open.iter().filter(|o| o.ip == ip).count() >= MAX_OPEN_PER_IP {
        return Err(busy("this address already has its demo sessions open; end one first"));
    }
    let parent = s
        .mandates
        .get_mandate(terms.parent)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("the demo's mandate {} does not exist", terms.parent)))?
        .node;
    let (secret, secret_hex) = random_hex();
    let holder = ed25519_dalek::SigningKey::from_bytes(&secret).verifying_key().to_bytes();
    let expires_at = (now + TTL_MS).min(parent.expiry.timestamp_millis());
    let p = SubDelegateParams {
        parent_id: parent.id,
        // The session's agent is the parent's: it signs with the same key of
        // the Lock Account, under a mandate and a credential of its own.
        child_agent_account: parent.agent_account,
        child_agent_token_id: parent.agent_token_id,
        child_cis4_holder_key: PublicKeyEd25519(holder),
        total_cap: terms.cap,
        // The 3-minute demo's ratios: 50 in all, 20 a purchase, asking above 15.
        max_per_tx: (terms.cap * 2 / 5).min(parent.max_per_tx),
        daily_limit: terms.cap.min(parent.daily_limit),
        human_consent_threshold: (terms.cap * 3 / 10).min(parent.human_consent_threshold),
        expiry: ts_ms(expires_at),
        allowed_scope_mask: parent.allowed_scope_mask,
        recipients: parent.recipients.clone(),
    };
    let out = principal_update(&s, "sub_delegate", to_param(&p)).await.map_err(|e| {
        if e.body["rejectCode"] == "AttenuationViolation" {
            busy("the demo's budget is all handed out; try again in a few minutes")
        } else {
            e
        }
    })?;
    // The node reports no return value: the child is the one on the new key.
    let children = s.mandates.get_mandate(parent.id).await?.map(|v| v.children).unwrap_or_default();
    let mut id = None;
    for child in children.into_iter().rev() {
        if s.mandates.get_mandate(child).await?.is_some_and(|v| v.node.cis4_holder_key.0 == holder) {
            id = Some(child);
            break;
        }
    }
    let id = id.ok_or_else(|| ApiError::internal("sub_delegate went through, but the new mandate cannot be read"))?;
    // Written before the registration, so a session that fails there is still
    // swept and its budget returned.
    let (_, token) = random_hex();
    let session = DemoSession { mandate_id: id, ip, expires_at };
    s.db.insert_demo_session(&session, &token_hash(&token), &hex::encode(holder), &secret_hex)?;
    let registered = flows::register_local(
        &s,
        flows::RegisterLocalRequest {
            create_tx_hash: Some(out.tx_hash),
            mandate_id: id,
            lock_account: fmt_account(&parent.lock_account),
            agent_pub_key: hex::encode(holder),
            // Not the Lock Account's `k2`: kept with the session, not as a published key.
            agent_priv_key_demo: None,
        },
    )
    .await;
    if let Err(e) = registered {
        if let Err(closing) = close(&s, id).await {
            tracing::warn!("demo session {id} failed to register and to close: {:?}", closing.body);
        }
        return Err(e);
    }
    s.db.set_mandate_label(id, "Demo agent")?;
    tracing::info!(mandate = id, "demo session opened");
    Ok(Json(json!({ "mandateId": id, "token": token, "expiresAt": iso_ms(expires_at) })))
}

/// The session a token speaks for, or why it does not.
fn authorize(s: &AppState, id: u64, token: &str) -> ApiResult<()> {
    let expected = s
        .db
        .demo_session_token_hash(id)?
        .ok_or_else(|| ApiError::not_found(format!("mandate {id} is not a demo session")))?;
    if token_hash(token) != expected {
        return Err(ApiError::unauthorized("this token does not speak for that session"));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApproveBody {
    token: String,
    intent_hash: String,
}

/// `POST /api/demo/session/:id/approve`: the principal's yes to a purchase
/// the session's mandate holds for consent.
async fn approve(State(s): S, Path(id): Path<u64>, Body(b): Body<ApproveBody>) -> ApiResult<Json<Value>> {
    authorize(&s, id, &b.token)?;
    let intent =
        parse_hash_hex(&b.intent_hash).ok_or_else(|| ApiError::bad_request("intentHash must be 32 bytes of hex"))?;
    let consent = s
        .mandates
        .get_consent(intent)
        .await?
        .ok_or_else(|| ApiError::not_found("no purchase waits under that intent"))?;
    if consent.mandate_id != id {
        return Err(ApiError::forbidden("that purchase waits for another allowance"));
    }
    let out = principal_update(&s, "approve_consent", to_param(&ApproveConsentParams { intent_hash: HashSha2256(intent) })).await?;
    let body = flows::ApproveBody { approve_tx_hash: Some(out.tx_hash) };
    Ok(Json(flows::approve_consent(&s, &b.intent_hash, body).await?))
}

#[derive(Debug, Deserialize)]
struct TokenBody {
    token: String,
}

/// `POST /api/demo/session/:id/revoke`: the session's kill switch.
async fn revoke(State(s): S, Path(id): Path<u64>, Body(b): Body<TokenBody>) -> ApiResult<Json<Value>> {
    authorize(&s, id, &b.token)?;
    Ok(Json(close(&s, id).await?))
}

/// Stop a session's mandate, withdraw its credential and give what it did not
/// spend back to the parent. Answers as `POST /api/mandates/:id/revoke` does.
pub async fn close(s: &AppState, id: u64) -> ApiResult<Value> {
    let view = s
        .mandates
        .get_mandate(id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {id} does not exist")))?;
    let revoke_tx_hash = match view.effective_revoked {
        true => None,
        false => Some(principal_update(s, "revoke_branch", to_param(&RevokeBranchParams { mandate_id: id })).await?.tx_hash),
    };
    let body = flows::RevokeBody { revoke_tx_hash, cis4_revoke_tx_hash: None };
    let revoked = flows::revoke(s, id, body).await?;
    if let Err(e) = principal_update(s, "reclaim_revoked_child", to_param(&ReclaimParams { child_id: id })).await {
        // Reclaimed before, or a parent that was stopped itself: nothing to return.
        tracing::warn!("demo session {id}: its budget was not reclaimed: {:?}", e.body);
    }
    s.db.close_demo_session(id)?;
    Ok(revoked)
}

/// Close the sessions whose hour is over. Returns how many were closed.
pub async fn sweep(s: &AppState) -> usize {
    let now = s.now_ms();
    let lapsed = match s.db.open_demo_sessions() {
        Ok(open) => open.into_iter().filter(|o| o.expires_at <= now),
        Err(e) => {
            tracing::warn!("demo session sweep: {e:#}");
            return 0;
        }
    };
    let mut closed = 0;
    for session in lapsed {
        match close(s, session.mandate_id).await {
            Ok(_) => closed += 1,
            Err(e) => tracing::warn!("demo session {} was not closed: {:?}", session.mandate_id, e.body),
        }
    }
    closed
}

/// Sweep once a minute, when demo sessions are on.
pub fn spawn_sweeper(state: Arc<AppState>) {
    if state.settings.demo_sessions.is_none() {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            let closed = sweep(&state).await;
            if closed > 0 {
                tracing::info!("closed {closed} lapsed demo session(s)");
            }
        }
    });
}
