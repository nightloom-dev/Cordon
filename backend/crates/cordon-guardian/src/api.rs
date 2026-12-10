//! HTTP surface of `cordon-guardian` (TECH_SPEC §4.1) plus the V&A session
//! helpers, the facilitator callback and the public credential metadata.

use crate::audit_log;
use crate::cosign::{self, CosignRequest};
use crate::error::{ApiError, ApiResult};
use crate::flows::{self, mandate_json};
use crate::state::AppState;
use crate::{attack, dev, session};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cordon_core::address::{fmt_account, fmt_contract, parse_account};
use cordon_core::badge::BadgeClaim;
use cordon_core::mandate::LockBalances;
use cordon_core::tx::IndexedKey;
use cordon_zk::credential;
use futures::stream::Stream;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt as _;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

type S = State<Arc<AppState>>;

pub fn router(state: Arc<AppState>) -> Router {
    let mut r = Router::new()
        .route("/health", get(health))
        .route("/api/health", get(health))
        // Verify & Access
        .route("/api/va/session", post(va_create))
        .route("/api/va/session/:id", get(va_get))
        .route("/api/va/session/:id/request", get(va_request))
        .route("/api/va/session/:id/presentation", post(va_presentation))
        .route("/api/va/session/:id/demo-attest", post(va_demo_attest))
        // Mandates
        .route("/api/mandates", get(mandates_list))
        .route("/api/mandates/register-local", post(register_local))
        .route("/api/mandates/:id", get(mandate_get))
        .route("/api/mandates/:id/revoke", post(mandate_revoke))
        .route("/api/mandates/:id/pll-export", get(pll_export))
        // Payments
        .route("/api/cosign", post(cosign_handler))
        .route("/api/badge/verify", get(badge_verify).post(badge_verify_post))
        .route("/api/zk/prove", post(zk_prove))
        .route("/api/zk/verify", post(zk_verify))
        // Human consent
        .route("/api/consents/request", post(consent_request))
        .route("/api/consents/:intent", get(consent_get))
        .route("/api/consents/:intent/approve", post(consent_approve))
        // Attacks
        .route("/api/attack/leaked-key", post(attack_leaked_key))
        // Audit
        .route("/api/audit", get(audit_list))
        .route("/api/audit/anchor", post(audit_anchor))
        .route("/api/audit/:seq/proof", get(audit_proof))
        // Events
        .route("/api/events", get(events_sse))
        .route("/api/events/recent", get(events_recent))
        // Facilitator callback
        .route("/api/internal/settled", post(internal_settled))
        // Public metadata (credential schema, issuer, credentials)
        .route("/schemas/cordon-delegation-v1.json", get(schema))
        .route("/issuer.json", get(issuer_meta))
        .route("/credentials/:file", get(credential_meta));
    if state.world.is_some() {
        r = r.merge(dev::routes());
    }
    if state.settings.demo_sessions.is_some() {
        r = r.merge(session::routes());
    }
    r.layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn ok(v: Value) -> ApiResult<Json<Value>> {
    Ok(Json(v))
}

fn parse_id(s: &str) -> ApiResult<u64> {
    s.trim()
        .parse()
        .map_err(|_| ApiError::bad_request(format!("{s:?} is not a mandate id")))
}

/// Body extractor that turns JSON errors into the API error shape.
pub struct Body<T>(pub T);

#[axum::async_trait]
impl<T: serde::de::DeserializeOwned, St: Send + Sync> axum::extract::FromRequest<St> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: axum::extract::Request, state: &St) -> Result<Self, Self::Rejection> {
        let bytes = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let slice: &[u8] = if bytes.iter().all(|b| b.is_ascii_whitespace()) { b"{}" } else { &bytes };
        serde_json::from_slice(slice)
            .map(Body)
            .map_err(|e| ApiError::bad_request(format!("invalid JSON body: {e}")))
    }
}

// ---------------------------------------------------------------------------

async fn health(State(s): S) -> Json<Value> {
    let mut v = s.health_json();
    // The facilitator's sponsor pays the fees: its CCD (micro-CCD, a string).
    if let Some(sponsor) = s.sponsor {
        let read = tokio::time::timeout(std::time::Duration::from_secs(3), s.ledger.account(&sponsor)).await;
        v["sponsorCcdBalance"] = match read {
            Ok(Ok(a)) => json!(a.ccd_micro.to_string()),
            _ => Value::Null,
        };
    }
    Json(v)
}

async fn va_create(State(s): S, Body(b): Body<flows::VaSessionRequest>) -> ApiResult<Json<Value>> {
    ok(flows::va_create(&s, b).await?)
}

/// On the simulated chain there is no ID App to scan the QR: a session
/// attests itself (`demo-attest`) once it is this old, as the SDK mock's does.
const WORLD_VA_SELF_ATTEST_MS: u64 = 3_000;

async fn va_get(State(s): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let mut row = s
        .db
        .va_session(&id)?
        .ok_or_else(|| ApiError::not_found(format!("no V&A session {id}")))?;
    if s.world.is_some() && row.status == "pending" && s.now_ms().saturating_sub(row.created_at) >= WORLD_VA_SELF_ATTEST_MS {
        flows::va_demo_attest(&s, &id).await?;
        row = s
            .db
            .va_session(&id)?
            .ok_or_else(|| ApiError::not_found(format!("no V&A session {id}")))?;
    }
    ok(flows::va_status_json(&row))
}

/// The verification request behind the QR / deeplink (fetched by the ID App
/// or wallet).
async fn va_request(State(s): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let row = s
        .db
        .va_session(&id)?
        .ok_or_else(|| ApiError::not_found(format!("no V&A session {id}")))?;
    let base = &s.settings.public_url;
    ok(json!({
        "sessionId": row.id,
        "status": row.status,
        "request": row.request,
        "presentationUrl": format!("{base}/api/va/session/{}/presentation", row.id),
    }))
}

async fn va_presentation(State(s): S, Path(id): Path<String>, Body(b): Body<flows::PresentationBody>) -> ApiResult<Json<Value>> {
    ok(flows::va_presentation(&s, &id, b).await?)
}

async fn va_demo_attest(State(s): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    ok(flows::va_demo_attest(&s, &id).await?)
}

// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MandatesQuery {
    principal: Option<String>,
    lock_account: Option<String>,
    /// Every mandate on its own instead of the roots with their sub-mandates nested.
    #[serde(default)]
    flat: bool,
}

/// A mandate with its sub-mandates nested in `children` (`MandateView`);
/// `childIds` keeps their ids. Demo sessions are left out: each is its
/// visitor's, read by its own id, and there may be hundreds of them.
pub fn mandate_tree<'a>(
    s: &'a AppState,
    view: &'a cordon_core::mandate::MandateView,
    cache: &'a mut HashMap<String, LockBalances>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ApiResult<Value>> + Send + 'a>> {
    Box::pin(async move {
        let mut v = mandate_json(s, view, cache).await;
        let sessions = s.db.demo_session_ids()?;
        let shown: Vec<u64> = view.children.iter().copied().filter(|id| !sessions.contains(id)).collect();
        let mut kids = vec![];
        for id in &shown {
            if let Some(child) = s.mandates.get_mandate(*id).await? {
                kids.push(mandate_tree(s, &child, &mut *cache).await?);
            }
        }
        v["childIds"] = json!(shown);
        v["children"] = Value::Array(kids);
        Ok(v)
    })
}

async fn mandates_list(State(s): S, Query(q): Query<MandatesQuery>) -> ApiResult<Json<Value>> {
    let principal = q
        .principal
        .as_deref()
        .filter(|p| !p.is_empty())
        .map(parse_account)
        .transpose()
        .map_err(|e| ApiError::bad_request(format!("principal: {e}")))?;
    let lock = q
        .lock_account
        .as_deref()
        .filter(|p| !p.is_empty())
        .map(parse_account)
        .transpose()
        .map_err(|e| ApiError::bad_request(format!("lockAccount: {e}")))?;
    let all = s.mandates.list_all().await?;
    let mut cache: HashMap<String, LockBalances> = HashMap::new();
    let mut out = vec![];
    for v in all {
        if principal.is_some_and(|p| p != v.node.root_principal) {
            continue;
        }
        if lock.is_some_and(|l| l != v.node.lock_account) {
            continue;
        }
        if q.flat {
            out.push(mandate_json(&s, &v, &mut cache).await);
        } else if v.node.parent_id.is_none() {
            out.push(mandate_tree(&s, &v, &mut cache).await?);
        }
    }
    ok(json!({ "mandates": out }))
}

async fn register_local(State(s): S, Body(b): Body<flows::RegisterLocalRequest>) -> ApiResult<Json<Value>> {
    ok(flows::register_local(&s, b).await?)
}

/// Next nonce the Guardian expects for the Lock Account: the chain's next
/// nonce plus the transactions it already co-signed that are in flight.
pub async fn expected_nonce(s: &AppState, lock: &cordon_core::base::contracts_common::AccountAddress) -> Option<u64> {
    let chain = s.ledger.next_nonce(lock).await.ok()?;
    let in_flight = s
        .db
        .active_reservations(&fmt_account(lock), s.now_ms())
        .ok()?
        .iter()
        .filter(|r| r.nonce >= chain && r.status == "reserved")
        .count() as u64;
    Some(chain + in_flight)
}

async fn mandate_get(State(s): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    ok(mandate_details(&s, parse_id(&id)?).await?)
}

/// `GET /api/mandates/:id`: the mandate (sub-mandates nested), its pending
/// consents, and on testnet the published agent key.
pub async fn mandate_details(s: &AppState, id: u64) -> ApiResult<Value> {
    let view = s
        .mandates
        .get_mandate(id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {id} does not exist")))?;
    let mandate = mandate_tree(s, &view, &mut HashMap::new()).await?;
    let now = s.now_ms();
    let mut pending = vec![];
    for intent in s.db.consent_intents(id)? {
        if let Some(h) = crate::chain_ops::parse_hash_hex(&intent) {
            if let Ok(Some(c)) = s.mandates.get_consent(h).await {
                pending.push(c.to_json(now));
            }
        }
    }
    let holder = view.node.cis4_holder_key.0;
    let lock_k2 = s
        .ledger
        .account(&view.node.lock_account)
        .await
        .ok()
        .and_then(|a| a.access.key(0, 2).copied());
    let mut leaked = Value::Null;
    if s.settings.expose_demo_keys {
        let mut candidates: Vec<String> = vec![];
        if let Some(m) = s.db.mandate_meta(id)? {
            candidates.extend(m.demo_privkey_k2);
        }
        if let Some(w) = &s.world {
            candidates.extend(w.k2_for(&view.node.lock_account).map(|k| hex::encode(k.signing.to_bytes())));
        }
        candidates.extend(s.cfg.demo_agent_k2_privkey_hex.clone());
        for c in candidates {
            if let Ok(k) = IndexedKey::from_secret_hex(0, 2, &c) {
                // The mandate's own key, or (a sub-mandate spending from its
                // parent's Lock Account) the account's agent key at index 2.
                if k.public() == holder || Some(k.public()) == lock_k2 {
                    leaked = json!({
                        "pubKeyHex": hex::encode(k.public()),
                        "privKeyHex": hex::encode(k.signing.to_bytes()),
                        "lockAccount": fmt_account(&view.node.lock_account),
                        "note": "testnet demo only: this k2 is deliberately published; the Lock Account needs 2 of 4 signatures",
                    });
                    break;
                }
            }
        }
    }
    let credential = s.db.credential(&hex::encode(holder))?.map(|c| {
        json!({
            "holderKey": c.holder_key,
            "registerTxHash": c.register_tx_hash,
            "revokeTxHash": c.revoke_tx_hash,
            "metadataUrl": format!("{}/credentials/{}.json", s.settings.public_url, c.holder_key),
        })
    });
    let credential_status = cordon_zk::cis4::credential_status(s.ledger.as_ref(), s.contracts.cis4, holder)
        .await
        .map(|st| cordon_zk::cis4::status_str(st).to_string())
        .unwrap_or_else(|r| if r.code == cordon_core::errors::RejectCode::CredentialNotFound { "NotFound".into() } else { "Unknown".into() });
    let lineage: Vec<u64> = view.node.ancestor_ids.clone();
    let lock_access = s.ledger.account(&view.node.lock_account).await.ok().map(|a| {
        json!({
            "threshold": a.access.required_signatures(),
            "keys": a.access.num_keys(),
            "guardianKeyIndex": 3,
            "agentKeyIndex": 2,
        })
    });
    Ok(json!({
        "mandate": mandate,
        "pendingConsents": pending,
        "leakedKeyDemo": leaked,
        "credential": credential,
        "credentialStatus": credential_status,
        "ancestors": lineage,
        "lockAccess": lock_access,
        "nextNonce": expected_nonce(s, &view.node.lock_account).await,
    }))
}

async fn mandate_revoke(State(s): S, Path(id): Path<String>, Body(b): Body<flows::RevokeBody>) -> ApiResult<Json<Value>> {
    let id = parse_id(&id)?;
    // On the simulated chain there is no wallet: the Guardian plays the
    // principal and sends `revoke_branch` itself.
    if s.world.is_some() {
        let revoked = s.mandates.get_mandate(id).await?.is_some_and(|v| v.effective_revoked);
        if !revoked {
            return ok(dev::dev_revoke(&s, id).await?);
        }
    }
    ok(flows::revoke(&s, id, b).await?)
}

async fn pll_export(State(s): S, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let id = parse_id(&id)?;
    let view = s
        .mandates
        .get_mandate(id)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("mandate {id} does not exist")))?;
    let e = cordon_core::p11::export_mandate(&view, s.contracts.mandate, s.now_ms())?;
    ok(json!({
        "mandateId": id,
        "lockConfigV0": e.json,
        "cborHex": hex::encode(&e.create_cbor),
        "createCborHex": hex::encode(&e.create_cbor),
        "outputCborHex": hex::encode(&e.output_cbor),
        "metadataCborHex": hex::encode(&e.metadata_cbor),
        "p11DevnetEligible": e.devnet_eligible,
        "eligibilityNotes": e.eligibility_notes,
        "enhancedPredicateContract": fmt_contract(&s.contracts.mandate),
    }))
}

// ---------------------------------------------------------------------------

async fn cosign_handler(State(s): S, Body(req): Body<CosignRequest>) -> Response {
    let r = cosign::cosign(&s, req).await;
    (r.status, Json(r.body)).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BadgeQuery {
    #[serde(alias = "badgeOrUrl")]
    badge: Option<String>,
    #[serde(default, deserialize_with = "flows::de_opt_u64")]
    merchant_token_id: Option<u64>,
    pay_to: Option<String>,
}

async fn badge_check(s: &AppState, q: BadgeQuery) -> ApiResult<Json<Value>> {
    let mut badge = q.badge.filter(|b| !b.trim().is_empty());
    let mut pay_to = q.pay_to.clone();
    let mut token_id = q.merchant_token_id;
    // A URL: fetch the 402 answer and read its claim.
    if let Some(b) = badge.clone() {
        if b.starts_with("http://") || b.starts_with("https://") {
            let resp = reqwest::Client::new()
                .get(&b)
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(|e| ApiError::bad_request(format!("cannot fetch {b}: {e}")))?;
            let body: Value = resp.json().await.unwrap_or(Value::Null);
            let (accepted, _) = cordon_core::x402::select_requirement(&body)
                .map_err(|r| ApiError::bad_request(format!("{b} did not answer with x402 requirements: {}", r.reason())))?;
            let req = cordon_core::x402::ExactRequirement::from_value(&accepted)
                .map_err(|r| ApiError::bad_request(r.reason()))?;
            pay_to = pay_to.or(Some(req.pay_to.clone()));
            let ext = req.mandate_ext();
            badge = ext.and_then(|e| e.merchant_badge.clone());
            token_id = token_id.or(ext.and_then(|e| e.merchant_token_id));
        }
    }
    let claim = BadgeClaim {
        badge,
        merchant_token_id: token_id,
        pay_to: pay_to
            .as_deref()
            .map(parse_account)
            .transpose()
            .map_err(|e| ApiError::bad_request(format!("payTo: {e}")))?,
    };
    let (report, result) = s.badge.verify(&claim).await;
    let mut v = serde_json::to_value(&report).unwrap_or(Value::Null);
    v["valid"] = json!(result.is_ok());
    if let Ok(agent) = result {
        v["agent"] = agent.to_json(s.contracts.cis8004);
    }
    ok(v)
}

async fn badge_verify(State(s): S, Query(q): Query<BadgeQuery>) -> ApiResult<Json<Value>> {
    badge_check(&s, q).await
}

async fn badge_verify_post(State(s): S, Body(q): Body<BadgeQuery>) -> ApiResult<Json<Value>> {
    badge_check(&s, q).await
}

async fn zk_prove(State(s): S, Body(b): Body<flows::ProveRequest>) -> ApiResult<Json<Value>> {
    ok(flows::zk_prove(&s, b).await?)
}

async fn zk_verify(State(s): S, Body(b): Body<flows::VerifyRequest>) -> ApiResult<Json<Value>> {
    ok(flows::zk_verify(&s, b).await?)
}

async fn consent_request(State(s): S, Body(b): Body<flows::ConsentRequestBody>) -> ApiResult<Json<Value>> {
    ok(flows::request_consent(&s, b).await?)
}

async fn consent_get(State(s): S, Path(intent): Path<String>) -> ApiResult<Json<Value>> {
    let h = crate::chain_ops::parse_hash_hex(&intent)
        .ok_or_else(|| ApiError::bad_request("intentHash must be 32 bytes of hex"))?;
    let c = s
        .mandates
        .get_consent(h)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("no pending consent for intent {intent}")))?;
    ok(json!({ "consent": c.to_json(s.now_ms()) }))
}

async fn consent_approve(State(s): S, Path(intent): Path<String>, Body(b): Body<flows::ApproveBody>) -> ApiResult<Json<Value>> {
    // On the simulated chain the Guardian plays the principal's wallet.
    if s.world.is_some() {
        if let Some(h) = crate::chain_ops::parse_hash_hex(&intent) {
            let approved = s.mandates.get_consent(h).await?.is_some_and(|c| c.approved);
            if !approved {
                return ok(dev::dev_approve(&s, &intent).await?);
            }
        }
    }
    ok(flows::approve_consent(&s, &intent, b).await?)
}

async fn attack_leaked_key(State(s): S, Body(b): Body<attack::AttackRequest>) -> ApiResult<Json<Value>> {
    ok(attack::leaked_key(&s, b).await?)
}

// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditQuery {
    #[serde(default, deserialize_with = "flows::de_opt_u64")]
    mandate_id: Option<u64>,
    #[serde(default, deserialize_with = "flows::de_opt_u64")]
    limit: Option<u64>,
}

async fn audit_list(State(s): S, Query(q): Query<AuditQuery>) -> ApiResult<Json<Value>> {
    let entries = s.db.audit_entries(q.mandate_id, q.limit.unwrap_or(50).clamp(1, 1000))?;
    let latest = s.db.latest_anchor()?.map(|a| audit_log::anchor_json(&a));
    ok(json!({
        "entries": entries,
        "latestAnchor": latest,
        "headSeq": s.db.audit_head_seq()?,
    }))
}

async fn audit_anchor(State(s): S) -> ApiResult<Json<Value>> {
    match audit_log::anchor_pending(&s).await? {
        Some(a) => ok(audit_log::anchor_json(&a)),
        None => {
            let latest = s.db.latest_anchor()?;
            let mut v = latest.as_ref().map(audit_log::anchor_json).unwrap_or_else(|| json!({}));
            v["nothingToAnchor"] = json!(true);
            ok(v)
        }
    }
}

async fn audit_proof(State(s): S, Path(seq): Path<String>) -> ApiResult<Json<Value>> {
    let seq: u64 = seq.parse().map_err(|_| ApiError::bad_request("seq must be a number"))?;
    ok(audit_log::proof(&s, seq).await?)
}

// ---------------------------------------------------------------------------

async fn events_sse(State(s): S, headers: HeaderMap) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    // Replay what the client missed (Last-Event-ID), then stream live.
    let last: Option<u64> = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let rx = s.events.subscribe();
    let backlog = match last {
        Some(id) => s.events.recent(Some(id)),
        None => vec![],
    };
    let hello = Event::default()
        .event("hello")
        .data(json!({ "service": "cordon-guardian", "ledger": s.ledger.kind() }).to_string());
    let replay = tokio_stream::iter(backlog.into_iter().map(to_sse));
    let live = BroadcastStream::new(rx).filter_map(|r| r.ok().map(to_sse));
    let stream = tokio_stream::once(Ok(hello)).chain(replay).chain(live);
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("keep-alive"))
}

fn to_sse(e: crate::events::GuardianEvent) -> Result<Event, Infallible> {
    let mut data = e.data;
    if let Value::Object(m) = &mut data {
        m.entry("at").or_insert(json!(e.at));
    }
    Ok(Event::default().id(e.id.to_string()).event(e.event).data(data.to_string()))
}

#[derive(Debug, Deserialize)]
struct RecentQuery {
    #[serde(default, deserialize_with = "flows::de_opt_u64")]
    after: Option<u64>,
}

async fn events_recent(State(s): S, Query(q): Query<RecentQuery>) -> Json<Value> {
    let ev: Vec<Value> = s
        .events
        .recent(q.after)
        .into_iter()
        .map(|e| json!({ "id": e.id, "event": e.event, "data": e.data, "at": e.at }))
        .collect();
    Json(json!({ "events": ev }))
}

// ---------------------------------------------------------------------------

async fn internal_settled(State(s): S, headers: HeaderMap, Body(b): Body<flows::SettledBody>) -> ApiResult<Json<Value>> {
    let token = headers
        .get("x-cordon-internal-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if s.cfg.internal_token.is_empty() || token != s.cfg.internal_token {
        return Err(ApiError::unauthorized("missing or wrong X-Cordon-Internal-Token"));
    }
    ok(flows::settled(&s, b).await?)
}

// ---------------------------------------------------------------------------

async fn schema() -> Json<Value> {
    Json(credential::json_schema())
}

async fn issuer_meta(State(s): S) -> Json<Value> {
    Json(json!({
        "name": "Cordon Guardian",
        "description": "Issues CordonDelegationCredential (CIS-4) to agents acting under an on-chain mandate.",
        "url": s.settings.public_url,
        "issuerPublicKey": hex::encode(s.issuer.public_key()),
        "registry": fmt_contract(&s.contracts.cis4),
        "schema": format!("{}/schemas/cordon-delegation-v1.json", s.settings.public_url),
    }))
}

async fn credential_meta(State(s): S, Path(file): Path<String>) -> ApiResult<Json<Value>> {
    let holder = file.trim_end_matches(".json");
    let row = s
        .db
        .credential(&holder.to_ascii_lowercase())?
        .ok_or_else(|| ApiError::not_found(format!("no credential for holder {holder}")))?;
    let cred = credential::from_json(&row.credential_json)?;
    ok(json!({
        "title": "Cordon delegation credential",
        "description": format!("Mandate {} delegation to agent key {}", row.mandate_id, row.holder_key),
        "mandateId": row.mandate_id,
        "credential": credential::public_view(&cred),
        "registerTxHash": row.register_tx_hash,
        "revokeTxHash": row.revoke_tx_hash,
    }))
}

/// Status helper for handlers that need an explicit code.
pub fn status_json(status: StatusCode, v: Value) -> Response {
    (status, Json(v)).into_response()
}
