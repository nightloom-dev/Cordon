//! Shared Guardian state: ledger, keys, contracts, DB, SSE bus.

use crate::chain_ops::MandateClient;
use crate::db::Db;
use crate::demo::DemoWorld;
use crate::error::ApiError;
use crate::events::EventBus;
use anyhow::{Context, Result};
use cordon_core::address::{fmt_account, fmt_contract};
use cordon_core::badge::{AgentRegistry, BadgeVerifier, CardFetcher, HttpCardFetcher, LedgerAgentRegistry};
use cordon_core::base::contracts_common::{AccountAddress, ContractAddress};
use cordon_core::base::id::{constants::ArCurve, types::GlobalContext};
use cordon_core::chain::{connect_grpc, AccountSigner, LedgerError, SharedLedger, TxOutcome, TxSender};
use cordon_core::config::Config;
use cordon_core::tx::IndexedKey;
use cordon_zk::credential::Issuer;
use cordon_zk::va::VaPolicy;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct Contracts {
    pub mandate: ContractAddress,
    pub cis4: ContractAddress,
    pub cis8004: ContractAddress,
    pub cis8: ContractAddress,
}

/// Tunables (env `GUARDIAN_*`).
#[derive(Debug, Clone)]
pub struct Settings {
    /// Upper bound of `header.expiry - now` the Guardian co-signs.
    pub max_expiry_secs: u64,
    /// Clock skew tolerated on the expiry bound.
    pub clock_skew_secs: u64,
    /// TTL of consents the Guardian parks with `request_consent`.
    pub consent_ttl_ms: u64,
    /// How long a reservation outlives its transaction's expiry.
    pub reservation_grace_ms: u64,
    /// Allow `POST /api/va/session/:id/demo-attest`.
    pub allow_demo_attest: bool,
    /// Periodic audit anchoring (0 = only on demand).
    pub anchor_interval_secs: u64,
    /// Serve `leakedKeyDemo` (the published `k2`) in mandate views.
    pub expose_demo_keys: bool,
    /// Public base URL of this Guardian.
    pub public_url: String,
    /// Identity providers accepted by V&A.
    pub va_identity_providers: Vec<u32>,
    /// Demo sessions (`GUARDIAN_DEMO_SESSIONS`), when they are on.
    pub demo_sessions: Option<DemoSessions>,
}

/// A visitor without a wallet gets a sub-mandate of `parent` to try (`session.rs`).
#[derive(Debug, Clone, Copy)]
pub struct DemoSessions {
    /// The mandate the sessions hang under (`DEMO_MANDATE_ID`). The Guardian's
    /// account has to be its root principal: it signs for the visitor.
    pub parent: u64,
    /// A session's budget in atomic units (`GUARDIAN_DEMO_SESSION_CAP`). Its
    /// other limits keep the ratios of the 3-minute demo.
    pub cap: u64,
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn env_bool(name: &str) -> Option<bool> {
    std::env::var(name)
        .ok()
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

impl Settings {
    pub fn from_env(cfg: &Config) -> Self {
        let memory = cfg.ledger == cordon_core::config::LedgerKind::Memory;
        let expose_demo_keys = env_bool("GUARDIAN_EXPOSE_DEMO_KEYS").unwrap_or(memory || cfg.is_testnet());
        Settings {
            // A session's agent signs in the visitor's browser with the published `k2`.
            demo_sessions: env_bool("GUARDIAN_DEMO_SESSIONS")
                .filter(|on| *on && expose_demo_keys)
                .map(|_| DemoSessions {
                    parent: env_u64("DEMO_MANDATE_ID", 1),
                    cap: env_u64("GUARDIAN_DEMO_SESSION_CAP", 500_000),
                }),
            max_expiry_secs: env_u64("GUARDIAN_MAX_EXPIRY_SECS", 60),
            clock_skew_secs: env_u64("GUARDIAN_CLOCK_SKEW_SECS", 5),
            consent_ttl_ms: env_u64("GUARDIAN_CONSENT_TTL_SECS", 900) * 1000,
            reservation_grace_ms: env_u64("GUARDIAN_RESERVATION_GRACE_SECS", 120) * 1000,
            allow_demo_attest: env_bool("GUARDIAN_ALLOW_DEMO_ATTEST").unwrap_or(memory),
            anchor_interval_secs: env_u64("GUARDIAN_ANCHOR_INTERVAL_SECS", if memory { 0 } else { 300 }),
            expose_demo_keys,
            public_url: std::env::var("GUARDIAN_PUBLIC_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| cfg.guardian_url.clone())
                .trim_end_matches('/')
                .to_string(),
            va_identity_providers: std::env::var("GUARDIAN_VA_IDPS")
                .ok()
                .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect::<Vec<u32>>())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| vec![0, 1, 2, 3, 4]),
        }
    }
}

/// Everything needed to assemble an [`AppState`].
pub struct GuardianParts {
    pub cfg: Config,
    pub ledger: SharedLedger,
    pub world: Option<Arc<DemoWorld>>,
    pub db: Db,
    pub guardian_signer: AccountSigner,
    pub issuer_key: ed25519_dalek::SigningKey,
    pub contracts: Contracts,
    pub registry: Arc<dyn AgentRegistry>,
    pub cards: Arc<dyn CardFetcher>,
    pub settings: Settings,
}

pub struct AppState {
    pub cfg: Config,
    pub ledger: SharedLedger,
    /// The simulated world (memory ledger only).
    pub world: Option<Arc<DemoWorld>>,
    pub db: Db,
    /// Sends Guardian-account transactions (`record_draw`, anchors, CIS-4).
    pub guardian: TxSender,
    /// The co-signing key: the Guardian key at index 3 of every Lock Account.
    pub k3: IndexedKey,
    pub issuer: Issuer,
    pub contracts: Contracts,
    pub mandates: MandateClient,
    pub sponsor: Option<AccountAddress>,
    pub badge: BadgeVerifier,
    pub events: EventBus,
    pub va_policy: VaPolicy,
    pub settings: Settings,
    lock_mutexes: std::sync::Mutex<HashMap<AccountAddress, Arc<tokio::sync::Mutex<()>>>>,
    pub anchor_lock: tokio::sync::Mutex<()>,
    global: tokio::sync::OnceCell<GlobalContext<ArCurve>>,
    issuer_key_onchain: tokio::sync::OnceCell<[u8; 32]>,
}

impl AppState {
    pub fn new(p: GuardianParts) -> Arc<Self> {
        let guardian_key = p
            .guardian_signer
            .keys
            .first()
            .expect("guardian signer has a key")
            .signing
            .clone();
        let k3 = IndexedKey::new(0, 3, guardian_key);
        let issuer = Issuer {
            key: p.issuer_key,
            registry: p.contracts.cis4,
            network: cordon_zk::web3id_network(&p.cfg.network),
            schema_url: format!("{}/schemas/cordon-delegation-v1.json", p.settings.public_url),
        };
        let va_policy = VaPolicy {
            network: cordon_zk::web3id_network(&p.cfg.network),
            identity_providers: p.settings.va_identity_providers.clone(),
            resource_id: p.settings.public_url.clone(),
        };
        let badge = BadgeVerifier {
            trusted_registry: p.contracts.cis8004,
            registry: p.registry,
            cards: p.cards,
        };
        Arc::new(AppState {
            sponsor: p.cfg.sponsor_account,
            mandates: MandateClient::new(p.ledger.clone(), p.contracts.mandate),
            guardian: TxSender::new(p.ledger.clone(), p.guardian_signer),
            cfg: p.cfg,
            ledger: p.ledger,
            world: p.world,
            db: p.db,
            k3,
            issuer,
            contracts: p.contracts,
            badge,
            events: EventBus::new(),
            va_policy,
            settings: p.settings,
            lock_mutexes: Default::default(),
            anchor_lock: tokio::sync::Mutex::new(()),
            global: tokio::sync::OnceCell::new(),
            issuer_key_onchain: tokio::sync::OnceCell::new(),
        })
    }

    /// Production wiring: live node over gRPC, keys from wallet exports.
    pub async fn from_config(cfg: Config) -> Result<Arc<Self>> {
        let ledger = connect_grpc(&cfg.grpc_endpoint)
            .await
            .with_context(|| format!("connecting to {}", cfg.grpc_endpoint))?;
        let key_path = cfg
            .guardian_key_path
            .clone()
            .context("GUARDIAN_KEY_PATH is not set")?;
        let guardian_signer = AccountSigner::from_export_file(&key_path)
            .with_context(|| format!("reading guardian key {}", key_path.display()))?;
        if let Some(a) = cfg.guardian_account {
            anyhow::ensure!(
                a == guardian_signer.address,
                "GUARDIAN_ACCOUNT {} does not match the key file account {}",
                a,
                guardian_signer.address
            );
        }
        let issuer_key = match &cfg.cis4_issuer_key_path {
            Some(p) if p.exists() => AccountSigner::from_export_file(p)
                .with_context(|| format!("reading issuer key {}", p.display()))?
                .keys
                .first()
                .context("issuer key file has no keys")?
                .signing
                .clone(),
            _ => guardian_signer.keys[0].signing.clone(),
        };
        let contracts = Contracts {
            mandate: cfg.require_mandate_contract()?,
            cis4: cfg.require_cis4_contract()?,
            cis8004: cfg.cis8004,
            cis8: cfg.cis8,
        };
        let registry: Arc<dyn AgentRegistry> = Arc::new(LedgerAgentRegistry { ledger: ledger.clone() });
        let cards: Arc<dyn CardFetcher> = Arc::new(HttpCardFetcher::new());
        let db = Db::open(&cfg.guardian_db)?;
        let settings = Settings::from_env(&cfg);
        let state = AppState::new(GuardianParts {
            cfg,
            ledger,
            world: None,
            db,
            guardian_signer,
            issuer_key,
            contracts,
            registry,
            cards,
            settings,
        });
        match state.mandates.view_config().await {
            Ok(c) if c.guardian_account != state.guardian.address() => tracing::warn!(
                "cordon_mandate guardian_account is {}, but this Guardian signs as {}: record_draw and anchoring will be refused",
                c.guardian_account,
                state.guardian.address()
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("cannot read cordon_mandate view_config: {e}"),
        }
        Ok(state)
    }

    /// Offline wiring on a simulated world.
    pub fn from_world(world: Arc<DemoWorld>, db: Db) -> Arc<Self> {
        let settings = Settings::from_env(&world.cfg);
        let mut parts = world.guardian_parts(db, settings);
        parts.world = Some(world);
        Self::new(parts)
    }

    pub fn now_ms(&self) -> u64 {
        self.ledger.now_ms()
    }

    pub fn is_memory(&self) -> bool {
        self.world.is_some() || self.ledger.kind() == "memory"
    }

    pub fn guardian_pubkey(&self) -> [u8; 32] {
        self.k3.public()
    }

    pub async fn global(&self) -> Result<&GlobalContext<ArCurve>, ApiError> {
        self.global
            .get_or_try_init(|| async { self.ledger.global_context().await })
            .await
            .map_err(ApiError::from)
    }

    /// The issuer key registered in the CIS-4 contract (falls back to the
    /// local issuer key when the view is unavailable).
    pub async fn issuer_key(&self) -> [u8; 32] {
        let local = self.issuer.public_key();
        match self
            .issuer_key_onchain
            .get_or_try_init(|| async {
                cordon_zk::cis4::issuer_key(self.ledger.as_ref(), self.contracts.cis4).await
            })
            .await
        {
            Ok(k) => {
                if *k != local {
                    tracing::warn!("CIS-4 issuer key on chain differs from the local issuer key");
                }
                *k
            }
            Err(e) => {
                tracing::warn!("cannot read CIS-4 issuer key: {e:#}");
                local
            }
        }
    }

    /// Per-Lock-Account mutex (nonce serialization).
    pub fn lock_mutex(&self, account: &AccountAddress) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.lock_mutexes.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(*account).or_default().clone()
    }

    pub fn explorer_tx(&self, tx_hash: &str) -> Option<String> {
        if self.is_memory() {
            None
        } else {
            Some(self.cfg.explorer_tx_url(tx_hash))
        }
    }

    /// A Guardian-signed contract update that must succeed.
    pub async fn guardian_update(
        &self,
        contract: ContractAddress,
        receive_name: &str,
        param: Vec<u8>,
        energy: u64,
    ) -> Result<TxOutcome, LedgerError> {
        self.guardian.update_contract(contract, receive_name, param, energy).await
    }

    /// `register_data` from the Guardian account; fails unless finalized
    /// successfully.
    pub async fn register_data(&self, data: Vec<u8>) -> Result<TxOutcome, ApiError> {
        let out = self.guardian.register_data(data).await?;
        if !out.success {
            return Err(ApiError::internal(format!(
                "register_data {} failed: {}",
                out.tx_hash,
                out.reject_reason.clone().unwrap_or_default()
            )));
        }
        Ok(out)
    }

    pub fn health_json(&self) -> Value {
        json!({
            "ok": true,
            "service": "cordon-guardian",
            "network": self.cfg.network,
            "ledger": self.ledger.kind(),
            "contracts": {
                "cordonMandate": fmt_contract(&self.contracts.mandate),
                "cis4": fmt_contract(&self.contracts.cis4),
                "cis8004": fmt_contract(&self.contracts.cis8004),
                "cis8": fmt_contract(&self.contracts.cis8),
            },
            "sponsorAddress": self.sponsor.map(|a| fmt_account(&a)),
            "guardianAccount": fmt_account(&self.guardian.address()),
            "guardianPubKey": hex::encode(self.guardian_pubkey()),
            "issuerPubKey": hex::encode(self.issuer.public_key()),
            "pltTokenId": self.cfg.plt_token_id,
            "pltDecimals": self.cfg.plt_decimals,
            // The SDK's flag for a backend whose chain is not a real one: on
            // it, the Guardian plays the principal (`/mock/*`, approve, revoke).
            "mock": self.world.is_some(),
            // A visitor may start a demo session: the dashboard needs no wallet for it.
            "demoSessions": self.settings.demo_sessions.is_some(),
        })
    }
}
