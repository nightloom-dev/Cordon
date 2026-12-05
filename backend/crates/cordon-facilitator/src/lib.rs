//! `cordon-facilitator` (:4002): an x402 v2 facilitator for the `exact`
//! scheme on Concordium (TECH_SPEC §4.2, PROJECT_SPEC §4.5).
//!
//! `/verify` runs the 9 MUST checks of `scheme_exact_concordium.md`:
//!
//! 1. transaction version 1 that deserializes strictly;
//! 2. a valid `header.sender` (and it is not the sponsor);
//! 3. `header.sponsor == extra.feePayer ==` this facilitator's sponsor;
//! 4. `recipient == payTo`;
//! 5. `amount ==` the required amount (strict, same decimals);
//! 6. a `TokenUpdate` whose `tokenId == asset`;
//! 7. `now < expiry <= now + maxTimeoutSeconds`;
//! 8. every `signatures.sender` entry verifies against the sender's on-chain
//!    keys and the account's thresholds are met (2-of-4 on a Lock Account);
//! 9. exactly one `transfer`, and the sponsor appears nowhere but in the
//!    sponsor field;
//!
//! plus the sponsor's own protection (PLT balance, `nonce == nextNonce`,
//! energy cap, per-sender rate limit), the Cordon binding (CBOR memo,
//! `cordonProof`, mandate on chain) and the CIS-4 ZK presentation when the
//! merchant requires statements.
//!
//! `/settle` re-verifies, adds the sponsor signature, submits, waits for
//! finalization and notifies the Guardian (`record_draw`).

use anyhow::Context as _;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cordon_core::address::{fmt_account, fmt_contract, parse_account};
use cordon_core::base::contracts_common::{AccountAddress, ContractAddress};
use cordon_core::base::id::constants::ArCurve;
use cordon_core::base::id::types::GlobalContext;
use cordon_core::chain::{AccountSigner, InvokeOutcome, LedgerError, SharedLedger, TxOutcome};
use cordon_core::config::Config;
use cordon_core::errors::RejectCode;
use cordon_core::hashing::{req_hash, zk_challenge, Hash32};
use cordon_core::mandate::{from_return, to_param, GetMandateParams, MandateView};
use cordon_core::tx::{check_signatures, ParsedTx};
use cordon_core::x402::{select_requirement, ExactRequirement, PaymentPayload, SCHEME_EXACT, X402_VERSION};
use cordon_zk::{cis4, presentation};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

pub const DEFAULT_PORT: u16 = 4002;

// ---------------------------------------------------------------------------
// Settings & state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Settings {
    /// Upper bound of `maxTimeoutSeconds` honoured (Cordon: 60 s).
    pub max_timeout_secs: u64,
    /// Tolerated clock skew for the expiry window.
    pub clock_skew_secs: u64,
    /// Highest transaction energy the sponsor pays for.
    pub max_energy: u64,
    /// `/verify` + `/settle` calls per sender per minute.
    pub rate_limit_per_min: usize,
    /// How long `/settle` waits for finalization.
    pub finality_timeout_secs: u64,
    /// How long `/settle` waits for earlier nonces of the sender to land.
    pub nonce_wait_secs: u64,
}

impl Settings {
    pub fn from_env() -> Self {
        let n = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(d);
        Self {
            max_timeout_secs: n("FACILITATOR_MAX_TIMEOUT_SECS", 60),
            clock_skew_secs: n("FACILITATOR_CLOCK_SKEW_SECS", 5),
            max_energy: n("FACILITATOR_MAX_ENERGY", 20_000),
            rate_limit_per_min: n("FACILITATOR_RATE_LIMIT_PER_MIN", 60) as usize,
            finality_timeout_secs: n("FACILITATOR_FINALITY_TIMEOUT_SECS", 30),
            nonce_wait_secs: n("FACILITATOR_NONCE_WAIT_SECS", 20),
        }
    }
}

/// Receives finalized settlements (the Guardian's `record_draw` trigger).
#[async_trait::async_trait]
pub trait SettleNotifier: Send + Sync {
    async fn settled(&self, body: Value) -> anyhow::Result<Value>;
}

/// `POST {GUARDIAN_URL}/api/internal/settled` with the internal token.
pub struct HttpGuardianNotifier {
    pub url: String,
    pub token: String,
    pub client: reqwest::Client,
}

#[async_trait::async_trait]
impl SettleNotifier for HttpGuardianNotifier {
    async fn settled(&self, body: Value) -> anyhow::Result<Value> {
        let url = format!("{}/api/internal/settled", self.url.trim_end_matches('/'));
        let mut last = None;
        for attempt in 0..4u64 {
            match self
                .client
                .post(&url)
                .header("x-cordon-internal-token", &self.token)
                .json(&body)
                .timeout(Duration::from_secs(60))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => return Ok(r.json().await.unwrap_or(Value::Null)),
                Ok(r) if r.status().is_client_error() => {
                    let st = r.status();
                    let t = r.text().await.unwrap_or_default();
                    anyhow::bail!("guardian refused the settlement ({st}): {t}");
                }
                Ok(r) => last = Some(format!("guardian answered {}", r.status())),
                Err(e) => last = Some(e.to_string()),
            }
            tokio::time::sleep(Duration::from_millis(500 * (attempt + 1))).await;
        }
        anyhow::bail!("guardian unreachable: {}", last.unwrap_or_default())
    }
}

pub struct FacilitatorParts {
    pub cfg: Config,
    pub ledger: SharedLedger,
    pub sponsor: AccountSigner,
    /// `cordon_mandate` (optional: without it the mandate cross-check is
    /// skipped).
    pub mandate_contract: Option<ContractAddress>,
    /// CIS-4 registry of the delegation credentials.
    pub cis4: Option<ContractAddress>,
    pub notifier: Option<Arc<dyn SettleNotifier>>,
    pub settings: Settings,
}

pub struct FacilitatorState {
    pub cfg: Config,
    pub ledger: SharedLedger,
    pub sponsor: AccountSigner,
    pub mandate_contract: Option<ContractAddress>,
    pub cis4: Option<ContractAddress>,
    pub notifier: Option<Arc<dyn SettleNotifier>>,
    pub settings: Settings,
    rate: Mutex<HashMap<AccountAddress, VecDeque<u64>>>,
    sender_locks: Mutex<HashMap<AccountAddress, Arc<tokio::sync::Mutex<()>>>>,
    /// tx hash → settle answer (idempotent `/settle`).
    settled: Mutex<HashMap<String, Value>>,
    /// ZK challenge → tx hash that consumed it.
    challenges: Mutex<HashMap<String, String>>,
    global: tokio::sync::OnceCell<GlobalContext<ArCurve>>,
    issuer_key: tokio::sync::OnceCell<[u8; 32]>,
}

impl FacilitatorState {
    pub fn new(p: FacilitatorParts) -> Arc<Self> {
        Arc::new(Self {
            cfg: p.cfg,
            ledger: p.ledger,
            sponsor: p.sponsor,
            mandate_contract: p.mandate_contract,
            cis4: p.cis4,
            notifier: p.notifier,
            settings: p.settings,
            rate: Mutex::new(HashMap::new()),
            sender_locks: Mutex::new(HashMap::new()),
            settled: Mutex::new(HashMap::new()),
            challenges: Mutex::new(HashMap::new()),
            global: tokio::sync::OnceCell::new(),
            issuer_key: tokio::sync::OnceCell::new(),
        })
    }

    /// Production wiring: gRPC node, sponsor key export, Guardian over HTTP.
    pub async fn from_config(cfg: Config) -> anyhow::Result<Arc<Self>> {
        let ledger = cordon_core::chain::connect_grpc(&cfg.grpc_endpoint)
            .await
            .with_context(|| format!("connecting to {}", cfg.grpc_endpoint))?;
        let path = cfg.sponsor_key_path.clone().context("SPONSOR_KEY_PATH is not set")?;
        let sponsor = AccountSigner::from_export_file(&path)
            .with_context(|| format!("reading sponsor key {}", path.display()))?;
        if let Some(a) = cfg.sponsor_account {
            anyhow::ensure!(a == sponsor.address, "SPONSOR_ACCOUNT {a} does not match the key file account {}", sponsor.address);
        }
        let notifier: Arc<dyn SettleNotifier> = Arc::new(HttpGuardianNotifier {
            url: cfg.guardian_url.clone(),
            token: cfg.internal_token.clone(),
            client: reqwest::Client::new(),
        });
        Ok(Self::new(FacilitatorParts {
            mandate_contract: cfg.cordon_mandate,
            cis4: cfg.cis4,
            ledger,
            sponsor,
            notifier: Some(notifier),
            settings: Settings::from_env(),
            cfg,
        }))
    }

    pub fn now_ms(&self) -> u64 {
        self.ledger.now_ms()
    }

    fn sender_lock(&self, a: &AccountAddress) -> Arc<tokio::sync::Mutex<()>> {
        self.sender_locks
            .lock()
            .expect("sender locks")
            .entry(*a)
            .or_default()
            .clone()
    }

    /// Sliding one-minute window per sender.
    fn rate_ok(&self, a: &AccountAddress) -> bool {
        let now = self.now_ms();
        let mut m = self.rate.lock().expect("rate map");
        let q = m.entry(*a).or_default();
        while q.front().is_some_and(|t| now.saturating_sub(*t) > 60_000) {
            q.pop_front();
        }
        if q.len() >= self.settings.rate_limit_per_min {
            return false;
        }
        q.push_back(now);
        true
    }

    async fn global(&self) -> Result<&GlobalContext<ArCurve>, Invalid> {
        self.global
            .get_or_try_init(|| async { self.ledger.global_context().await })
            .await
            .map_err(|e| Invalid::new(0, "chain_unavailable", format!("cryptographic parameters: {e}")))
    }

    async fn issuer_key(&self, registry: ContractAddress) -> Result<[u8; 32], Invalid> {
        self.issuer_key
            .get_or_try_init(|| async { cis4::issuer_key(self.ledger.as_ref(), registry).await })
            .await
            .copied()
            .map_err(|e| Invalid::new(0, "chain_unavailable", format!("CIS-4 issuer key: {e:#}")))
    }

    fn explorer(&self, tx: &str) -> Option<String> {
        (self.ledger.kind() != "memory").then(|| self.cfg.explorer_tx_url(tx))
    }
}

// ---------------------------------------------------------------------------
// Verification
// ---------------------------------------------------------------------------

/// A failed check: which MUST rule (1–9, 0 for the extra checks), an x402
/// style reason and a human detail.
#[derive(Debug, Clone)]
pub struct Invalid {
    pub rule: u8,
    pub reason: &'static str,
    pub detail: String,
}

impl Invalid {
    pub fn new(rule: u8, reason: &'static str, detail: impl Into<String>) -> Self {
        Self { rule, reason, detail: detail.into() }
    }
}

fn bad(rule: u8, reason: &'static str, detail: impl Into<String>) -> Invalid {
    Invalid::new(rule, reason, detail)
}

/// What a successful verification established.
#[derive(Debug, Clone)]
pub struct Verified {
    pub tx: ParsedTx,
    pub payer: AccountAddress,
    pub amount: u64,
    pub pay_to: AccountAddress,
    pub token_id: String,
    pub decision_id: Option<String>,
    pub mandate_id: Option<u64>,
    pub challenge: Option<String>,
    pub checks: Vec<&'static str>,
}

/// Body of `/verify` and `/settle` (x402 v2; `x402Version` optional).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FacilitatorBody {
    #[serde(default)]
    pub x402_version: Option<u32>,
    pub payment_payload: Value,
    pub payment_requirements: Value,
}

fn parse_payload(v: &Value) -> Result<PaymentPayload, Invalid> {
    match v {
        // The raw `X-PAYMENT` header value is accepted too.
        Value::String(s) => PaymentPayload::from_header(s)
            .map_err(|e| bad(1, "invalid_payload", format!("X-PAYMENT does not decode: {e:#}"))),
        _ => serde_json::from_value(v.clone()).map_err(|e| bad(1, "invalid_payload", format!("paymentPayload: {e}"))),
    }
}

async fn get_mandate(st: &FacilitatorState, contract: ContractAddress, id: u64) -> Result<Option<MandateView>, Invalid> {
    match st
        .ledger
        .invoke(contract, "cordon_mandate.get_mandate", to_param(&GetMandateParams { mandate_id: id }), None)
        .await
    {
        Ok(InvokeOutcome::Success { return_value }) => from_return(&return_value)
            .map(Some)
            .map_err(|e| bad(0, "chain_unavailable", format!("get_mandate: {e}"))),
        Ok(InvokeOutcome::Reject { code, .. }) if Some(code) == RejectCode::MandateNotFound.contract_code() => Ok(None),
        Ok(InvokeOutcome::Reject { code, reason }) => Err(bad(0, "chain_unavailable", format!("get_mandate rejected ({code}): {reason}"))),
        Err(e) => Err(bad(0, "chain_unavailable", e.to_string())),
    }
}

/// Run every check. `for_settle` makes the nonce check wait (bounded) for
/// earlier transactions of the same sender.
pub async fn verify(st: &FacilitatorState, body: &FacilitatorBody, for_settle: bool) -> Result<Verified, Invalid> {
    let mut checks = vec![];
    if let Some(v) = body.x402_version {
        if v != X402_VERSION {
            return Err(bad(1, "invalid_x402_version", format!("x402Version {v} is not supported (2)")));
        }
    }
    let payload = parse_payload(&body.payment_payload)?;
    if payload.x402_version != X402_VERSION {
        return Err(bad(1, "invalid_x402_version", format!("payload x402Version {} is not 2", payload.x402_version)));
    }
    let (required, resource_url) = select_requirement(&body.payment_requirements)
        .map_err(|r| bad(0, "invalid_payment_requirements", r.detail))?;
    if payload.accepted != required {
        return Err(bad(0, "requirements_mismatch", "paymentPayload.accepted is not the paymentRequirements entry being paid"));
    }
    let req = ExactRequirement::from_value(&required).map_err(|r| bad(0, "invalid_payment_requirements", r.detail))?;
    if req.scheme != SCHEME_EXACT {
        return Err(bad(0, "unsupported_scheme", format!("scheme {:?}", req.scheme)));
    }
    if req.network != st.cfg.network {
        return Err(bad(0, "invalid_network", format!("{} is not {}", req.network, st.cfg.network)));
    }

    // 1. version 1, strict deserialization.
    let tx = payload
        .payload
        .signed_transaction
        .parse()
        .map_err(|r| bad(1, "invalid_transaction", r.reason()))?;
    checks.push("1_version_v1");

    // 2. sender.
    let sender = tx.sender();
    if sender == st.sponsor.address {
        return Err(bad(2, "invalid_sender", "the sponsor cannot be the sender"));
    }
    if !st.rate_ok(&sender) {
        return Err(bad(0, "rate_limited", format!("too many requests for {}", fmt_account(&sender))));
    }
    checks.push("2_sender");

    // 3. sponsor == extra.feePayer == us.
    let fee_payer = req
        .extra
        .fee_payer
        .as_deref()
        .ok_or_else(|| bad(3, "sponsor_mismatch", "requirements carry no extra.feePayer"))?;
    let fee_payer = parse_account(fee_payer).map_err(|e| bad(3, "sponsor_mismatch", format!("feePayer: {e}")))?;
    if fee_payer != st.sponsor.address {
        return Err(bad(3, "sponsor_mismatch", format!("extra.feePayer {} is not this facilitator ({})", fmt_account(&fee_payer), fmt_account(&st.sponsor.address))));
    }
    if tx.sponsor() != Some(fee_payer) {
        return Err(bad(3, "sponsor_mismatch", format!("header.sponsor {:?} != extra.feePayer", tx.sponsor().map(|a| fmt_account(&a)))));
    }
    if tx.sponsor_sigs.as_ref().is_some_and(|s| !s.signatures.is_empty()) {
        return Err(bad(3, "sponsor_mismatch", "the transaction already carries sponsor signatures"));
    }
    checks.push("3_sponsor_is_fee_payer");

    // 6 + 9. TokenUpdate with exactly one transfer.
    let transfer = tx.inspect().map_err(|r| match r.code {
        RejectCode::ForbiddenTxType => bad(9, "invalid_transaction_type", r.detail),
        _ => bad(1, "invalid_transaction", r.detail),
    })?;
    if transfer.token_id != req.asset {
        return Err(bad(6, "asset_mismatch", format!("token {} != asset {}", transfer.token_id, req.asset)));
    }
    checks.push("6_token_update_asset");

    // 4. recipient.
    let pay_to = parse_account(&req.pay_to).map_err(|e| bad(4, "recipient_mismatch", format!("payTo: {e}")))?;
    if transfer.recipient != pay_to {
        return Err(bad(4, "recipient_mismatch", format!("recipient {} != payTo {}", fmt_account(&transfer.recipient), req.pay_to)));
    }
    checks.push("4_recipient_is_pay_to");

    // 5. amount (strict).
    let amount = req.amount_u64().map_err(|r| bad(5, "amount_mismatch", r.detail))?;
    if transfer.amount != amount {
        return Err(bad(5, "amount_mismatch", format!("amount {} != required {amount}", transfer.amount)));
    }
    if req.asset == st.cfg.plt_token_id && transfer.decimals != st.cfg.plt_decimals {
        return Err(bad(5, "amount_mismatch", format!("decimals {} != {}", transfer.decimals, st.cfg.plt_decimals)));
    }
    checks.push("5_exact_amount");

    // 7. expiry window.
    let now_s = st.now_ms() / 1000;
    let expiry = tx.expiry_secs();
    let max_timeout = req.max_timeout_seconds.min(st.settings.max_timeout_secs).max(1);
    if expiry <= now_s {
        return Err(bad(7, "transaction_expired", format!("expiry {expiry} <= now {now_s}")));
    }
    if expiry > now_s + max_timeout + st.settings.clock_skew_secs {
        return Err(bad(7, "expiry_too_far", format!("expiry {expiry} > now + {max_timeout}s")));
    }
    checks.push("7_expiry_window");

    // 9. sponsor nowhere else; energy bounded.
    if transfer.recipient == st.sponsor.address {
        return Err(bad(9, "sponsor_in_transaction", "the sponsor is the recipient"));
    }
    if tx.energy() > st.settings.max_energy {
        return Err(bad(9, "energy_too_high", format!("energy {} > sponsor cap {}", tx.energy(), st.settings.max_energy)));
    }
    checks.push("9_single_transfer_sponsor_isolated");

    // 8. signatures against the on-chain access structure.
    let account = st.ledger.account(&sender).await.map_err(|e| match e {
        LedgerError::NotFound(_) => bad(2, "invalid_sender", format!("account {} does not exist", fmt_account(&sender))),
        e => bad(0, "chain_unavailable", e.to_string()),
    })?;
    let report = check_signatures(&account.access, &tx.sign_hash(), &tx.sender_sigs);
    if !report.invalid.is_empty() {
        return Err(bad(8, "invalid_signature", format!("signatures at {:?} do not verify against the sender's keys", report.invalid)));
    }
    if !report.threshold_met {
        return Err(bad(
            8,
            "insufficient_signatures",
            format!(
                "{} valid signature(s) {:?}; the account requires {}",
                report.valid.len(),
                report.valid,
                account.access.required_signatures()
            ),
        ));
    }
    let provided: usize = tx.sender_sigs.signatures.values().map(|m| m.len()).sum();
    if let Some(n) = tx.declared_num_signatures {
        if n as usize != provided {
            return Err(bad(8, "invalid_signature", format!("numSignatures {n} != {provided} signatures present")));
        }
    }
    checks.push("8_threshold_signatures");

    // Sponsor protection: balance and nonce.
    let balance = account.token_balance(&transfer.token_id).unwrap_or(0);
    if balance < amount {
        return Err(bad(0, "insufficient_funds", format!("{} holds {balance} {}, needs {amount}", fmt_account(&sender), transfer.token_id)));
    }
    let mut next = account.next_nonce;
    if for_settle && tx.nonce() > next && tx.nonce() - next <= 8 {
        let deadline = st.now_ms() + st.settings.nonce_wait_secs * 1000;
        let wall = std::time::Instant::now();
        while tx.nonce() > next && wall.elapsed() < Duration::from_secs(st.settings.nonce_wait_secs) && st.now_ms() <= deadline {
            tokio::time::sleep(Duration::from_millis(500)).await;
            next = st.ledger.next_nonce(&sender).await.unwrap_or(next);
        }
    }
    if tx.nonce() != next {
        return Err(bad(0, "nonce_mismatch", format!("nonce {} != next nonce {next}", tx.nonce())));
    }
    checks.push("balance_and_nonce");

    // Cordon binding.
    let ext = req.mandate_ext().cloned();
    let proof = payload.payload.cordon_proof.clone();
    let mut decision = None;
    let mut mandate_id = None;
    let mut challenge_hex = None;
    if ext.is_some() || proof.is_some() {
        let proof = proof.ok_or_else(|| bad(0, "mandate_proof_missing", "the merchant requires a cordonMandate payment; cordonProof is missing"))?;
        let memo = ParsedTx::cordon_memo(&transfer).map_err(|r| bad(0, "memo_mismatch", r.detail))?;
        let rh = req_hash(&required);
        if memo.req_hash != rh {
            return Err(bad(0, "memo_mismatch", "memo reqHash is not SHA-256 of the accepted requirements"));
        }
        if memo.mandate_id != proof.mandate_id {
            return Err(bad(0, "memo_mismatch", format!("memo mandateId {} != cordonProof.mandateId {}", memo.mandate_id, proof.mandate_id)));
        }
        // The payer chooses the decision id (docs/WIRE.md); the proof repeats the memo's.
        let did = memo.decision_id;
        if !proof.decision_id.trim().eq_ignore_ascii_case(&hex::encode(did)) {
            return Err(bad(0, "memo_mismatch", "cordonProof.decisionId is not the memo's decisionId"));
        }
        let holder: Hash32 = hex::decode(proof.cis4_holder_key.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| bad(0, "mandate_proof_invalid", "cis4HolderKey must be 32 bytes of hex"))?;
        if let Some(c) = st.mandate_contract {
            let view = get_mandate(st, c, proof.mandate_id)
                .await?
                .ok_or_else(|| bad(0, "mandate_proof_invalid", format!("mandate {} does not exist", proof.mandate_id)))?;
            if view.node.lock_account != sender {
                return Err(bad(0, "mandate_proof_invalid", "the sender is not the mandate's Lock Account"));
            }
            if view.effective_revoked {
                return Err(bad(0, "mandate_revoked", format!("mandate {} (or an ancestor) is revoked", proof.mandate_id)));
            }
            if view.node.cis4_holder_key.0 != holder {
                return Err(bad(0, "mandate_proof_invalid", "cis4HolderKey is not the mandate's holder key"));
            }
        }
        if let Some(ext) = ext.as_ref().filter(|e| !e.required_statements.is_empty()) {
            let zk = proof
                .zk_presentation
                .as_ref()
                .ok_or_else(|| bad(0, "zk_presentation_required", "the merchant requires statements; zkPresentation is missing"))?;
            let registry = st.cis4.ok_or_else(|| bad(0, "chain_unavailable", "no CIS-4 registry configured"))?;
            // The origin of the merchant's registered Agent Card (docs/WIRE.md),
            // as the Guardian computes it; else the resource's.
            let card_origin = match ext.merchant_token_id.or_else(|| {
                ext.merchant_badge
                    .as_deref()
                    .and_then(|b| cordon_core::badge::TokenAddress::parse(b).ok())
                    .map(|a| a.token_id)
            }) {
                Some(token) => {
                    use cordon_core::badge::AgentRegistry as _;
                    cordon_core::badge::LedgerAgentRegistry { ledger: st.ledger.clone() }
                        .agent_of(st.cfg.cis8004, token)
                        .await
                        .ok()
                        .flatten()
                        .and_then(|a| a.agent_uri)
                        .map(|u| cordon_core::hashing::url_origin(&u))
                }
                None => None,
            };
            let origin = card_origin
                .or_else(|| req.merchant_origin(resource_url.as_deref()))
                .ok_or_else(|| bad(0, "zk_presentation_invalid", "merchant origin unknown"))?;
            let nonce = ext.challenge_nonce.clone().unwrap_or_default();
            let challenge = zk_challenge(&origin, &req.pay_to, &req.amount, &req.asset, &nonce);
            let ch_hex = hex::encode(challenge);
            if let Some(prev) = st.challenges.lock().expect("challenges").get(&ch_hex) {
                if *prev != hex::encode(tx.tx_hash()) {
                    return Err(bad(0, "challenge_replayed", format!("the presentation's challenge was already used by {prev}")));
                }
            }
            let status = cis4::credential_status(st.ledger.as_ref(), registry, holder)
                .await
                .map_err(|r| bad(0, "credential_invalid", r.reason()))?;
            cis4::require_active(status).map_err(|r| bad(0, "credential_invalid", r.reason()))?;
            let issuer = st.issuer_key(registry).await?;
            let global = st.global().await?;
            presentation::verify(global, zk, &challenge, registry, issuer, Some(holder), &ext.required_statements)
                .map_err(|r| bad(0, "zk_presentation_invalid", r.reason()))?;
            challenge_hex = Some(ch_hex);
            checks.push("cis4_zk_presentation");
        }
        decision = Some(hex::encode(did));
        mandate_id = Some(proof.mandate_id);
        checks.push("cordon_binding");
    }

    Ok(Verified {
        payer: sender,
        amount,
        pay_to,
        token_id: transfer.token_id,
        decision_id: decision,
        mandate_id,
        challenge: challenge_hex,
        checks,
        tx,
    })
}

fn invalid_json(i: &Invalid, payer: Option<String>) -> Value {
    json!({
        "isValid": false,
        "invalidReason": i.reason,
        "invalidMessage": i.detail,
        "rule": i.rule,
        "payer": payer,
    })
}

fn payer_hint(body: &FacilitatorBody) -> Option<String> {
    parse_payload(&body.payment_payload)
        .ok()
        .and_then(|p| p.payload.signed_transaction.parse().ok())
        .map(|t| fmt_account(&t.sender()))
}

pub async fn verify_json(st: &FacilitatorState, body: &FacilitatorBody) -> Value {
    match verify(st, body, false).await {
        Ok(v) => json!({
            "isValid": true,
            "payer": fmt_account(&v.payer),
            "checks": v.checks,
            "decisionId": v.decision_id,
            "mandateId": v.mandate_id,
        }),
        Err(i) => {
            tracing::info!(rule = i.rule, "verify: {} — {}", i.reason, i.detail);
            invalid_json(&i, payer_hint(body))
        }
    }
}

// ---------------------------------------------------------------------------
// Settlement
// ---------------------------------------------------------------------------

fn settle_fail(st: &FacilitatorState, payer: Option<String>, reason: &str, detail: &str, tx: Option<String>) -> Value {
    json!({
        "success": false,
        "errorReason": reason,
        "errorMessage": detail,
        "transaction": tx,
        "network": st.cfg.network,
        "payer": payer,
    })
}

pub async fn settle_json(st: &FacilitatorState, body: &FacilitatorBody) -> Value {
    // Idempotency: the same signed transaction settles once.
    let pre = parse_payload(&body.payment_payload)
        .ok()
        .and_then(|p| p.payload.signed_transaction.parse().ok());
    let Some(pre) = pre else {
        let i = verify(st, body, false).await.err().unwrap_or_else(|| bad(1, "invalid_transaction", "cannot parse"));
        return settle_fail(st, None, i.reason, &i.detail, None);
    };
    let tx_hex = hex::encode(pre.tx_hash());
    if let Some(v) = st.settled.lock().expect("settled").get(&tx_hex) {
        return v.clone();
    }
    let lock = st.sender_lock(&pre.sender());
    let _g = lock.lock().await;
    if let Some(v) = st.settled.lock().expect("settled").get(&tx_hex) {
        return v.clone();
    }
    let v = match verify(st, body, true).await {
        Ok(v) => v,
        Err(i) => {
            tracing::info!(rule = i.rule, "settle refused: {} — {}", i.reason, i.detail);
            return settle_fail(st, Some(fmt_account(&pre.sender())), i.reason, &i.detail, None);
        }
    };
    let payer = fmt_account(&v.payer);
    let mut tx = v.tx.clone();
    let keys: Vec<_> = st.sponsor.keys.iter().collect();
    tx.sign_sponsor(&keys);
    let hash = match st.ledger.submit(&tx.to_block_item()).await {
        Ok(h) => h,
        Err(LedgerError::Rejected(e)) => return settle_fail(st, Some(payer), "node_rejected", &e, Some(tx_hex)),
        Err(e) => return settle_fail(st, Some(payer), "chain_unavailable", &e.to_string(), Some(tx_hex)),
    };
    let hash_hex = hex::encode(hash);
    // From here the payment may land: keep the challenge consumed.
    if let Some(c) = &v.challenge {
        st.challenges.lock().expect("challenges").insert(c.clone(), hash_hex.clone());
    }
    let out = match st.ledger.wait_finalized(&hash, Duration::from_secs(st.settings.finality_timeout_secs)).await {
        Ok(o) => o,
        Err(e) => {
            return settle_fail(st, Some(payer), "finalization_timeout", &e.to_string(), Some(hash_hex));
        }
    };
    let resp = settled_response(st, &v, &out, &payer);
    {
        // Keyed by the client's transaction (pre-sponsor) and the final hash.
        let mut m = st.settled.lock().expect("settled");
        m.insert(tx_hex.clone(), resp.clone());
        m.insert(hash_hex.clone(), resp.clone());
    }
    notify(st, &v, &out);
    resp
}

fn settled_response(st: &FacilitatorState, v: &Verified, out: &TxOutcome, payer: &str) -> Value {
    let mut r = json!({
        "success": out.success,
        "transaction": out.tx_hash,
        "network": st.cfg.network,
        "payer": payer,
        "explorerUrl": st.explorer(&out.tx_hash),
        "blockHash": out.block_hash,
        "amount": v.amount.to_string(),
        "asset": v.token_id,
        "payTo": fmt_account(&v.pay_to),
        "decisionId": v.decision_id,
        "mandateId": v.mandate_id,
    });
    if !out.success {
        r["errorReason"] = json!("transaction_failed");
        r["errorMessage"] = json!(out.reject_reason);
    }
    r
}

/// Asynchronously trigger `record_draw` on the Guardian.
fn notify(st: &FacilitatorState, v: &Verified, out: &TxOutcome) {
    let (Some(n), Some(decision)) = (st.notifier.clone(), v.decision_id.clone()) else { return };
    let body = json!({
        "decisionId": decision,
        "txHash": out.tx_hash,
        "success": out.success,
        "error": out.reject_reason,
        "mandateId": v.mandate_id,
    });
    tokio::spawn(async move {
        match n.settled(body).await {
            Ok(_) => tracing::info!("guardian booked decision {decision}"),
            Err(e) => tracing::error!("guardian settlement callback for {decision} failed: {e:#}"),
        }
    });
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

type S = State<Arc<FacilitatorState>>;

pub fn router(st: Arc<FacilitatorState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/supported", get(supported))
        .route("/verify", post(verify_handler))
        .route("/settle", post(settle_handler))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(st)
}

async fn health(State(st): S) -> Json<Value> {
    let bal = st
        .ledger
        .account(&st.sponsor.address)
        .await
        .ok()
        .map(|a| a.ccd_micro.to_string());
    Json(json!({
        "ok": true,
        "service": "cordon-facilitator",
        "network": st.cfg.network,
        "ledger": st.ledger.kind(),
        "sponsorAddress": fmt_account(&st.sponsor.address),
        "sponsorCcdBalance": bal,
        "cordonMandate": st.mandate_contract.map(|c| fmt_contract(&c)),
        "cis4": st.cis4.map(|c| fmt_contract(&c)),
    }))
}

pub fn supported_json(st: &FacilitatorState) -> Value {
    json!({
        "kinds": [{
            "x402Version": X402_VERSION,
            "scheme": SCHEME_EXACT,
            "network": st.cfg.network,
            "extra": {
                "feePayer": fmt_account(&st.sponsor.address),
                "extensions": [cordon_core::x402::EXTENSION_NAME],
            }
        }]
    })
}

async fn supported(State(st): S) -> Json<Value> {
    Json(supported_json(&st))
}

fn parse_body(raw: &[u8]) -> Result<FacilitatorBody, Response> {
    serde_json::from_slice(raw).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "isValid": false, "success": false, "invalidReason": "invalid_request", "errorReason": "invalid_request", "invalidMessage": e.to_string() })),
        )
            .into_response()
    })
}

async fn verify_handler(State(st): S, raw: axum::body::Bytes) -> Response {
    match parse_body(&raw) {
        Ok(b) => Json(verify_json(&st, &b).await).into_response(),
        Err(r) => r,
    }
}

async fn settle_handler(State(st): S, raw: axum::body::Bytes) -> Response {
    match parse_body(&raw) {
        Ok(b) => Json(settle_json(&st, &b).await).into_response(),
        Err(r) => r,
    }
}

/// Port from `FACILITATOR_PORT`, else 4002.
pub fn port_from_env() -> u16 {
    std::env::var("FACILITATOR_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

pub async fn serve(st: Arc<FacilitatorState>, addr: SocketAddr) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(
        "cordon-facilitator listening on http://{addr} (sponsor {}, {} ledger)",
        fmt_account(&st.sponsor.address),
        st.ledger.kind()
    );
    axum::serve(listener, router(st)).await?;
    Ok(())
}
