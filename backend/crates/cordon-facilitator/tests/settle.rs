//! Guardian + facilitator on one simulated chain: agent draft → Guardian
//! co-sign → `/verify` (9 MUST rules) → `/settle` → Guardian `record_draw`.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use cordon_core::chain::Ledger as _;
use cordon_core::config::Config;
use cordon_facilitator::{FacilitatorParts, FacilitatorState, SettleNotifier, Settings};
use cordon_guardian::cosign::{self, CosignRequest};
use cordon_guardian::db::Db;
use cordon_guardian::demo::{DemoWorld, EUDEMO};
use cordon_guardian::{agent, api, dev, flows, AppState};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;

struct Direct(Arc<AppState>);

#[async_trait::async_trait]
impl SettleNotifier for Direct {
    async fn settled(&self, body: Value) -> anyhow::Result<Value> {
        let b: flows::SettledBody = serde_json::from_value(body)?;
        flows::settled(&self.0, b).await.map_err(|e| anyhow::anyhow!("{}", e.body))
    }
}

struct Env {
    world: Arc<DemoWorld>,
    guardian: Arc<AppState>,
    fac: Router,
}

fn setup() -> Env {
    let cfg = Config::from_current_env().unwrap();
    let world = DemoWorld::build(cfg).unwrap();
    let guardian = AppState::from_world(world.clone(), Db::in_memory().unwrap());
    let fac = FacilitatorState::new(FacilitatorParts {
        cfg: world.cfg.clone(),
        ledger: world.shared_ledger(),
        sponsor: world.sponsor.clone(),
        mandate_contract: Some(world.contracts.mandate),
        cis4: Some(world.contracts.cis4),
        notifier: Some(Arc::new(Direct(guardian.clone()))),
        settings: Settings::from_env(),
    });
    Env { world, guardian, fac: cordon_facilitator::router(fac) }
}

async fn post(app: &Router, path: &str, body: &Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let st = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&bytes).unwrap())
}

async fn get(app: &Router, path: &str) -> Value {
    let resp = app
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

/// Agent side: draft, (prove), co-sign. Returns the draft, the Guardian
/// answer and the presentation used.
async fn agent_pay(env: &Env, pr: &Value, mandate: u64, with_zk: bool) -> (agent::PaymentDraft, cosign::CosignResult, Option<Value>) {
    let g = &env.guardian;
    let lock = env.world.lock_account;
    let nonce = api::expected_nonce(g, &lock).await.unwrap();
    let draft = agent::draft_payment(pr, lock, nonce, g.now_ms() / 1000 + 50, mandate, g.cfg.plt_decimals, &env.world.k2).unwrap();
    let holder = hex::encode(env.world.k2.public());
    let mut zk = None;
    if with_zk {
        if let Some(req) = draft.prove_request(&holder) {
            let p = flows::zk_prove(g, serde_json::from_value(req).unwrap()).await.unwrap();
            zk = Some(p["zkPresentation"].clone());
        }
    }
    let r = cosign::cosign(
        g,
        CosignRequest {
            mandate_id: mandate,
            payment_requirements: pr.clone(),
            partial_signed_tx: serde_json::to_value(draft.tx.to_json()).unwrap(),
            scope_bit: draft.requirement.mandate_ext().map(|e| e.scope_bit),
            zk_presentation: zk.clone(),
            resource_url: draft.resource_url.clone(),
        },
    )
    .await;
    (draft, r, zk)
}

fn body(draft: &agent::PaymentDraft, cosigned: &Value, zk: Option<Value>, holder: &str) -> Value {
    let payload = agent::payment_payload(draft, cosigned, holder, zk).unwrap();
    json!({
        "x402Version": 2,
        "paymentPayload": payload,
        "paymentRequirements": draft.accepted,
    })
}

async fn wait_booked(env: &Env, decision: &str) {
    for _ in 0..100 {
        if env.guardian.db.reservation(decision).unwrap().is_some_and(|r| r.status == "settled") {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("decision {decision} was never booked");
}

#[tokio::test]
async fn verify_settle_and_record_draw() {
    let env = setup();
    let holder = hex::encode(env.world.k2.public());
    dev::dev_create_mandate(&env.guardian, dev::DevMandateBody::default()).await.unwrap();

    let sup = get(&env.fac, "/supported").await;
    assert_eq!(sup["kinds"][0]["scheme"], "exact");
    assert_eq!(sup["kinds"][0]["extra"]["extensions"][0], "cordonMandate");
    let h = get(&env.fac, "/health").await;
    assert_eq!(h["ok"], true);

    // --- Merchant A --------------------------------------------------------
    let pr = env.world.payment_required("/merchant-a/dataset", None).unwrap();
    let (draft, r, _) = agent_pay(&env, &pr, 1, false).await;
    assert_eq!(r.status, StatusCode::OK, "{:#}", r.body);
    let ok_body = body(&draft, &r.body, None, &holder);

    let (st, v) = post(&env.fac, "/verify", &ok_body).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["isValid"], true, "{v:#}");
    assert_eq!(v["payer"], cordon_core::address::fmt_account(&env.world.lock_account));

    // Rule 8: k2 alone (no Guardian k3) is not enough.
    let mut only_k2 = ok_body.clone();
    only_k2["paymentPayload"]["payload"]["signedTransaction"] = serde_json::to_value(draft.tx.to_json()).unwrap();
    let (_, v) = post(&env.fac, "/verify", &only_k2).await;
    assert_eq!(v["isValid"], false);
    assert_eq!(v["rule"], 8, "{v:#}");
    assert_eq!(v["invalidReason"], "insufficient_signatures");

    // accepted must be the requirement being paid.
    let mut other = ok_body.clone();
    other["paymentRequirements"]["amount"] = json!("3000000");
    let (_, v) = post(&env.fac, "/verify", &other).await;
    assert_eq!(v["invalidReason"], "requirements_mismatch", "{v:#}");
    // Rule 5: the same changed amount on both sides.
    other["paymentPayload"]["accepted"]["amount"] = json!("3000000");
    let (_, v) = post(&env.fac, "/verify", &other).await;
    assert_eq!(v["rule"], 5, "{v:#}");
    // Rule 4: a different payTo.
    let mut other = ok_body.clone();
    let rogue = cordon_core::address::fmt_account(&env.world.attacker);
    other["paymentRequirements"]["payTo"] = json!(rogue);
    other["paymentPayload"]["accepted"]["payTo"] = json!(rogue);
    let (_, v) = post(&env.fac, "/verify", &other).await;
    assert_eq!(v["rule"], 4, "{v:#}");
    // Rule 3: a feePayer that is not this facilitator.
    let mut other = ok_body.clone();
    other["paymentRequirements"]["extra"]["feePayer"] = json!(rogue);
    other["paymentPayload"]["accepted"]["extra"]["feePayer"] = json!(rogue);
    let (_, v) = post(&env.fac, "/verify", &other).await;
    assert_eq!(v["rule"], 3, "{v:#}");

    // Settle (twice: idempotent).
    let (st, s) = post(&env.fac, "/settle", &ok_body).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(s["success"], true, "{s:#}");
    let (_, s2) = post(&env.fac, "/settle", &ok_body).await;
    assert_eq!(s2["transaction"], s["transaction"]);
    let decision = r.body["decisionId"].as_str().unwrap();
    wait_booked(&env, decision).await;
    let view = env.guardian.mandates.get_mandate(1).await.unwrap().unwrap();
    assert_eq!(view.node.spent, 2 * EUDEMO);
    let lock = env.world.ledger.account(&env.world.lock_account).await.unwrap();
    assert_eq!(lock.token_balance("EUDemo"), Some(48 * EUDEMO));
    // The same transaction cannot be settled into a second payment.
    let (_, v) = post(&env.fac, "/verify", &ok_body).await;
    assert_eq!(v["invalidReason"], "nonce_mismatch", "{v:#}");

    // --- Merchant B: ZK presentation checked by the facilitator -----------
    let pr = env.world.payment_required("/merchant-b/wine", Some("wine-nonce-1")).unwrap();
    let (draft, r, zk) = agent_pay(&env, &pr, 1, true).await;
    assert_eq!(r.status, StatusCode::OK, "{:#}", r.body);
    let wine = body(&draft, &r.body, zk.clone(), &holder);
    let mut no_zk = wine.clone();
    no_zk["paymentPayload"]["payload"]["cordonProof"]
        .as_object_mut()
        .unwrap()
        .remove("zkPresentation");
    let (_, v) = post(&env.fac, "/verify", &no_zk).await;
    assert_eq!(v["invalidReason"], "zk_presentation_required", "{v:#}");
    let (_, v) = post(&env.fac, "/verify", &wine).await;
    assert_eq!(v["isValid"], true, "{v:#}");
    assert!(v["checks"].as_array().unwrap().iter().any(|c| c == "cis4_zk_presentation"));
    let (_, s) = post(&env.fac, "/settle", &wine).await;
    assert_eq!(s["success"], true, "{s:#}");
    wait_booked(&env, r.body["decisionId"].as_str().unwrap()).await;

    // Replaying the same presentation (same challenge) on a new payment is
    // refused by the Guardian.
    let pr2 = env.world.payment_required("/merchant-b/wine", Some("wine-nonce-1")).unwrap();
    let lock = env.world.lock_account;
    let nonce = api::expected_nonce(&env.guardian, &lock).await.unwrap();
    let d2 = agent::draft_payment(&pr2, lock, nonce, env.guardian.now_ms() / 1000 + 50, 1, 6, &env.world.k2).unwrap();
    let r2 = cosign::cosign(
        &env.guardian,
        CosignRequest {
            mandate_id: 1,
            payment_requirements: pr2.clone(),
            partial_signed_tx: serde_json::to_value(d2.tx.to_json()).unwrap(),
            scope_bit: Some(2),
            zk_presentation: zk,
            resource_url: d2.resource_url.clone(),
        },
    )
    .await;
    assert_eq!(r2.status, StatusCode::FORBIDDEN);
    assert_eq!(r2.body["rejectCode"], "CHALLENGE_REPLAYED", "{:#}", r2.body);

    // --- Rule 7: an expired transaction ------------------------------------
    let pr = env.world.payment_required("/merchant-a/dataset", None).unwrap();
    let (draft, r, _) = agent_pay(&env, &pr, 1, false).await;
    assert_eq!(r.status, StatusCode::OK, "{:#}", r.body);
    let late = body(&draft, &r.body, None, &holder);
    env.world.ledger.advance_time(120_000);
    let (_, v) = post(&env.fac, "/settle", &late).await;
    assert_eq!(v["success"], false);
    assert_eq!(v["errorReason"], "transaction_expired", "{v:#}");
}
