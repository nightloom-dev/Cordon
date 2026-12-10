//! `POST /api/cosign` — the strictly fail-closed checklist the Guardian runs
//! before it puts the `k3` signature on a Lock Account transaction
//! (PROJECT_SPEC §4.4, TECH_SPEC §3.1 / §4.1):
//!
//! 1. raw transaction inspection — V1, `TokenUpdate` (payload tag 27) with
//!    exactly one `transfer`, anything else is `FORBIDDEN_TX_TYPE`;
//! 2. the mandate (cascading revocation, `sender == lock_account`);
//! 3. binding to the x402 requirements (network, asset, amount, `payTo`),
//!    sponsor `== extra.feePayer`, `now < expiry <= now + 60 s`, scope,
//!    the CBOR memo (`mandateId`, `reqHash`, `decisionId`);
//! 4. the Lock Account access structure and the agent's `k2` signature at
//!    `signatures.sender["0"]["2"]`;
//! 5. the merchant's CIS-8004 badge (5 checks incl. `payTo == agentWallet`);
//! 6. the CIS-4 delegation credential (`Active`) and, when the merchant
//!    requires statements, the ZK presentation bound to the payment;
//! 7. `cordon_mandate::check_draw` simulation (parks a Human Consent request
//!    on `HumanConsentRequired`);
//! 8. per-Lock-Account mutex: nonce serialization and an in-flight spend
//!    reservation;
//! 9. `k3` signature, and an Art. 12 journal entry for ALLOW and DENY alike.

use crate::chain_ops::{outcome_rejection, MANDATE_UPDATE_ENERGY};
use crate::db::Reservation;
use crate::events;
use crate::state::AppState;
use axum::http::StatusCode;
use cordon_core::address::{fmt_account, parse_account};
use cordon_core::audit::{Decision, NewAuditEntry};
use cordon_core::badge::BadgeClaim;
use cordon_core::base::contracts_common::AccountAddress;
use cordon_core::chain::LedgerError;
use cordon_core::errors::{RejectCode, Rejection};
use cordon_core::hashing::{intent_hash, req_hash, sha256, zk_challenge, Hash32};
use cordon_core::mandate::{to_param, CheckDrawOk, CheckDrawParams, HashSha2256, RequestConsentParams};
use cordon_core::tx::{parse_serialized_hex, verify_ed25519, AccessStructure, ParsedTx, SignedTransactionJson};
use cordon_core::x402::{select_requirement, ExactRequirement, SCHEME_EXACT};
use cordon_zk::{cis4, presentation};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CosignRequest {
    pub mandate_id: u64,
    /// The `402` body (`{x402Version, accepts:[…]}`) or the selected
    /// `accepts[]` entry.
    pub payment_requirements: Value,
    /// `SignedTransactionJson` (with the `k2` signature), or the hex of the
    /// serialized `AccountTransactionV1`.
    pub partial_signed_tx: Value,
    #[serde(default)]
    pub scope_bit: Option<u64>,
    #[serde(default)]
    pub zk_presentation: Option<Value>,
    /// Resource URL (used for the ZK challenge origin when the requirement
    /// carries neither `merchantOrigin` nor `resource`).
    #[serde(default)]
    pub resource_url: Option<String>,
}

/// What the journal knows about the request, filled in as checks pass.
#[derive(Debug, Default, Clone)]
pub struct DecisionContext {
    pub mandate_id: u64,
    pub lock_account: Option<String>,
    pub merchant_token_id: Option<u64>,
    pub pay_to: Option<String>,
    pub asset: Option<String>,
    pub amount: Option<u64>,
    pub tx_digest: Option<String>,
    /// The `decisionId` carried in the transaction memo.
    pub tx_decision: Option<String>,
    pub pending_consent: Option<Value>,
    pub badge: Option<Value>,
    pub source: Option<&'static str>,
}

struct Approved {
    decision_id: String,
    k2_sig: Vec<u8>,
    k3_sig: Vec<u8>,
    audit_seq: u64,
    tx: ParsedTx,
    intent_hash: Hash32,
    check: CheckDrawOk,
    reused: bool,
}

pub struct CosignResult {
    pub status: StatusCode,
    pub body: Value,
}

fn rej(code: RejectCode, detail: impl Into<String>) -> Rejection {
    Rejection::new(code, detail)
}

fn chain(e: LedgerError) -> Rejection {
    rej(RejectCode::ChainUnavailable, e.to_string())
}

fn internal(e: impl std::fmt::Display) -> Rejection {
    rej(RejectCode::InternalError, e.to_string())
}

/// Parse `partialSignedTx` (JSON object or serialized hex).
pub fn parse_partial(v: &Value) -> Result<ParsedTx, Rejection> {
    match v {
        Value::String(s) => parse_serialized_hex(s).map_err(|e| rej(RejectCode::MalformedTx, format!("{e:#}"))),
        Value::Object(o) => {
            if let Some(Value::String(h)) = o.get("serializedHex") {
                if o.get("header").is_none() {
                    return parse_serialized_hex(h).map_err(|e| rej(RejectCode::MalformedTx, format!("{e:#}")));
                }
            }
            let j: SignedTransactionJson = serde_json::from_value(v.clone())
                .map_err(|e| rej(RejectCode::MalformedTx, format!("signed transaction JSON: {e}")))?;
            j.parse()
        }
        _ => Err(rej(RejectCode::MalformedTx, "partialSignedTx must be an object or a hex string")),
    }
}

/// The Lock Account must be exactly credential 0 with 4 keys, key
/// threshold 2, and the Guardian key at index 3.
pub fn check_lock_access(access: &AccessStructure, guardian_key: &[u8; 32]) -> Result<(), Rejection> {
    let bad = |d: String| rej(RejectCode::LockAccountMisconfigured, d);
    if access.credentials.len() != 1 || access.threshold != 1 {
        return Err(bad(format!(
            "expected 1 credential with account threshold 1, found {} credential(s), threshold {}",
            access.credentials.len(),
            access.threshold
        )));
    }
    let cred = access
        .credentials
        .get(&0)
        .ok_or_else(|| bad("credential 0 missing".into()))?;
    if cred.keys.len() != 4 || cred.threshold != 2 {
        return Err(bad(format!(
            "expected 4 keys with threshold 2, found {} key(s) with threshold {}",
            cred.keys.len(),
            cred.threshold
        )));
    }
    if cred.keys.get(&3) != Some(guardian_key) {
        return Err(bad("key index 3 is not the Guardian co-signing key".into()));
    }
    if !cred.keys.contains_key(&2) {
        return Err(bad("key index 2 (agent) missing".into()));
    }
    Ok(())
}

/// Journal id of a DENY decision (unique per decision, never reused).
pub fn deny_decision_id(basis: &str) -> String {
    hex::encode(sha256(
        format!("cordon:deny:v1|{basis}|{}", cordon_core::hashing::random_nonce_hex()).as_bytes(),
    ))
}

/// Run the checklist and produce the HTTP answer. Never panics; every
/// outcome is journaled.
pub async fn cosign(state: &AppState, req: CosignRequest) -> CosignResult {
    let mut ctx = DecisionContext {
        mandate_id: req.mandate_id,
        source: Some("cosign"),
        ..Default::default()
    };
    match evaluate(state, &req, &mut ctx).await {
        Ok(a) => allow_result(state, &ctx, a),
        Err(r) => deny(state, &ctx, &r),
    }
}

fn allow_result(state: &AppState, ctx: &DecisionContext, a: Approved) -> CosignResult {
    let k2 = hex::encode(&a.k2_sig);
    let k3 = hex::encode(&a.k3_sig);
    let body = json!({
        "approved": true,
        "decisionId": a.decision_id,
        "guardianSigHex": k3,
        "fullSenderSignatures": { "0": { "2": k2, "3": k3 } },
        "auditSeq": a.audit_seq,
        "intentHash": hex::encode(a.intent_hash),
        "consentUsed": a.check.consent_used,
        "availableAfter": a.check.available_after.to_string(),
        "dailyRemainingAfter": a.check.daily_remaining_after.to_string(),
        "merchantTokenId": ctx.merchant_token_id,
        "signedTransaction": a.tx.to_json(),
        "txHash": hex::encode(a.tx.tx_hash()),
        "badge": ctx.badge,
        "reused": a.reused,
    });
    if !a.reused {
        state.events.publish(
            events::COSIGN_ALLOW,
            json!({
                "decisionId": a.decision_id,
                "mandateId": ctx.mandate_id,
                "lockAccount": ctx.lock_account,
                "payTo": ctx.pay_to,
                "asset": ctx.asset,
                "amount": ctx.amount.map(|v| v.to_string()),
                "merchantTokenId": ctx.merchant_token_id,
                "auditSeq": a.audit_seq,
                "consentUsed": a.check.consent_used,
            }),
        );
    }
    CosignResult {
        status: StatusCode::OK,
        body,
    }
}

/// Journal a DENY and build the `403` answer.
pub fn deny(state: &AppState, ctx: &DecisionContext, r: &Rejection) -> CosignResult {
    let basis = ctx
        .tx_decision
        .clone()
        .or_else(|| ctx.tx_digest.clone())
        .unwrap_or_else(|| format!("mandate-{}", ctx.mandate_id));
    let decision_id = deny_decision_id(&basis);
    let entry = state.db.append_audit(
        NewAuditEntry {
            decision_id: decision_id.clone(),
            mandate_id: Some(ctx.mandate_id),
            lock_account: ctx.lock_account.clone(),
            merchant_token_id: ctx.merchant_token_id,
            pay_to: ctx.pay_to.clone(),
            asset: ctx.asset.clone(),
            amount: ctx.amount,
            reason: r.code.as_str().to_string(),
            tx_digest: ctx.tx_digest.clone(),
        },
        Decision::Deny,
        state.now_ms(),
    );
    let audit_seq = match entry {
        Ok(e) => e.seq,
        Err(e) => {
            tracing::error!("audit journal write failed: {e:#}");
            return CosignResult {
                status: StatusCode::INTERNAL_SERVER_ERROR,
                body: json!({
                    "approved": false,
                    "rejectCode": RejectCode::InternalError.as_str(),
                    "reason": format!("audit journal unavailable: {e}"),
                }),
            };
        }
    };
    tracing::info!(mandate = ctx.mandate_id, code = %r.code, "DENY {}", r.detail);
    let mut body = json!({
        "approved": false,
        "decisionId": decision_id,
        "txDecisionId": ctx.tx_decision,
        "rejectCode": r.code.as_str(),
        "category": r.code.category().as_str(),
        "reason": r.reason(),
        "auditSeq": audit_seq,
    });
    if let Some(p) = &ctx.pending_consent {
        body["pendingConsent"] = p.clone();
    }
    if let Some(b) = &ctx.badge {
        body["badge"] = b.clone();
    }
    state.events.publish(
        events::COSIGN_DENY,
        json!({
            "decisionId": decision_id,
            "mandateId": ctx.mandate_id,
            "lockAccount": ctx.lock_account,
            "payTo": ctx.pay_to,
            "asset": ctx.asset,
            "amount": ctx.amount.map(|v| v.to_string()),
            "merchantTokenId": ctx.merchant_token_id,
            "rejectCode": r.code.as_str(),
            "reason": r.reason(),
            "auditSeq": audit_seq,
            "source": ctx.source,
        }),
    );
    CosignResult {
        status: StatusCode::FORBIDDEN,
        body,
    }
}

/// Park a Human Consent request on chain (`request_consent` from the
/// Guardian account). Idempotent while a consent for the intent is live.
#[allow(clippy::too_many_arguments)]
pub async fn park_consent(
    state: &AppState,
    mandate_id: u64,
    pay_to: AccountAddress,
    merchant_token_id: Option<u64>,
    token_id: &str,
    amount: u64,
    intent: Hash32,
) -> Result<Value, Rejection> {
    let intent_hex = hex::encode(intent);
    let now = state.now_ms();
    if let Some(c) = state.mandates.get_consent(intent).await.map_err(chain)? {
        let exp = c.expires_at.timestamp_millis();
        if exp >= now {
            return Ok(json!({
                "intentHash": intent_hex,
                "approved": c.approved,
                "expiresAt": iso_ms(exp),
                "expiresAtMs": exp,
                "txHash": Value::Null,
            }));
        }
    }
    let p = RequestConsentParams {
        intent_hash: HashSha2256(intent),
        mandate_id,
        pay_to,
        merchant_token_id,
        token_id: token_id.to_string(),
        amount,
        ttl_ms: state.settings.consent_ttl_ms,
    };
    let out = state
        .guardian_update(
            state.contracts.mandate,
            "cordon_mandate.request_consent",
            to_param(&p),
            MANDATE_UPDATE_ENERGY,
        )
        .await
        .map_err(chain)?;
    if !out.success {
        return Err(outcome_rejection(&out));
    }
    let expires = state.now_ms() + state.settings.consent_ttl_ms;
    state
        .db
        .upsert_consent(&intent_hex, mandate_id, "pending", Some(&out.tx_hash), None, Some(amount), Some(&fmt_account(&pay_to)))
        .map_err(internal)?;
    let view = json!({
        "intentHash": intent_hex,
        "mandateId": mandate_id,
        "payTo": fmt_account(&pay_to),
        "merchantTokenId": merchant_token_id,
        "tokenId": token_id,
        "amount": amount.to_string(),
        "expiresAt": iso_ms(expires),
        "expiresAtMs": expires,
        "txHash": out.tx_hash,
        "explorerUrl": state.explorer_tx(&out.tx_hash),
    });
    state.events.publish(events::CONSENT_REQUESTED, view.clone());
    Ok(view)
}

pub fn iso_ms(ms: u64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms as i64)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

async fn evaluate(state: &AppState, req: &CosignRequest, ctx: &mut DecisionContext) -> Result<Approved, Rejection> {
    // --- 1. raw transaction inspection (before anything else) -------------
    let mut tx = parse_partial(&req.partial_signed_tx)?;
    let sign_hash = tx.sign_hash();
    let digest = hex::encode(sign_hash);
    ctx.tx_digest = Some(digest.clone());
    ctx.lock_account = Some(fmt_account(&tx.sender()));
    let transfer = tx.inspect()?;
    ctx.pay_to = Some(fmt_account(&transfer.recipient));
    ctx.asset = Some(transfer.token_id.clone());
    ctx.amount = Some(transfer.amount);
    if let Ok(m) = ParsedTx::cordon_memo(&transfer) {
        ctx.tx_decision = Some(hex::encode(m.decision_id));
    }

    // --- 2. mandate -------------------------------------------------------
    let view = state
        .mandates
        .get_mandate(req.mandate_id)
        .await
        .map_err(chain)?
        .ok_or_else(|| rej(RejectCode::MandateNotFound, format!("mandate {} does not exist", req.mandate_id)))?;
    let node = view.node.clone();
    let lock_s = fmt_account(&node.lock_account);
    ctx.lock_account = Some(lock_s.clone());
    if view.effective_revoked {
        return Err(rej(
            RejectCode::MandateOrAncestorRevoked,
            format!("mandate {} or one of its ancestors {:?} is revoked", node.id, node.ancestor_ids),
        ));
    }
    if tx.sender() != node.lock_account {
        return Err(rej(
            RejectCode::SenderMismatch,
            format!("sender {} is not the mandate's Lock Account {lock_s}", fmt_account(&tx.sender())),
        ));
    }

    // --- 3. binding to the x402 requirements -------------------------------
    let (accepted, resource_url) = select_requirement(&req.payment_requirements)?;
    let requirement = ExactRequirement::from_value(&accepted)?;
    if requirement.scheme != SCHEME_EXACT {
        return Err(rej(RejectCode::RequirementsMismatch, format!("scheme {:?} is not `exact`", requirement.scheme)));
    }
    if requirement.network != state.cfg.network {
        return Err(rej(
            RejectCode::NetworkMismatch,
            format!("requirements are for {}, this Guardian serves {}", requirement.network, state.cfg.network),
        ));
    }
    let amount = requirement.amount_u64()?;
    if requirement.asset != transfer.token_id {
        return Err(rej(
            RejectCode::RequirementsMismatch,
            format!("transaction token {} != required asset {}", transfer.token_id, requirement.asset),
        ));
    }
    if amount != transfer.amount {
        return Err(rej(
            RejectCode::RequirementsMismatch,
            format!("transaction amount {} != required amount {amount}", transfer.amount),
        ));
    }
    let pay_to = parse_account(&requirement.pay_to)
        .map_err(|e| rej(RejectCode::RequirementsMismatch, format!("payTo: {e}")))?;
    if pay_to != transfer.recipient {
        return Err(rej(
            RejectCode::RequirementsMismatch,
            format!("transaction recipient {} != payTo {}", fmt_account(&transfer.recipient), requirement.pay_to),
        ));
    }
    if transfer.decimals != state.cfg.plt_decimals && transfer.token_id == state.cfg.plt_token_id {
        return Err(rej(
            RejectCode::RequirementsMismatch,
            format!("amount decimals {} != token decimals {}", transfer.decimals, state.cfg.plt_decimals),
        ));
    }
    let ext = requirement.mandate_ext().cloned();
    ctx.merchant_token_id = ext.as_ref().and_then(|e| e.merchant_token_id);

    // Sponsor == extra.feePayer (and the Cordon facilitator, if configured).
    let sponsor = tx
        .sponsor()
        .ok_or_else(|| rej(RejectCode::SponsorMismatch, "transaction is not sponsored (V1 sponsor missing)"))?;
    let fee_payer = requirement
        .extra
        .fee_payer
        .as_deref()
        .ok_or_else(|| rej(RejectCode::SponsorMismatch, "requirements carry no extra.feePayer"))?;
    let fee_payer = parse_account(fee_payer).map_err(|e| rej(RejectCode::SponsorMismatch, format!("feePayer: {e}")))?;
    if sponsor != fee_payer {
        return Err(rej(
            RejectCode::SponsorMismatch,
            format!("sponsor {} != extra.feePayer {}", fmt_account(&sponsor), fmt_account(&fee_payer)),
        ));
    }
    if let Some(s) = state.sponsor {
        if s != sponsor {
            return Err(rej(
                RejectCode::SponsorMismatch,
                format!("sponsor {} is not the Cordon facilitator {}", fmt_account(&sponsor), fmt_account(&s)),
            ));
        }
    }
    if sponsor == tx.sender() || sponsor == transfer.recipient {
        return Err(rej(RejectCode::SponsorMismatch, "sponsor must differ from sender and recipient"));
    }

    // now < expiry <= now + min(maxTimeoutSeconds, 60).
    let now_s = state.now_ms() / 1000;
    let expiry = tx.expiry_secs();
    if expiry <= now_s {
        return Err(rej(RejectCode::TxExpired, format!("expiry {expiry} is not after now {now_s}")));
    }
    let window = requirement.max_timeout_seconds.min(state.settings.max_expiry_secs);
    if expiry > now_s + window + state.settings.clock_skew_secs {
        return Err(rej(
            RejectCode::ExpiryTooFar,
            format!("expiry {expiry} exceeds now + {window}s ({})", now_s + window),
        ));
    }

    // Scope.
    let scope_bit = match (ext.as_ref().map(|e| e.scope_bit).filter(|b| *b != 0), req.scope_bit) {
        (Some(e), Some(r)) if e != r => {
            return Err(rej(RejectCode::ScopeMismatch, format!("scopeBit {r} != merchant scopeBit {e}")))
        }
        (Some(e), _) => e,
        (None, Some(r)) if r != 0 => r,
        // No Cordon extension and no scope: a payee that presents no badge.
        _ if ext.is_none() => {
            return Err(rej(
                RejectCode::RecipientNotEligible,
                "the payee presents no CIS-8004 badge (requirements carry no extra.cordonMandate)",
            ))
        }
        _ => return Err(rej(RejectCode::ScopeMismatch, "no scopeBit for this purchase")),
    };

    // CBOR memo binding.
    let memo = ParsedTx::cordon_memo(&transfer)?;
    let rh = req_hash(&accepted);
    if memo.mandate_id != req.mandate_id {
        return Err(rej(
            RejectCode::MemoMismatch,
            format!("memo mandateId {} != {}", memo.mandate_id, req.mandate_id),
        ));
    }
    if memo.req_hash != rh {
        return Err(rej(
            RejectCode::MemoMismatch,
            format!("memo reqHash {} != SHA-256(canonical requirements) {}", hex::encode(memo.req_hash), hex::encode(rh)),
        ));
    }
    // The payer chooses the decision id (docs/WIRE.md): it is in the memo the
    // agent signs before the Guardian decides. A repeated one is refused below.
    if memo.decision_id == [0u8; 32] {
        return Err(rej(RejectCode::MemoMismatch, "memo decisionId must not be all zeroes"));
    }
    let decision_hex = hex::encode(memo.decision_id);
    ctx.tx_decision = Some(decision_hex.clone());

    // --- 4. Lock Account keys and the agent's k2 signature -----------------
    let account = state.ledger.account(&node.lock_account).await.map_err(chain)?;
    check_lock_access(&account.access, &state.guardian_pubkey())?;
    let k2_pub = *account.access.key(0, 2).expect("checked");
    for (c, keys) in &tx.sender_sigs.signatures {
        for k in keys.keys() {
            if c.index != 0 || (k.0 != 2 && k.0 != 3) {
                return Err(rej(
                    RejectCode::AgentSignatureInvalid,
                    format!("unexpected sender signature at {}/{}: only the agent key (0/2) may pre-sign", c.index, k.0),
                ));
            }
        }
    }
    let k2_sig = tx
        .sender_signature_at(0, 2)
        .ok_or_else(|| rej(RejectCode::AgentSignatureInvalid, "no agent signature at signatures.sender[\"0\"][\"2\"]"))?
        .to_vec();
    if !verify_ed25519(&k2_pub, &sign_hash, &k2_sig) {
        return Err(rej(RejectCode::AgentSignatureInvalid, "k2 signature does not verify over the V1 sign digest"));
    }
    let lineage = state.mandates.lineage(&view).await?;
    // The contract lets anyone write a mandate that names somebody else's
    // Lock Account, and a sub-mandate under it on that account's public `k2`.
    // What binds an account to its principal's mandate is the credential this
    // Guardian issued to the account's `k2`: a key holds one, for one mandate,
    // and only that mandate and those below it spend from the account.
    let owner = state.db.credential(&hex::encode(k2_pub)).map_err(internal)?.map(|c| c.mandate_id);
    if !owner.is_some_and(|id| lineage.iter().any(|v| v.node.id == id)) {
        return Err(rej(
            RejectCode::SenderMismatch,
            format!("Lock Account {lock_s} is not this mandate's to spend from: its agent key was registered for another"),
        ));
    }
    if !lineage.iter().any(|v| v.node.cis4_holder_key.0 == k2_pub) {
        return Err(rej(
            RejectCode::AgentSignatureInvalid,
            "the Lock Account agent key is not the CIS-4 holder key of this mandate or its ancestors",
        ));
    }

    // --- 5. CIS-8004 merchant badge ----------------------------------------
    let badge = ext.as_ref().and_then(|e| e.merchant_badge.clone());
    // Origin of the merchant's registered Agent Card: the ZK challenge names it.
    let mut card_origin: Option<String> = None;
    if node.require_verified_merchant || badge.is_some() {
        if badge.is_none() && ctx.merchant_token_id.is_none() {
            return Err(rej(
                RejectCode::RecipientNotEligible,
                format!("payee {} presents no CIS-8004 badge; the mandate requires a verified merchant", requirement.pay_to),
            ));
        }
        let claim = BadgeClaim {
            badge,
            merchant_token_id: ctx.merchant_token_id,
            pay_to: Some(transfer.recipient),
        };
        let (report, res) = state.badge.verify(&claim).await;
        ctx.badge = serde_json::to_value(&report).ok();
        let agent = res?;
        ctx.merchant_token_id = Some(agent.token_id.0);
        card_origin = agent.agent_uri.as_deref().map(cordon_core::hashing::url_origin);
    }

    // --- 6. CIS-4 delegation credential and ZK presentation ---------------
    let holder = node.cis4_holder_key.0;
    let status = cis4::credential_status(state.ledger.as_ref(), state.contracts.cis4, holder).await?;
    cis4::require_active(status)?;
    let required = ext.as_ref().map(|e| e.required_statements.clone()).unwrap_or_default();
    let mut challenge_hex = None;
    if !required.is_empty() {
        let pres = req.zk_presentation.as_ref().ok_or_else(|| {
            rej(
                RejectCode::ZkPresentationRequired,
                format!("merchant requires {} statement(s); no zkPresentation supplied", required.len()),
            )
        })?;
        // docs/WIRE.md: the origin of the registered Agent Card, so a
        // presentation relayed through another site fails. Without a badge,
        // the resource's origin.
        let origin = card_origin
            .clone()
            .or_else(|| requirement.merchant_origin(resource_url.as_deref().or(req.resource_url.as_deref())))
            .ok_or_else(|| rej(RejectCode::RequirementsMismatch, "cannot determine the merchant origin for the ZK challenge"))?;
        let nonce = ext
            .as_ref()
            .and_then(|e| e.challenge_nonce.clone())
            .ok_or_else(|| rej(RejectCode::RequirementsMismatch, "requirements carry no challengeNonce"))?;
        let challenge = zk_challenge(&origin, &requirement.pay_to, &requirement.amount, &requirement.asset, &nonce);
        let global = state
            .global()
            .await
            .map_err(|e| rej(RejectCode::ChainUnavailable, e.body.to_string()))?;
        let issuer_key = state.issuer_key().await;
        presentation::verify(global, pres, &challenge, state.contracts.cis4, issuer_key, Some(holder), &required)?;
        let ch = hex::encode(challenge);
        if let Some(other) = state.db.challenge_owner(&ch).map_err(internal)? {
            if other != decision_hex {
                return Err(rej(
                    RejectCode::ChallengeReplayed,
                    format!("challenge {ch} was already used by decision {other}"),
                ));
            }
        }
        challenge_hex = Some(ch);
    }

    // --- 7. check_draw simulation -------------------------------------------
    let intent = intent_hash(req.mandate_id, &transfer.recipient, &transfer.token_id, amount);
    let params = CheckDrawParams {
        mandate_id: req.mandate_id,
        caller_agent_account: node.agent_account,
        merchant_token_id: ctx.merchant_token_id,
        pay_to: transfer.recipient,
        token_id: transfer.token_id.clone(),
        amount,
        scope_bit,
        intent_hash: HashSha2256(intent),
    };
    let check = match state
        .mandates
        .check_draw(&params, Some(state.guardian.address()))
        .await
        .map_err(chain)?
    {
        Ok(ok) => ok,
        Err(r) if r.code == RejectCode::HumanConsentRequired => {
            let pending = park_consent(
                state,
                req.mandate_id,
                transfer.recipient,
                ctx.merchant_token_id,
                &transfer.token_id,
                amount,
                intent,
            )
            .await?;
            ctx.pending_consent = Some(pending);
            return Err(rej(
                RejectCode::HumanConsentRequired,
                format!(
                    "amount {amount} exceeds the human consent threshold {}; consent requested for intent {}",
                    node.human_consent_threshold,
                    hex::encode(intent)
                ),
            ));
        }
        Err(r) => return Err(r),
    };

    // --- 8. nonce serialization and spend reservation ---------------------
    let mutex = state.lock_mutex(&node.lock_account);
    let _guard = mutex.lock().await;
    let now = state.now_ms();
    state.db.expire_reservations(now).map_err(internal)?;
    if let Some(existing) = state.db.reservation(&decision_hex).map_err(internal)? {
        if existing.status == "reserved" && existing.tx_digest.as_deref() == Some(digest.as_str()) {
            // Same transaction again: re-issue the (deterministic) signature.
            let k3_sig = state.k3.sign(&sign_hash);
            tx.add_sender_signature(0, 3, k3_sig.clone());
            return Ok(Approved {
                decision_id: decision_hex,
                k2_sig,
                k3_sig,
                audit_seq: existing.audit_seq.unwrap_or(0),
                tx,
                intent_hash: intent,
                check,
                reused: true,
            });
        }
        return Err(rej(
            RejectCode::DuplicateDecisionId,
            match existing.status.as_str() {
                "settled" => format!("decision {decision_hex} is already settled"),
                "reserved" => format!("decision {decision_hex} is already reserved for a different transaction"),
                other => format!("decision {decision_hex} was already used ({other})"),
            },
        ));
    }
    if state.db.audit_by_decision(&decision_hex).map_err(internal)?.is_some() {
        return Err(rej(RejectCode::DuplicateDecisionId, format!("decision {decision_hex} is already in the audit log")));
    }
    let account = state.ledger.account(&node.lock_account).await.map_err(chain)?;
    let chain_next = account.next_nonce;
    let active = state.db.active_reservations(&lock_s, now).map_err(internal)?;
    let in_flight: Vec<&Reservation> = active.iter().filter(|r| r.nonce >= chain_next).collect();
    let reserved: BTreeSet<u64> = in_flight.iter().map(|r| r.nonce).collect();
    let nonce = tx.nonce();
    if nonce < chain_next {
        return Err(rej(
            RejectCode::NonceMismatch,
            format!("nonce {nonce} is already used; the Lock Account's next nonce is {chain_next}"),
        ));
    }
    if reserved.contains(&nonce) {
        return Err(rej(
            RejectCode::NonceBusy,
            format!("nonce {nonce} is reserved by another in-flight payment"),
        ));
    }
    let expected_nonce = chain_next + reserved.len() as u64;
    if nonce != expected_nonce {
        return Err(rej(
            RejectCode::NonceMismatch,
            format!("nonce {nonce} != expected {expected_nonce} (next {chain_next} + {} in flight)", reserved.len()),
        ));
    }
    let pending_mandate: u64 = active.iter().filter(|r| r.mandate_id == req.mandate_id).map(|r| r.amount).sum();
    if pending_mandate > check.available_after {
        return Err(rej(
            RejectCode::TotalCapExceeded,
            format!(
                "amount {amount} plus {pending_mandate} in flight exceeds the available budget {}",
                check.available_after + amount
            ),
        ));
    }
    if pending_mandate > check.daily_remaining_after {
        return Err(rej(
            RejectCode::DailyLimitExceeded,
            format!(
                "amount {amount} plus {pending_mandate} in flight exceeds the remaining daily limit {}",
                check.daily_remaining_after + amount
            ),
        ));
    }
    let pending_balance: u64 = in_flight.iter().map(|r| r.amount).sum();
    let balance = account.token_balance(&transfer.token_id).unwrap_or(0);
    if pending_balance + amount > balance {
        return Err(rej(
            RejectCode::InsufficientBalance,
            format!("Lock Account holds {balance}, needs {amount} + {pending_balance} in flight"),
        ));
    }

    // --- 9. k3 signature + journal ----------------------------------------
    let k3_sig = state.k3.sign(&sign_hash);
    let entry = state
        .db
        .append_audit(
            NewAuditEntry {
                decision_id: decision_hex.clone(),
                mandate_id: Some(req.mandate_id),
                lock_account: Some(lock_s.clone()),
                merchant_token_id: ctx.merchant_token_id,
                pay_to: ctx.pay_to.clone(),
                asset: ctx.asset.clone(),
                amount: Some(amount),
                reason: "OK".into(),
                tx_digest: Some(digest.clone()),
            },
            Decision::Allow,
            now,
        )
        .map_err(internal)?;
    state
        .db
        .insert_reservation(&Reservation {
            decision_id: decision_hex.clone(),
            mandate_id: req.mandate_id,
            lock_account: lock_s,
            amount,
            nonce,
            status: "reserved".into(),
            tx_hash: Some(hex::encode(tx.tx_hash())),
            created_at: now,
            tx_digest: Some(digest),
            pay_to: ctx.pay_to.clone(),
            intent_hash: check.consent_used.then(|| hex::encode(intent)),
            expires_at: Some(expiry * 1000 + state.settings.reservation_grace_ms),
            audit_seq: Some(entry.seq),
        })
        .map_err(internal)?;
    if let Some(ch) = challenge_hex {
        state.db.use_challenge(&ch, &decision_hex, req.mandate_id).map_err(internal)?;
    }
    tx.add_sender_signature(0, 3, k3_sig.clone());
    tracing::info!(mandate = req.mandate_id, amount, "ALLOW {decision_hex}");
    Ok(Approved {
        decision_id: decision_hex,
        k2_sig,
        k3_sig,
        audit_seq: entry.seq,
        tx,
        intent_hash: intent,
        check,
        reused: false,
    })
}
