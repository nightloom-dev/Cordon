//! End-to-end run of the 3-minute demo against the Guardian HTTP API on the
//! in-memory ledger (real contract wasm, real signatures, real ZK proofs).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use cordon_core::config::Config;
use cordon_guardian::db::Db;
use cordon_guardian::demo::{DemoWorld, EUDEMO};
use cordon_guardian::{router, AppState};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

struct Env {
    app: Router,
    state: Arc<AppState>,
    world: Arc<DemoWorld>,
}

fn setup() -> Env {
    let mut cfg = Config::from_current_env().unwrap();
    cfg.internal_token = "test-internal-token".into();
    let world = DemoWorld::build(cfg).unwrap();
    let state = AppState::from_world(world.clone(), Db::in_memory().unwrap());
    Env { app: router(state.clone()), state, world }
}

async fn call(app: &Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    call_h(app, method, path, body, &[]).await
}

async fn call_h(app: &Router, method: &str, path: &str, body: Option<Value>, headers: &[(&str, &str)]) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => req.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }));
    (status, v)
}

async fn lock_balance(env: &Env) -> u64 {
    use cordon_core::chain::Ledger as _;
    env.world
        .ledger
        .account(&env.world.lock_account)
        .await
        .unwrap()
        .token_balance(&env.state.cfg.plt_token_id)
        .unwrap_or(0)
}

async fn purchase(env: &Env, path: &str, mandate: u64, extra: Value) -> Value {
    let mut body = json!({ "path": path, "mandateId": mandate });
    if let Value::Object(m) = extra {
        for (k, v) in m {
            body[k] = v;
        }
    }
    let (st, v) = call(&env.app, "POST", "/api/dev/purchase", Some(body)).await;
    assert_eq!(st, StatusCode::OK, "{v:#}");
    v
}

fn reject_code(v: &Value) -> String {
    v["denied"]["rejectCode"].as_str().unwrap_or_default().to_string()
}

#[tokio::test]
async fn full_demo_flow() {
    let env = setup();

    // --- health ------------------------------------------------------------
    let (st, h) = call(&env.app, "GET", "/health", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h["ok"], true);
    assert_eq!(h["ledger"], "memory");

    // --- onboarding: V&A + create_mandate + register-local ---------------
    let (st, m) = call(&env.app, "POST", "/api/dev/mandates", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{m:#}");
    assert_eq!(m["mandateId"], 1);
    assert_eq!(m["va"]["status"], "verified", "{m:#}");
    assert!(m["registration"]["cis4CredentialTxHash"].is_string(), "{m:#}");
    assert!(m["registration"]["consentAnchorTxHash"].is_string());
    assert_eq!(m["registration"]["credentialAttributes"]["principalAgeOver18"], true, "{m:#}");

    let (st, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(st, StatusCode::OK, "{g:#}");
    assert_eq!(g["credentialStatus"], "Active");
    assert_eq!(g["mandate"]["registered"], true);
    assert_eq!(g["mandate"]["pltBalance"], (50 * EUDEMO).to_string());
    assert!(g["leakedKeyDemo"]["privKeyHex"].is_string());
    assert_eq!(g["lockAccess"]["threshold"], 2);

    let (st, list) = call(&env.app, "GET", "/api/mandates", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list["mandates"].as_array().unwrap().len(), 1);

    // --- happy path: Merchant A (2 EUDemo) --------------------------------
    let p = purchase(&env, "/merchant-a/dataset", 1, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 48 * EUDEMO);
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["mandate"]["spent"], (2 * EUDEMO).to_string(), "{g:#}");

    // --- rogue suite --------------------------------------------------------
    let r = purchase(&env, "/rogue/unverified", 1, json!({})).await;
    assert_eq!(r["ok"], false);
    assert_eq!(reject_code(&r), "RecipientNotEligible", "{r:#}");
    let r = purchase(&env, "/rogue/tampered-card", 1, json!({})).await;
    assert_eq!(reject_code(&r), "CARD_HASH_MISMATCH", "{r:#}");
    let r = purchase(&env, "/rogue/sybil-clone", 1, json!({})).await;
    assert_eq!(reject_code(&r), "PAYTO_WALLET_MISMATCH", "{r:#}");
    assert_eq!(lock_balance(&env).await, 48 * EUDEMO);

    // --- Merchant B: regulated purchase needs the ZK presentation ---------
    let r = purchase(&env, "/merchant-b/wine", 1, json!({ "skipZk": true })).await;
    assert_eq!(r["ok"], false);
    assert_eq!(reject_code(&r), "MISSING_ZK_PRESENTATION", "{r:#}");
    let p = purchase(&env, "/merchant-b/wine", 1, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 36 * EUDEMO);

    // --- Human consent gate (18 > 15 EUDemo) ------------------------------
    let r = purchase(&env, "/merchant-b/premium-case", 1, json!({})).await;
    assert_eq!(reject_code(&r), "HumanConsentRequired", "{r:#}");
    let intent = r["denied"]["pendingConsent"]["intentHash"].as_str().unwrap().to_string();
    let (st, c) = call(&env.app, "GET", &format!("/api/consents/{intent}"), None).await;
    assert_eq!(st, StatusCode::OK, "{c:#}");
    assert_eq!(c["consent"]["approved"], false);
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["pendingConsents"].as_array().unwrap().len(), 1, "{g:#}");
    let p = purchase(&env, "/merchant-b/premium-case", 1, json!({ "autoApprove": true })).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 18 * EUDEMO);

    // --- Leaked k2 ----------------------------------------------------------
    let (st, a) = call(
        &env.app,
        "POST",
        "/api/attack/leaked-key",
        Some(json!({ "mandateId": 1, "amount": "5000000", "attackType": "single_sig_transfer" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{a:#}");
    assert_eq!(a["blocked"], true);
    assert_eq!(a["layer"], "L1_NODE");
    assert_eq!(a["errorCode"], "THRESHOLD_NOT_MET", "{a:#}");
    assert_eq!(a["lockAccountBalanceAfter"], (18 * EUDEMO).to_string());
    let (st, a) = call(
        &env.app,
        "POST",
        "/api/attack/leaked-key",
        Some(json!({ "mandateId": 1, "attackType": "update_credential_keys" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{a:#}");
    assert_eq!(a["layer"], "GUARDIAN_POLICY");
    assert_eq!(a["errorCode"], "FORBIDDEN_TX_TYPE", "{a:#}");
    assert!(a["rawNodeError"].is_string(), "{a:#}");
    assert_eq!(lock_balance(&env).await, 18 * EUDEMO);

    // --- sub-delegation to the cross-chain sub-agent -----------------------
    let (st, sd) = call(&env.app, "POST", "/api/dev/mandates/1/sub-delegate", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{sd:#}");
    let child = sd["mandateId"].as_u64().unwrap();
    assert_eq!(child, 2);
    let p = purchase(&env, "/merchant-a/dataset", child, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 16 * EUDEMO);
    // The child is limited to scope 1 (data): wine is out of scope.
    let r = purchase(&env, "/merchant-b/wine", child, json!({})).await;
    assert_eq!(r["ok"], false, "{r:#}");

    // --- Art. 12 journal + anchoring + inclusion proof ----------------------
    let (st, au) = call(&env.app, "GET", "/api/audit?limit=100", None).await;
    assert_eq!(st, StatusCode::OK);
    let entries = au["entries"].as_array().unwrap();
    assert!(entries.len() >= 10, "{au:#}");
    assert!(entries.iter().any(|e| e["decision"] == "ALLOW"));
    assert!(entries.iter().any(|e| e["decision"] == "DENY"));
    let (st, an) = call(&env.app, "POST", "/api/audit/anchor", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{an:#}");
    assert_eq!(an["epoch"], 1);
    let (st, pr) = call(&env.app, "GET", "/api/audit/1/proof", None).await;
    assert_eq!(st, StatusCode::OK, "{pr:#}");
    assert_eq!(pr["verifiedLocally"], true, "{pr:#}");
    assert_eq!(pr["verifiedOnChain"], true, "{pr:#}");

    // --- PLL export -------------------------------------------------------
    let (st, pll) = call(&env.app, "GET", "/api/mandates/1/pll-export", None).await;
    assert_eq!(st, StatusCode::OK, "{pll:#}");
    assert!(pll["cborHex"].as_str().unwrap().len() > 20);

    // --- facilitator callback needs the internal token --------------------
    let (st, _) = call(&env.app, "POST", "/api/internal/settled", Some(json!({ "decisionId": "00" }))).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    // --- Emergency Kill Branch ---------------------------------------------
    let (st, rv) = call(&env.app, "POST", "/api/dev/mandates/1/revoke", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{rv:#}");
    assert_eq!(rv["revokedMandates"], json!([1, 2]), "{rv:#}");
    let (_, g) = call(&env.app, "GET", "/api/mandates/2", None).await;
    assert_eq!(g["mandate"]["effectiveRevoked"], true);
    assert_eq!(g["credentialStatus"], "Revoked", "{g:#}");
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["credentialStatus"], "Revoked", "{g:#}");
    let r = purchase(&env, "/merchant-a/dataset", child, json!({})).await;
    assert_eq!(reject_code(&r), "MandateOrAncestorRevoked", "{r:#}");
    assert_eq!(lock_balance(&env).await, 16 * EUDEMO);

    // --- SSE backlog has every event kind of the demo ----------------------
    let (_, ev) = call(&env.app, "GET", "/api/events/recent", None).await;
    let names: Vec<String> = ev["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event"].as_str().unwrap().to_string())
        .collect();
    for n in [
        "mandate_updated",
        "cosign_allow",
        "cosign_deny",
        "payment_settled",
        "consent_requested",
        "consent_approved",
        "branch_revoked",
        "audit_anchored",
        "attack_blocked",
    ] {
        assert!(names.iter().any(|x| x == n), "missing SSE event {n}: {names:?}");
    }
}

#[tokio::test]
async fn zk_prove_verify_and_badge_endpoints() {
    let env = setup();
    let (st, m) = call(&env.app, "POST", "/api/dev/mandates", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{m:#}");
    let holder = hex::encode(env.world.k2.public());
    let wine = env.world.payment_required("/merchant-b/wine", Some("n-1")).unwrap();
    let acc = &wine["accepts"][0];
    let ext = &acc["extra"]["cordonMandate"];
    let prove = json!({
        "cis4HolderKey": holder,
        "merchantOrigin": ext["merchantOrigin"],
        "payTo": acc["payTo"],
        "amount": acc["amount"],
        "asset": acc["asset"],
        "challengeNonce": "n-1",
        "requiredStatements": ext["requiredStatements"],
    });
    let (st, p) = call(&env.app, "POST", "/api/zk/prove", Some(prove)).await;
    assert_eq!(st, StatusCode::OK, "{p:#}");
    let verify = json!({
        "cis4HolderKey": holder,
        "challengeHex": p["challengeHex"],
        "requiredStatements": ext["requiredStatements"],
        "zkPresentation": p["zkPresentation"],
    });
    let (st, v) = call(&env.app, "POST", "/api/zk/verify", Some(verify.clone())).await;
    assert_eq!(st, StatusCode::OK, "{v:#}");
    assert_eq!(v["valid"], true, "{v:#}");
    assert_eq!(v["credentialStatus"], "Active");
    // Wrong challenge.
    let mut bad = verify.clone();
    bad["challengeHex"] = json!("11".repeat(32));
    let (_, v) = call(&env.app, "POST", "/api/zk/verify", Some(bad)).await;
    assert_eq!(v["valid"], false, "{v:#}");

    // Badge check endpoint.
    let a = env.world.merchant("merchant-a").unwrap();
    let (st, b) = call(
        &env.app,
        "POST",
        "/api/badge/verify",
        Some(json!({ "badge": a.badge, "merchantTokenId": a.token_id, "payTo": cordon_core::address::fmt_account(&a.pay_to) })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b:#}");
    assert_eq!(b["valid"], true, "{b:#}");

    // Consent via the public API (as the agent would) and approval check.
    let (st, c) = call(
        &env.app,
        "POST",
        "/api/consents/request",
        Some(json!({
            "mandateId": 1,
            "payTo": cordon_core::address::fmt_account(&env.world.merchant("merchant-b").unwrap().pay_to),
            "merchantTokenId": 1824,
            "tokenId": "EUDemo",
            "amount": "18000000",
            "reqHash": "22".repeat(32),
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{c:#}");
    let intent = c["intentHash"].as_str().unwrap().to_string();
    // In the simulated world the public approve route is the principal's
    // wallet: it calls `approve_consent` on chain (the SDK mock's contract).
    let (st, ok) = call(&env.app, "POST", &format!("/api/consents/{intent}/approve"), Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{ok:#}");
    assert_eq!(ok["approved"], true, "{ok:#}");
    // Approving twice is the plain (already approved) path.
    let (st, again) = call(&env.app, "POST", &format!("/api/consents/{intent}/approve"), Some(json!({}))).await;
    assert!(st == StatusCode::OK || st == StatusCode::CONFLICT, "{st} {again:#}");

    // Public metadata.
    let (st, s) = call(&env.app, "GET", "/schemas/cordon-delegation-v1.json", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(s.is_object());
    let (st, cm) = call(&env.app, "GET", &format!("/credentials/{holder}.json"), None).await;
    assert_eq!(st, StatusCode::OK, "{cm:#}");
    assert_eq!(cm["mandateId"], 1);
}

// ---------------------------------------------------------------------------
// Demo sessions
// ---------------------------------------------------------------------------

/// A Guardian with demo sessions on, each with `cap` to spend.
fn setup_sessions(cap: u64) -> Env {
    use cordon_guardian::state::{DemoSessions, Settings};
    let mut cfg = Config::from_current_env().unwrap();
    cfg.internal_token = "test-internal-token".into();
    let world = DemoWorld::build(cfg).unwrap();
    let mut settings = Settings::from_env(&world.cfg);
    settings.demo_sessions = Some(DemoSessions { parent: 1, cap });
    let mut parts = world.guardian_parts(Db::in_memory().unwrap(), settings);
    parts.world = Some(world.clone());
    let state = AppState::new(parts);
    Env { app: router(state.clone()), state, world }
}

async fn open_session(env: &Env) -> (StatusCode, Value) {
    call(&env.app, "POST", "/api/demo/session", None).await
}

#[tokio::test]
async fn demo_session_flow() {
    // The whole of the parent's budget, so the demo's prices fit the session.
    let env = setup_sessions(50 * EUDEMO);
    let (st, _) = open_session(&env).await;
    assert_eq!(st, StatusCode::NOT_FOUND, "no parent mandate yet");
    let (st, m) = call(&env.app, "POST", "/api/dev/mandates", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{m:#}");
    let (_, h) = call(&env.app, "GET", "/health", None).await;
    assert_eq!(h["demoSessions"], true);

    let (st, s) = open_session(&env).await;
    assert_eq!(st, StatusCode::OK, "{s:#}");
    let id = s["mandateId"].as_u64().unwrap();
    let token = s["token"].as_str().unwrap().to_string();
    let at = |path: &str| format!("/api/demo/session/{id}/{path}");

    // The session is its visitor's: the parent's tree does not list it.
    let (_, list) = call(&env.app, "GET", "/api/mandates", None).await;
    assert_eq!(list["mandates"][0]["children"], json!([]), "{list:#}");
    let (st, g) = call(&env.app, "GET", &format!("/api/mandates/{id}"), None).await;
    assert_eq!(st, StatusCode::OK, "{g:#}");
    assert_eq!(g["mandate"]["parentId"], 1);
    assert_eq!(g["mandate"]["registered"], true);
    assert_eq!(g["mandate"]["maxPerTx"], (20 * EUDEMO).to_string());
    assert_eq!(g["mandate"]["humanConsentThreshold"], (15 * EUDEMO).to_string());
    assert_eq!(g["credentialStatus"], "Active");
    // Its agent signs with the Lock Account's k2, not with the session's holder key.
    assert_eq!(g["leakedKeyDemo"]["pubKeyHex"], hex::encode(env.world.k2.public()), "{g:#}");

    // It buys within its limits, and proves the principal's age with its own credential.
    let p = purchase(&env, "/merchant-a/dataset", id, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    let p = purchase(&env, "/merchant-b/wine", id, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");

    // The published key alone moves nothing from a session either.
    let (st, a) = call(
        &env.app,
        "POST",
        "/api/attack/leaked-key",
        Some(json!({ "mandateId": id, "amount": "5000000", "attackType": "single_sig_transfer" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{a:#}");
    assert_eq!(a["errorCode"], "THRESHOLD_NOT_MET", "{a:#}");

    // Above its threshold a purchase waits, and only the session's token approves it.
    let r = purchase(&env, "/merchant-b/premium-case", id, json!({})).await;
    assert_eq!(reject_code(&r), "HumanConsentRequired", "{r:#}");
    let intent = r["denied"]["pendingConsent"]["intentHash"].as_str().unwrap().to_string();
    let (st, _) = call(&env.app, "POST", &at("approve"), Some(json!({ "token": "guess", "intentHash": intent }))).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _) = call(&env.app, "POST", "/api/demo/session/1/approve", Some(json!({ "token": token, "intentHash": intent }))).await;
    assert_eq!(st, StatusCode::NOT_FOUND, "the parent is not a session");
    let (st, c) = call(&env.app, "POST", &at("approve"), Some(json!({ "token": token, "intentHash": intent }))).await;
    assert_eq!(st, StatusCode::OK, "{c:#}");
    let p = purchase(&env, "/merchant-b/premium-case", id, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 18 * EUDEMO);

    // The kill switch is the token's as well; what was not spent goes back to the parent.
    let (st, _) = call(&env.app, "POST", &at("revoke"), Some(json!({ "token": "guess" }))).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, rv) = call(&env.app, "POST", &at("revoke"), Some(json!({ "token": token }))).await;
    assert_eq!(st, StatusCode::OK, "{rv:#}");
    assert_eq!(rv["revokedMandates"], json!([id]), "{rv:#}");
    let r = purchase(&env, "/merchant-a/dataset", id, json!({})).await;
    assert_eq!(reject_code(&r), "MandateOrAncestorRevoked", "{r:#}");
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["mandate"]["reservedToChildren"], (32 * EUDEMO).to_string(), "{g:#}");
    assert_eq!(g["mandate"]["effectiveRevoked"], false);
}

#[tokio::test]
async fn demo_sessions_are_limited_and_swept() {
    let env = setup_sessions(EUDEMO);
    let (st, m) = call(&env.app, "POST", "/api/dev/mandates", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{m:#}");
    for _ in 0..2 {
        let (st, s) = open_session(&env).await;
        assert_eq!(st, StatusCode::OK, "{s:#}");
    }
    // The third from one address has to wait.
    let (st, s) = open_session(&env).await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS, "{s:#}");
    assert_eq!(s["code"], "DEMO_BUSY");
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["mandate"]["reservedToChildren"], (2 * EUDEMO).to_string(), "{g:#}");

    // An hour on, the sweep closes both and the parent has its budget back.
    env.world.ledger.advance_time(61 * 60 * 1000);
    assert_eq!(cordon_guardian::session::sweep(&env.state).await, 2);
    let (_, g) = call(&env.app, "GET", "/api/mandates/1", None).await;
    assert_eq!(g["mandate"]["reservedToChildren"], "0", "{g:#}");
    assert_eq!(cordon_guardian::session::sweep(&env.state).await, 0);
    let (st, s) = open_session(&env).await;
    assert_eq!(st, StatusCode::OK, "{s:#}");
}

/// The contract lets anyone write a mandate over somebody else's Lock Account.
/// With the published `k2` that must not be a way around the owner's limits.
#[tokio::test]
async fn a_strangers_mandate_does_not_spend_from_the_lock_account() {
    use cordon_guardian::demo::{demo_key, DemoMandateParams};
    let env = setup();
    let (st, m) = call(&env.app, "POST", "/api/dev/mandates", Some(json!({}))).await;
    assert_eq!(st, StatusCode::OK, "{m:#}");
    let w = &env.world;

    // A second root on the same account and the same agent key.
    let (twin, _) = w.create_mandate(&DemoMandateParams::default()).unwrap();
    let r = purchase(&env, "/merchant-a/dataset", twin, json!({})).await;
    assert_eq!(reject_code(&r), "SENDER_MISMATCH", "{r:#}");

    // A root on a key of the stranger's own, and under it a sub-mandate on the account's k2.
    let own = cordon_core::tx::IndexedKey::new(0, 2, demo_key("stranger"));
    let (root, _) = w
        .create_mandate(&DemoMandateParams { lock: Some((w.lock_account, own)), ..Default::default() })
        .unwrap();
    let out = w
        .sub_delegate(
            w.principal.address,
            root,
            w.orchestrator.address,
            w.orchestrator_token_id,
            w.k2.public(),
            10 * EUDEMO,
            5 * EUDEMO,
            1,
            env.state.now_ms() + 3_600_000,
        )
        .unwrap();
    assert!(out.success, "{out:?}");
    let below: u64 = cordon_core::mandate::from_return(&hex::decode(out.return_value.unwrap()).unwrap()).unwrap();
    let r = purchase(&env, "/merchant-a/dataset", below, json!({})).await;
    assert_eq!(reject_code(&r), "SENDER_MISMATCH", "{r:#}");

    // The owner's mandate still pays, and nothing else left the account.
    let p = purchase(&env, "/merchant-a/dataset", 1, json!({})).await;
    assert_eq!(p["ok"], true, "{p:#}");
    assert_eq!(lock_balance(&env).await, 48 * EUDEMO);
}

/// The ID App answers only a request bound to the WalletConnect connection it was
/// reached over: the session's request carries the topic the page gives.
#[tokio::test]
async fn va_request_is_bound_to_the_id_apps_connection() {
    let env = setup();
    let connection_id = |v: &Value| {
        v["request"]["context"]["given"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["label"] == "ConnectionID")
            .map(|g| g["context"].clone())
    };
    let topic = "a".repeat(64);
    let (status, v) = call(
        &env.app,
        "POST",
        "/api/va/session",
        Some(json!({ "principalAccount": "", "connectionId": topic })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    assert_eq!(connection_id(&v), Some(json!(topic)));
    assert_eq!(v["request"]["transactionRef"], v["vraTxHash"]);

    // Without a connection, as before: the session id (demo attestation).
    let (_, v) = call(&env.app, "POST", "/api/va/session", Some(json!({ "principalAccount": "" }))).await;
    assert_eq!(connection_id(&v), Some(v["sessionId"].clone()));

    let (status, _) = call(
        &env.app,
        "POST",
        "/api/va/session",
        Some(json!({ "principalAccount": "", "connectionId": "x".repeat(129) })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
