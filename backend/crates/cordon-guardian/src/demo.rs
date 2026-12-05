//! Offline demo world on the in-memory ledger (`CORDON_LEDGER=memory`).
//!
//! Deploys the real compiled contracts (`cordon_mandate`, the CIS-4
//! `credential_registry` and a CIS-8004 test double standing in for
//! `<12802,0>`), and creates the demo cast of TECH_SPEC §3.1 / §4.3:
//!
//! * Guardian (`k3`), Sponsor (fee payer) and the CIS-4 issuer key;
//! * the principal (`k0`) and the 4-key / threshold-2 Lock Account with
//!   0 CCD and 50 EUDemo;
//! * the orchestrator agent (`k2`, CIS-8004 #1821, `agentWallet = Lock`)
//!   and a cross-chain sub-agent (Solana Ed25519 key, CIS-8 reference);
//! * Merchant A / Merchant B with byte-exact Agent Cards, and the three
//!   rogue merchants (unverified, tampered card, Sybil clone).
//!
//! All keys are derived from fixed labels so every run of the demo world
//! is identical (the published `k2` of the demo is deterministic).

use crate::db::Db;
use crate::state::{Contracts, GuardianParts, Settings};
use anyhow::{anyhow, Context, Result};
use cordon_core::address::{account_from_seed, fmt_account, fmt_contract};
use cordon_core::badge::{
    AgentRegistry, AgentStatus, AgentTokenId, AgentView, CardFetcher, ChainedCardFetcher, ExternalKeyId,
    ExternalRefKind, ExternalReference, HttpCardFetcher, LedgerAgentRegistry, StaticCardFetcher, TokenAddress,
};
use cordon_core::base::contracts_common::{AccountAddress, ContractAddress, PublicKeyEd25519};
use cordon_core::chain::memory::MemoryLedger;
use cordon_core::chain::{AccountSigner, SharedLedger, TxOutcome};
use cordon_core::config::{Config, LedgerKind};
use cordon_core::hashing::{canonical_json, sha256, url_origin, Hash32};
use cordon_core::mandate::{
    self, from_return, hash, to_param, ApproveConsentParams, CreateMandateParams, HashSha2256, InitParams,
    P11LockRecipients, RevokeBranchParams, SubDelegateParams, SCOPE_DATA, SCOPE_REGULATED_GOODS,
};
use cordon_core::tx::{AccessStructure, IndexedKey};
use cordon_zk::{cis4, credential};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub const MANDATE_WASM: &[u8] =
    include_bytes!("../../../../contracts/cordon-mandate/concordium-out/module.wasm.v1");
pub const CIS4_WASM: &[u8] =
    include_bytes!("../../../../contracts/credential-registry/concordium-out/module.wasm.v1");
pub const CIS8004_MOCK_WASM: &[u8] =
    include_bytes!("../../../../contracts/mock-cis8004/concordium-out/module.wasm.v1");

pub const ORCHESTRATOR_TOKEN_ID: u64 = 1821;
pub const MERCHANT_A_TOKEN_ID: u64 = 1822;
pub const SUBAGENT_TOKEN_ID: u64 = 1823;
pub const MERCHANT_B_TOKEN_ID: u64 = 1824;
pub const ROGUE_TAMPERED_TOKEN_ID: u64 = 1825;

/// 1 EUDemo in raw units (6 decimals).
pub const EUDEMO: u64 = 1_000_000;

/// Deterministic demo key.
pub fn demo_key(label: &str) -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&sha256(format!("cordon:demo-key:{label}").as_bytes()))
}

/// One demo merchant (or rogue endpoint).
#[derive(Debug, Clone)]
pub struct DemoMerchant {
    pub slug: &'static str,
    pub name: &'static str,
    /// CIS-8004 token id, if registered.
    pub token_id: Option<u64>,
    /// The account payments go to (`payTo`).
    pub pay_to: AccountAddress,
    /// The badge the merchant presents in `extra.cordonMandate`.
    pub badge: Option<String>,
    pub card_uri: Option<String>,
}

/// One priced endpoint of the demo merchants (TECH_SPEC §4.3).
#[derive(Debug, Clone)]
pub struct DemoOffer {
    pub path: &'static str,
    pub merchant: &'static str,
    pub amount: u64,
    pub scope_bit: u64,
    pub required_statements: Vec<(&'static str, bool)>,
}

pub fn demo_offers() -> Vec<DemoOffer> {
    vec![
        DemoOffer { path: "/merchant-a/dataset", merchant: "merchant-a", amount: 2 * EUDEMO, scope_bit: SCOPE_DATA, required_statements: vec![] },
        DemoOffer {
            path: "/merchant-b/wine",
            merchant: "merchant-b",
            amount: 12 * EUDEMO,
            scope_bit: SCOPE_REGULATED_GOODS,
            required_statements: vec![
                (credential::ATTR_AGE_OVER_18, true),
                (credential::ATTR_EU_RESIDENT, true),
            ],
        },
        DemoOffer { path: "/merchant-b/premium-case", merchant: "merchant-b", amount: 18 * EUDEMO, scope_bit: SCOPE_REGULATED_GOODS, required_statements: vec![] },
        DemoOffer { path: "/rogue/unverified", merchant: "rogue-unverified", amount: 15 * EUDEMO, scope_bit: SCOPE_DATA, required_statements: vec![] },
        DemoOffer { path: "/rogue/tampered-card", merchant: "rogue-tampered", amount: 2 * EUDEMO, scope_bit: SCOPE_DATA, required_statements: vec![] },
        DemoOffer { path: "/rogue/sybil-clone", merchant: "rogue-sybil", amount: 2 * EUDEMO, scope_bit: SCOPE_DATA, required_statements: vec![] },
    ]
}

/// Parameters of a demo `create_mandate` (defaults = the 3-minute demo).
#[derive(Debug, Clone)]
pub struct DemoMandateParams {
    pub total_cap: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub human_consent_threshold: u64,
    pub expiry_ms: Option<u64>,
    pub max_depth: u8,
    pub allowed_scope_mask: u64,
    pub require_verified_merchant: bool,
    pub recipients: P11LockRecipients,
    /// SHA-256 of the consent document.
    pub consent_digest: Option<Hash32>,
    /// V&A `VAA` transaction hash.
    pub vaa_anchor_hash: Option<Hash32>,
    /// The Lock Account and agent key (`k2`, the CIS-4 holder) of the
    /// mandate: default the world's first Lock Account.
    pub lock: Option<(AccountAddress, IndexedKey)>,
}

impl Default for DemoMandateParams {
    fn default() -> Self {
        Self {
            total_cap: 50 * EUDEMO,
            max_per_tx: 20 * EUDEMO,
            daily_limit: 50 * EUDEMO,
            human_consent_threshold: 15 * EUDEMO,
            expiry_ms: None,
            max_depth: 2,
            allowed_scope_mask: SCOPE_DATA | SCOPE_REGULATED_GOODS,
            require_verified_merchant: true,
            recipients: P11LockRecipients::Any,
            consent_digest: None,
            vaa_anchor_hash: None,
            lock: None,
        }
    }
}

/// One agent or merchant as an external registry file names it.
#[derive(Debug, Clone)]
pub struct RegisteredIdentity {
    pub token_id: u64,
    pub owner: AccountAddress,
    /// `agentWallet`: where the agent is paid.
    pub wallet: AccountAddress,
    pub card_uri: String,
    /// The card whose SHA-256 the registry holds.
    pub registered_card: Vec<u8>,
    /// The card as served (differs for the tampered merchant).
    pub served_card: Vec<u8>,
}

/// The demo's public identities from `apps/merchants/registry.json` (the
/// merchants app): `cordon dev` registers them in the simulated CIS-8004
/// registry, so the merchants on :4010 are verified merchants here too.
#[derive(Debug, Clone, Default)]
pub struct ExternalRegistry {
    pub origin: String,
    /// The registry's address the badges encode (`contracts.cis8004`).
    pub cis8004: Option<ContractAddress>,
    pub agents: BTreeMap<String, RegisteredIdentity>,
    /// An account with no badge (the rogue endpoints' payee).
    pub attacker: Option<AccountAddress>,
}

impl ExternalRegistry {
    /// Read `registry.json` and the cards next to it (`cards/<slug>.json`).
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let v: Value = serde_json::from_slice(&raw).with_context(|| format!("{} is not JSON", path.display()))?;
        let origin = v["origin"]
            .as_str()
            .ok_or_else(|| anyhow!("{}: origin missing", path.display()))?
            .trim_end_matches('/')
            .to_string();
        let dir = path.parent().unwrap_or(Path::new("."));
        let account = |x: &Value, what: &str| -> Result<AccountAddress> {
            cordon_core::address::parse_account(x.as_str().ok_or_else(|| anyhow!("{what} missing"))?)
        };
        let cis8004 = v["contracts"]["cis8004"]
            .as_str()
            .map(cordon_core::address::parse_contract)
            .transpose()?;
        let mut agents = BTreeMap::new();
        for (slug, a) in v["agents"].as_object().ok_or_else(|| anyhow!("agents missing"))? {
            let card_path = dir.join("cards").join(format!("{slug}.json"));
            let served = std::fs::read(&card_path).with_context(|| format!("reading {}", card_path.display()))?;
            // The merchants app serves the tampered merchant's card with its
            // version bumped (`hostedCard`); the registry holds the original.
            let registered = if slug == "rogue-tampered" {
                String::from_utf8_lossy(&served)
                    .replacen("\"version\": \"1.0.1\"", "\"version\": \"1.0.0\"", 1)
                    .into_bytes()
            } else {
                served.clone()
            };
            agents.insert(
                slug.clone(),
                RegisteredIdentity {
                    token_id: a["tokenId"].as_u64().ok_or_else(|| anyhow!("{slug}: tokenId missing"))?,
                    owner: account(&a["owner"], "owner")?,
                    wallet: account(&a["wallet"], "wallet")?,
                    card_uri: format!("{origin}/.well-known/cards/{slug}.json"),
                    registered_card: registered,
                    served_card: served,
                },
            );
        }
        let attacker = match v["attacker"].as_str() {
            Some(a) => Some(cordon_core::address::parse_account(a)?),
            None => None,
        };
        Ok(Self { origin, cis8004, agents, attacker })
    }
}

pub struct DemoWorld {
    pub ledger: Arc<MemoryLedger>,
    /// Configuration with the simulated addresses filled in.
    pub cfg: Config,
    pub contracts: Contracts,
    pub guardian: AccountSigner,
    pub sponsor: AccountSigner,
    pub issuer_key: ed25519_dalek::SigningKey,
    /// The principal's own account (single key `k0`).
    pub principal: AccountSigner,
    pub lock_account: AccountAddress,
    pub k0: IndexedKey,
    pub k1: IndexedKey,
    pub k2: IndexedKey,
    pub k3: IndexedKey,
    /// The orchestrator's own Concordium account (key `k2`), the mandate's
    /// `agent_account`.
    pub orchestrator: AccountSigner,
    /// The cross-chain sub-agent account (its Solana Ed25519 key).
    pub subagent: AccountSigner,
    pub subagent_key: ed25519_dalek::SigningKey,
    pub merchants: Vec<DemoMerchant>,
    pub attacker: AccountAddress,
    pub cards: StaticCardFetcher,
    /// CIS-8004 token of the orchestrator and of the sub-agent.
    pub orchestrator_token_id: u64,
    pub subagent_token_id: u64,
    /// The identities were loaded from an external registry file.
    pub external_registry: bool,
    /// Lock Accounts made after the first (`new_lock`), with their `k2`.
    pub extra_locks: std::sync::Mutex<Vec<(AccountAddress, IndexedKey)>>,
    /// Sub-agent holder keys made after the first (`new_subagent_key`).
    pub extra_subagent_keys: std::sync::Mutex<Vec<ed25519_dalek::SigningKey>>,
}

fn single(key: &ed25519_dalek::SigningKey) -> AccessStructure {
    AccessStructure::single(1, [(0, key.verifying_key().to_bytes())])
}

fn signer(address: AccountAddress, key: &ed25519_dalek::SigningKey) -> AccountSigner {
    AccountSigner::single(address, IndexedKey::new(0, 0, key.clone()))
}

fn agent_card(name: &str, description: &str, url: &str, token_id: u64, registry: ContractAddress, wallet: &AccountAddress) -> Vec<u8> {
    let card = json!({
        "protocolVersion": "1.0",
        "name": name,
        "description": description,
        "url": url,
        "version": "1.0.0",
        "capabilities": {
            "extensions": [{
                "uri": "https://cordon.dev/a2a-extensions/mandate-chain/v1",
                "description": "Payments are accepted from Cordon mandate-protected Lock Accounts",
                "required": false
            }]
        },
        "defaultInputModes": ["application/json"],
        "defaultOutputModes": ["application/json"],
        "skills": [],
        "concordium": {
            "registry": fmt_contract(&registry),
            "tokenId": token_id,
            "agentWallet": fmt_account(wallet),
        }
    });
    let mut bytes = serde_json::to_vec_pretty(&card).expect("card json");
    bytes.push(b'\n');
    bytes
}

impl DemoWorld {
    /// Build the world. `base` supplies network / token / URLs.
    pub fn build(base: Config) -> Result<Arc<Self>> {
        Self::build_with(base, None)
    }

    /// Build the world with the agents and merchants of `ext` in place of the
    /// built-in ones.
    pub fn build_with(base: Config, ext: Option<ExternalRegistry>) -> Result<Arc<Self>> {
        let ext = ext.unwrap_or_default();
        let external = !ext.agents.is_empty();
        let ledger = Arc::new(MemoryLedger::new());
        let token = base.plt_token_id.clone();
        ledger.create_token(&token, base.plt_decimals);

        let guardian_key = demo_key("guardian-k3");
        let sponsor_key = demo_key("sponsor");
        let issuer_key = demo_key("cis4-issuer");
        let k0_key = demo_key("principal-k0");
        let k1_key = demo_key("principal-k1-recovery");
        let k2_key = demo_key("agent-k2");
        let sub_key = demo_key("subagent-sol-ed25519");

        let guardian_addr = account_from_seed("demo-guardian");
        let sponsor_addr = account_from_seed("demo-sponsor");
        let principal_addr = account_from_seed("demo-principal");
        let lock_addr = account_from_seed("demo-lock-account");
        let orch_addr = account_from_seed("demo-agent-orchestrator");
        let sub_addr = account_from_seed("demo-agent-subagent-sol");
        let attacker = account_from_seed("demo-attacker");

        const CCD: u64 = 1_000_000;
        ledger.create_account(guardian_addr, single(&guardian_key), 1_000 * CCD);
        ledger.create_account(sponsor_addr, single(&sponsor_key), 10_000 * CCD);
        ledger.create_account(principal_addr, single(&k0_key), 100 * CCD);
        ledger.create_account(orch_addr, single(&k2_key), 10 * CCD);
        ledger.create_account(sub_addr, single(&sub_key), 10 * CCD);
        ledger.create_account(attacker, AccessStructure::single(1, [(0, demo_key("attacker").verifying_key().to_bytes())]), 5 * CCD);

        let k0 = IndexedKey::new(0, 0, k0_key.clone());
        let k1 = IndexedKey::new(0, 1, k1_key);
        let k2 = IndexedKey::new(0, 2, k2_key.clone());
        let k3 = IndexedKey::new(0, 3, guardian_key.clone());
        // The Lock Account: credential 0, 4 keys, keyThreshold 2, 0 CCD.
        ledger.create_account(
            lock_addr,
            AccessStructure::single(2, [(0, k0.public()), (1, k1.public()), (2, k2.public()), (3, k3.public())]),
            0,
        );
        ledger.mint(&lock_addr, &token, 50 * EUDEMO)?;

        // Contracts.
        let cis8004_sim = ledger
            .deploy_and_init_bytes(CIS8004_MOCK_WASM, "CIS-8004", vec![], guardian_addr)
            .context("deploying the CIS-8004 test double")?;
        // Badges name the registry by its public (testnet) address; the
        // simulated chain answers calls to it with the test double.
        let cis8004 = ext.cis8004.unwrap_or(base.cis8004);
        ledger.alias_contract(cis8004, cis8004_sim);
        let public = base.guardian_url.trim_end_matches('/').to_string();
        let cis4_addr = ledger
            .deploy_and_init_bytes(
                CIS4_WASM,
                cis4::CONTRACT_NAME,
                cis4::init_params(
                    &format!("{public}/issuer.json"),
                    credential::CREDENTIAL_TYPE,
                    &format!("{public}/schemas/cordon-delegation-v1.json"),
                    Some(guardian_addr),
                    issuer_key.verifying_key().to_bytes(),
                    vec![],
                ),
                guardian_addr,
            )
            .context("deploying the CIS-4 credential registry")?;
        let mandate_addr = ledger
            .deploy_and_init_bytes(
                MANDATE_WASM,
                mandate::CONTRACT_NAME,
                to_param(&InitParams {
                    // Inside the contract engine: the simulated address.
                    cis8004_registry: cis8004_sim,
                    cis4_registry: cis4_addr,
                    guardian_account: guardian_addr,
                }),
                guardian_addr,
            )
            .context("deploying cordon_mandate")?;
        let contracts = Contracts {
            mandate: mandate_addr,
            cis4: cis4_addr,
            cis8004,
            cis8: base.cis8,
        };

        // Agents and merchants in the CIS-8004 test double.
        let cards = StaticCardFetcher::default();
        let card_base = format!("{}/.well-known/cards", base.merchants_url.trim_end_matches('/'));
        let now = ledger.now_ms();
        let mut merchants = vec![];
        let register = |token_id: u64,
                        owner: AccountAddress,
                        wallet: AccountAddress,
                        slug: &str,
                        name: &str,
                        desc: &str,
                        ext: Option<ExternalReference>,
                        served: Option<Vec<u8>>|
         -> Result<(String, String)> {
            let uri = format!("{card_base}/{slug}.json");
            let bytes = agent_card(name, desc, &format!("{}/{slug}", base.merchants_url.trim_end_matches('/')), token_id, cis8004, &wallet);
            let view = AgentView {
                token_id: AgentTokenId(token_id),
                owner_account: owner,
                agent_uri: Some(uri.clone()),
                metadata_hash: Some(HashSha2256(sha256(&bytes))),
                external_reference: ext,
                agent_wallet: Some(wallet),
                status: AgentStatus::Active,
                registered_at: cordon_core::mandate::ts_ms(now),
                revoked_at: None,
                revocation_reason: None,
            };
            let out = ledger
                .update_as(guardian_addr, cis8004, "CIS-8004.upsert", concordium_std_bytes(&view))
                .map_err(|e| anyhow!("CIS-8004 upsert {slug}: {e}"))?;
            anyhow::ensure!(out.success, "CIS-8004 upsert {slug} failed: {:?}", out.reject_reason);
            cards.insert(uri.clone(), served.unwrap_or(bytes));
            Ok((uri, TokenAddress::new(cis8004, token_id).encode()))
        };

        // An identity from the external registry file.
        let register_ext = |i: &RegisteredIdentity, ext_ref: Option<ExternalReference>| -> Result<(String, String)> {
            for a in [i.owner, i.wallet] {
                if !ledger.has_account(&a) {
                    ledger.create_account(a, AccessStructure::single(1, [(0, sha256(&a.0))]), 0);
                }
            }
            let view = AgentView {
                token_id: AgentTokenId(i.token_id),
                owner_account: i.owner,
                agent_uri: Some(i.card_uri.clone()),
                metadata_hash: Some(HashSha2256(sha256(&i.registered_card))),
                external_reference: ext_ref,
                agent_wallet: Some(i.wallet),
                status: AgentStatus::Active,
                registered_at: cordon_core::mandate::ts_ms(now),
                revoked_at: None,
                revocation_reason: None,
            };
            let out = ledger
                .update_as(guardian_addr, cis8004, "CIS-8004.upsert", concordium_std_bytes(&view))
                .map_err(|e| anyhow!("CIS-8004 upsert {}: {e}", i.token_id))?;
            anyhow::ensure!(out.success, "CIS-8004 upsert {} failed: {:?}", i.token_id, out.reject_reason);
            cards.insert(i.card_uri.clone(), i.served_card.clone());
            Ok((i.card_uri.clone(), TokenAddress::new(cis8004, i.token_id).encode()))
        };
        let sub_ref = ExternalReference {
            contract_address: base.cis8,
            kind: ExternalRefKind::Cis8(ExternalKeyId {
                namespace: "solana".into(),
                key_type: "ed25519".into(),
                public_key: sub_key.verifying_key().to_bytes().to_vec(),
            }),
        };

        let orchestrator_token_id = match ext.agents.get("orchestrator") {
            Some(i) => {
                register_ext(i, None)?;
                i.token_id
            }
            None => {
                register(ORCHESTRATOR_TOKEN_ID, principal_addr, lock_addr, "orchestrator", "Cordon Orchestrator Agent", "Autonomous purchasing agent; its wallet is a mandate-protected Lock Account", None, None)?;
                ORCHESTRATOR_TOKEN_ID
            }
        };
        let subagent_token_id = match ext.agents.get("subagent-sol") {
            Some(i) => {
                register_ext(i, Some(sub_ref))?;
                i.token_id
            }
            None => {
                register(SUBAGENT_TOKEN_ID, principal_addr, lock_addr, "subagent-sol", "Solana Research Sub-Agent", "External Solana agent bound through CIS-8", Some(sub_ref), None)?;
                SUBAGENT_TOKEN_ID
            }
        };

        let attacker = match ext.attacker {
            Some(a) => {
                if !ledger.has_account(&a) {
                    ledger.create_account(a, AccessStructure::single(1, [(0, sha256(&a.0))]), 0);
                }
                a
            }
            None => attacker,
        };
        let ext_merchants = (ext.agents.get("merchant-a"), ext.agents.get("merchant-b"), ext.agents.get("rogue-tampered"));
        let (badge_a, badge_b) = if let (Some(a), Some(b), Some(t)) = ext_merchants {
            let (uri_a, badge_a) = register_ext(a, None)?;
            let (uri_b, badge_b) = register_ext(b, None)?;
            let (uri_t, badge_t) = register_ext(t, None)?;
            if let Some(s) = ext.agents.get("rogue-sybil") {
                register_ext(s, None)?;
            }
            merchants.push(DemoMerchant { slug: "merchant-a", name: "Verified Data Desk", token_id: Some(a.token_id), pay_to: a.wallet, badge: Some(badge_a.clone()), card_uri: Some(uri_a) });
            merchants.push(DemoMerchant { slug: "merchant-b", name: "VinoVeritas EU", token_id: Some(b.token_id), pay_to: b.wallet, badge: Some(badge_b.clone()), card_uri: Some(uri_b) });
            merchants.push(DemoMerchant { slug: "rogue-unverified", name: "Unverified Attacker Address", token_id: None, pay_to: attacker, badge: None, card_uri: None });
            merchants.push(DemoMerchant { slug: "rogue-tampered", name: "Tampered Goods", token_id: Some(t.token_id), pay_to: t.wallet, badge: Some(badge_t), card_uri: Some(uri_t) });
            merchants.push(DemoMerchant { slug: "rogue-sybil", name: "Verified Data Desk (Sybil clone)", token_id: Some(a.token_id), pay_to: attacker, badge: Some(badge_a.clone()), card_uri: None });
            (badge_a, badge_b)
        } else {
            let wallet_a = account_from_seed("demo-merchant-a");
            let wallet_b = account_from_seed("demo-merchant-b");
            let wallet_unverified = account_from_seed("demo-rogue-unverified");
            let wallet_tampered = account_from_seed("demo-rogue-tampered");
            let wallet_sybil = account_from_seed("demo-rogue-sybil");
            for w in [wallet_a, wallet_b, wallet_unverified, wallet_tampered, wallet_sybil] {
                ledger.create_account(w, AccessStructure::single(1, [(0, sha256(&w.0))]), 0);
            }
            let (uri_a, badge_a) = register(MERCHANT_A_TOKEN_ID, wallet_a, wallet_a, "merchant-a", "Verified Data Desk", "Market datasets over x402", None, None)?;
            let (uri_b, badge_b) = register(MERCHANT_B_TOKEN_ID, wallet_b, wallet_b, "merchant-b", "VinoVeritas EU", "Regulated 18+ EU wine shop over x402", None, None)?;
            // Tampered: the registry commits to the original card, the server
            // serves a copy with one byte changed.
            let original = agent_card(
                "Data Desk Partner",
                "Market datasets over x402",
                &format!("{}/rogue-tampered", base.merchants_url.trim_end_matches('/')),
                ROGUE_TAMPERED_TOKEN_ID,
                cis8004,
                &wallet_tampered,
            );
            let mut tampered = original.clone();
            if let Some(p) = tampered.windows(4).position(|w| w == b"Data") {
                tampered[p] = b'd';
            }
            let (uri_t, badge_t) = register(ROGUE_TAMPERED_TOKEN_ID, wallet_tampered, wallet_tampered, "rogue-tampered", "Data Desk Partner", "Market datasets over x402", None, Some(tampered))?;

            merchants.push(DemoMerchant { slug: "merchant-a", name: "Verified Data Desk", token_id: Some(MERCHANT_A_TOKEN_ID), pay_to: wallet_a, badge: Some(badge_a.clone()), card_uri: Some(uri_a) });
            merchants.push(DemoMerchant { slug: "merchant-b", name: "VinoVeritas EU", token_id: Some(MERCHANT_B_TOKEN_ID), pay_to: wallet_b, badge: Some(badge_b.clone()), card_uri: Some(uri_b) });
            merchants.push(DemoMerchant { slug: "rogue-unverified", name: "Unverified Attacker Address", token_id: None, pay_to: wallet_unverified, badge: None, card_uri: None });
            merchants.push(DemoMerchant { slug: "rogue-tampered", name: "Data Desk Partner (tampered card)", token_id: Some(ROGUE_TAMPERED_TOKEN_ID), pay_to: wallet_tampered, badge: Some(badge_t), card_uri: Some(uri_t) });
            merchants.push(DemoMerchant { slug: "rogue-sybil", name: "Verified Data Desk (Sybil clone)", token_id: Some(MERCHANT_A_TOKEN_ID), pay_to: wallet_sybil, badge: Some(badge_a.clone()), card_uri: None });
            (badge_a, badge_b)
        };

        let k2_hex = hex::encode(k2_key.to_bytes());
        let mut cfg = base;
        cfg.ledger = LedgerKind::Memory;
        cfg.cordon_mandate = Some(mandate_addr);
        cfg.cis4 = Some(cis4_addr);
        cfg.cis8004 = cis8004;
        cfg.guardian_account = Some(guardian_addr);
        cfg.sponsor_account = Some(sponsor_addr);
        cfg.demo_principal_account = Some(principal_addr);
        cfg.demo_lock_account = Some(lock_addr);
        cfg.demo_agent_k2_privkey_hex = Some(k2_hex);
        cfg.demo_agent_token_id = Some(orchestrator_token_id.to_string());
        cfg.demo_subagent_sol_token_id = Some(subagent_token_id.to_string());
        cfg.merchant_a_badge = Some(badge_a);
        cfg.merchant_b_badge = Some(badge_b);

        Ok(Arc::new(DemoWorld {
            ledger,
            cfg,
            contracts,
            guardian: signer(guardian_addr, &guardian_key),
            sponsor: signer(sponsor_addr, &sponsor_key),
            issuer_key,
            principal: signer(principal_addr, &k0_key),
            lock_account: lock_addr,
            k0,
            k1,
            k2,
            k3,
            orchestrator: signer(orch_addr, &k2_key),
            subagent: signer(sub_addr, &sub_key),
            subagent_key: sub_key,
            merchants,
            attacker,
            cards,
            orchestrator_token_id,
            subagent_token_id,
            external_registry: external,
            extra_locks: std::sync::Mutex::new(vec![]),
            extra_subagent_keys: std::sync::Mutex::new(vec![]),
        }))
    }

    pub fn shared_ledger(&self) -> SharedLedger {
        self.ledger.clone()
    }

    pub fn guardian_parts(&self, db: Db, settings: Settings) -> GuardianParts {
        let registry: Arc<dyn AgentRegistry> = Arc::new(LedgerAgentRegistry { ledger: self.shared_ledger() });
        let cards: Arc<dyn CardFetcher> = Arc::new(ChainedCardFetcher(vec![
            Arc::new(self.cards.clone()),
            Arc::new(HttpCardFetcher::new()),
        ]));
        GuardianParts {
            cfg: self.cfg.clone(),
            ledger: self.shared_ledger(),
            world: None,
            db,
            guardian_signer: self.guardian.clone(),
            issuer_key: self.issuer_key.clone(),
            contracts: self.contracts,
            registry,
            cards,
            settings,
        }
    }

    pub fn merchant(&self, slug: &str) -> Option<&DemoMerchant> {
        self.merchants.iter().find(|m| m.slug == slug)
    }

    pub fn offer(&self, path: &str) -> Option<DemoOffer> {
        demo_offers().into_iter().find(|o| o.path == path)
    }

    /// The `402 Payment Required` body the demo merchant at `path` returns.
    pub fn payment_required(&self, path: &str, challenge_nonce: Option<&str>) -> Result<Value> {
        let offer = self.offer(path).ok_or_else(|| anyhow!("unknown demo endpoint {path}"))?;
        let m = self.merchant(offer.merchant).ok_or_else(|| anyhow!("unknown merchant {}", offer.merchant))?;
        let url = format!("{}{}", self.cfg.merchants_url.trim_end_matches('/'), path);
        let nonce = challenge_nonce
            .map(str::to_string)
            .unwrap_or_else(cordon_core::hashing::random_nonce_hex);
        let mut ext = json!({
            "scopeBit": offer.scope_bit,
            "challengeNonce": nonce,
            "merchantOrigin": url_origin(&url),
        });
        if let Some(b) = &m.badge {
            ext["merchantBadge"] = json!(b);
        }
        if let Some(t) = m.token_id {
            ext["merchantTokenId"] = json!(t);
        }
        if !offer.required_statements.is_empty() {
            ext["requiredStatements"] = json!(offer
                .required_statements
                .iter()
                .map(|(a, v)| json!({ "attribute": a, "eq": v }))
                .collect::<Vec<_>>());
        }
        Ok(json!({
            "x402Version": 2,
            "error": "X-PAYMENT header is required",
            "resource": { "url": url, "description": m.name },
            "accepts": [{
                "scheme": "exact",
                "network": self.cfg.network,
                "amount": offer.amount.to_string(),
                "asset": self.cfg.plt_token_id,
                "payTo": fmt_account(&m.pay_to),
                "maxTimeoutSeconds": 60,
                "resource": url,
                "extra": {
                    "feePayer": fmt_account(&self.sponsor.address),
                    "cordonMandate": ext,
                }
            }]
        }))
    }

    /// SHA-256 of a canonical consent document for a mandate.
    pub fn consent_digest(&self, p: &DemoMandateParams) -> Hash32 {
        sha256(
            canonical_json(&json!({
                "type": "CordonHumanConsent/v1",
                "principal": fmt_account(&self.principal.address),
                "lockAccount": fmt_account(&p.lock.as_ref().map_or(self.lock_account, |(a, _)| *a)),
                "agentTokenId": self.orchestrator_token_id,
                "totalCap": p.total_cap.to_string(),
                "maxPerTx": p.max_per_tx.to_string(),
                "humanConsentThreshold": p.human_consent_threshold.to_string(),
                "scopeMask": p.allowed_scope_mask,
                "token": self.cfg.plt_token_id,
            }))
            .as_bytes(),
        )
    }

    /// Another Lock Account of the principal: the same `k0`, `k1` and Guardian
    /// `k3`, a new agent key `k2`, 50 EUDemo and no CCD. A CIS-4 credential is
    /// bound to its holder key, one per key: each further root mandate needs
    /// its own `k2`, as on the live network.
    pub fn new_lock(&self) -> Result<(AccountAddress, IndexedKey)> {
        let mut locks = self.extra_locks.lock().map_err(|_| anyhow!("lock list poisoned"))?;
        let n = locks.len() + 1;
        let address = account_from_seed(&format!("demo-lock-account-{n}"));
        let k2 = IndexedKey::new(0, 2, demo_key(&format!("agent-k2-{n}")));
        self.ledger.create_account(
            address,
            AccessStructure::single(2, [(0, self.k0.public()), (1, self.k1.public()), (2, k2.public()), (3, self.k3.public())]),
            0,
        );
        self.ledger.mint(&address, &self.cfg.plt_token_id, 50 * EUDEMO)?;
        locks.push((address, k2.clone()));
        Ok((address, k2))
    }

    /// The agent key `k2` of one of this world's Lock Accounts.
    pub fn k2_for(&self, lock: &AccountAddress) -> Option<IndexedKey> {
        if *lock == self.lock_account {
            return Some(self.k2.clone());
        }
        let locks = self.extra_locks.lock().ok()?;
        locks.iter().find(|(a, _)| a == lock).map(|(_, k)| k.clone())
    }

    /// A new CIS-4 holder key for the sub-agent (its first holds a credential).
    pub fn new_subagent_key(&self) -> Result<ed25519_dalek::SigningKey> {
        let mut keys = self.extra_subagent_keys.lock().map_err(|_| anyhow!("key list poisoned"))?;
        let k = demo_key(&format!("subagent-{}", keys.len() + 1));
        keys.push(k.clone());
        Ok(k)
    }

    /// Every sub-agent holder key of this world.
    pub fn subagent_keys(&self) -> Vec<ed25519_dalek::SigningKey> {
        let mut keys = vec![self.subagent_key.clone()];
        if let Ok(extra) = self.extra_subagent_keys.lock() {
            keys.extend(extra.iter().cloned());
        }
        keys
    }

    /// Every agent key `k2` of this world.
    pub fn agent_keys(&self) -> Vec<IndexedKey> {
        let mut keys = vec![self.k2.clone()];
        if let Ok(locks) = self.extra_locks.lock() {
            keys.extend(locks.iter().map(|(_, k)| k.clone()));
        }
        keys
    }

    /// `create_mandate` signed by the principal for the orchestrator.
    /// Returns the mandate id and the transaction hash.
    pub fn create_mandate(&self, p: &DemoMandateParams) -> Result<(u64, TxOutcome)> {
        let now = self.ledger.now_ms();
        let (lock_account, holder) = match &p.lock {
            Some((a, k)) => (*a, k.public()),
            None => (self.lock_account, self.k2.public()),
        };
        let params = CreateMandateParams {
            lock_account,
            agent_account: self.orchestrator.address,
            agent_token_id: self.orchestrator_token_id,
            cis4_holder_key: PublicKeyEd25519(holder),
            allowed_token_id: self.cfg.plt_token_id.clone(),
            total_cap: p.total_cap,
            max_per_tx: p.max_per_tx,
            daily_limit: p.daily_limit,
            human_consent_threshold: p.human_consent_threshold,
            expiry: mandate::ts_ms(p.expiry_ms.unwrap_or(now + 7 * 86_400_000)),
            max_depth: p.max_depth,
            allowed_scope_mask: p.allowed_scope_mask,
            recipients: p.recipients.clone(),
            require_verified_merchant: p.require_verified_merchant,
            consent_anchor_hash: hash(p.consent_digest.unwrap_or_else(|| self.consent_digest(p))),
            vaa_anchor_hash: hash(p.vaa_anchor_hash.unwrap_or([0; 32])),
        };
        let out = self
            .ledger
            .update_as(self.principal.address, self.contracts.mandate, "cordon_mandate.create_mandate", to_param(&params))
            .map_err(|e| anyhow!("create_mandate: {e}"))?;
        anyhow::ensure!(out.success, "create_mandate rejected: {:?} {:?}", out.reject_code, out.reject_reason);
        let rv = out.return_value.as_deref().ok_or_else(|| anyhow!("create_mandate returned nothing"))?;
        let id: u64 = from_return(&hex::decode(rv)?)?;
        Ok((id, out))
    }

    /// `sub_delegate` sent by `sender` (the parent mandate's agent).
    /// Returns the outcome; on success the child id is in `return_value`.
    #[allow(clippy::too_many_arguments)]
    pub fn sub_delegate(
        &self,
        sender: AccountAddress,
        parent_id: u64,
        child_agent: AccountAddress,
        child_token_id: u64,
        child_holder_key: [u8; 32],
        total_cap: u64,
        max_per_tx: u64,
        scope_mask: u64,
        expiry_ms: u64,
    ) -> Result<TxOutcome> {
        let p = SubDelegateParams {
            parent_id,
            child_agent_account: child_agent,
            child_agent_token_id: child_token_id,
            child_cis4_holder_key: PublicKeyEd25519(child_holder_key),
            total_cap,
            max_per_tx,
            daily_limit: total_cap,
            human_consent_threshold: max_per_tx,
            expiry: mandate::ts_ms(expiry_ms),
            allowed_scope_mask: scope_mask,
            recipients: P11LockRecipients::Any,
        };
        self.sub_delegate_params(sender, &p)
    }

    /// `sub_delegate` with every term given.
    pub fn sub_delegate_params(&self, sender: AccountAddress, p: &SubDelegateParams) -> Result<TxOutcome> {
        self.ledger
            .update_as(sender, self.contracts.mandate, "cordon_mandate.sub_delegate", to_param(p))
            .map_err(|e| anyhow!("sub_delegate: {e}"))
    }

    pub fn approve_consent(&self, intent: Hash32) -> Result<TxOutcome> {
        self.ledger
            .update_as(
                self.principal.address,
                self.contracts.mandate,
                "cordon_mandate.approve_consent",
                to_param(&ApproveConsentParams { intent_hash: HashSha2256(intent) }),
            )
            .map_err(|e| anyhow!("approve_consent: {e}"))
    }

    pub fn revoke_branch(&self, mandate_id: u64) -> Result<TxOutcome> {
        self.ledger
            .update_as(
                self.principal.address,
                self.contracts.mandate,
                "cordon_mandate.revoke_branch",
                to_param(&RevokeBranchParams { mandate_id }),
            )
            .map_err(|e| anyhow!("revoke_branch: {e}"))
    }

    /// `revokeCredentialOther` signed with the principal's revocation key
    /// (`k0`), sent from the principal's account.
    pub async fn revoke_credential_other(&self, holder: [u8; 32], reason: &str) -> Result<TxOutcome> {
        let nonce = cis4::revocation_key_nonce(self.ledger.as_ref(), self.contracts.cis4, self.k0.public())
            .await?
            .ok_or_else(|| anyhow!("k0 is not a registered revocation key"))?;
        let param = cis4::revoke_other_param(
            self.contracts.cis4,
            holder,
            &self.k0.signing,
            nonce,
            self.ledger.now_ms() + 300_000,
            Some(reason),
        );
        self.ledger
            .update_as(
                self.principal.address,
                self.contracts.cis4,
                &format!("{}.revokeCredentialOther", cis4::CONTRACT_NAME),
                param,
            )
            .map_err(|e| anyhow!("revokeCredentialOther: {e}"))
    }

    /// Public description of the world (`GET /api/dev/world`).
    pub fn world_json(&self) -> Value {
        let acc = |a: &AccountAddress| fmt_account(a);
        json!({
            "ledger": "memory",
            "network": self.cfg.network,
            "token": { "id": self.cfg.plt_token_id, "decimals": self.cfg.plt_decimals },
            "contracts": {
                "cordonMandate": fmt_contract(&self.contracts.mandate),
                "cis4": fmt_contract(&self.contracts.cis4),
                "cis8004": fmt_contract(&self.contracts.cis8004),
                "cis8": fmt_contract(&self.contracts.cis8),
            },
            "accounts": {
                "guardian": acc(&self.guardian.address),
                "sponsor": acc(&self.sponsor.address),
                "principal": acc(&self.principal.address),
                "lockAccount": acc(&self.lock_account),
                "orchestratorAgent": acc(&self.orchestrator.address),
                "subagentSol": acc(&self.subagent.address),
                "attacker": acc(&self.attacker),
            },
            "lockKeys": {
                "k0": hex::encode(self.k0.public()),
                "k1": hex::encode(self.k1.public()),
                "k2": hex::encode(self.k2.public()),
                "k3": hex::encode(self.k3.public()),
            },
            // Simulator-only secrets: the demo publishes k2 anyway; k0 lets a
            // local dashboard sign principal actions against the simulator.
            "demoSecrets": {
                "k2PrivKeyHex": hex::encode(self.k2.signing.to_bytes()),
                "principalK0PrivKeyHex": hex::encode(self.k0.signing.to_bytes()),
                "subagentPrivKeyHex": hex::encode(self.subagent_key.to_bytes()),
            },
            "agents": {
                "orchestrator": { "tokenId": self.orchestrator_token_id, "badge": TokenAddress::new(self.contracts.cis8004, self.orchestrator_token_id).encode() },
                "subagentSol": { "tokenId": self.subagent_token_id, "badge": TokenAddress::new(self.contracts.cis8004, self.subagent_token_id).encode(), "publicKey": hex::encode(self.subagent_key.verifying_key().to_bytes()) },
            },
            "merchants": self.merchants.iter().map(|m| json!({
                "slug": m.slug,
                "name": m.name,
                "tokenId": m.token_id,
                "payTo": acc(&m.pay_to),
                "badge": m.badge,
                "cardUri": m.card_uri,
            })).collect::<Vec<_>>(),
            "offers": demo_offers().iter().map(|o| json!({
                "path": o.path,
                "merchant": o.merchant,
                "amount": o.amount.to_string(),
                "scopeBit": o.scope_bit,
                "requiredStatements": o.required_statements.iter().map(|(a, v)| json!({"attribute": a, "eq": v})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}

fn concordium_std_bytes<T: cordon_core::base::contracts_common::Serial>(v: &T) -> Vec<u8> {
    to_param(v)
}

#[cfg(test)]
mod tests {
    use cordon_core::chain::Ledger as _;
    use super::*;

    #[tokio::test]
    async fn world_builds_and_badges_verify() {
        let cfg = Config::from_current_env().unwrap();
        let w = DemoWorld::build(cfg).unwrap();
        let lock = w.ledger.account(&w.lock_account).await.unwrap();
        assert_eq!(lock.ccd_micro, 0);
        assert_eq!(lock.token_balance(&w.cfg.plt_token_id), Some(50 * EUDEMO));
        assert_eq!(lock.access.required_signatures(), 2);
        let parts = w.guardian_parts(Db::in_memory().unwrap(), Settings::from_env(&w.cfg));
        let verifier = cordon_core::badge::BadgeVerifier {
            trusted_registry: w.contracts.cis8004,
            registry: parts.registry,
            cards: parts.cards,
        };
        let a = w.merchant("merchant-a").unwrap();
        let (rep, res) = verifier
            .verify(&cordon_core::badge::BadgeClaim {
                badge: a.badge.clone(),
                merchant_token_id: a.token_id,
                pay_to: Some(a.pay_to),
            })
            .await;
        assert!(res.is_ok(), "{rep:?}");
        let t = w.merchant("rogue-tampered").unwrap();
        let (_, res) = verifier
            .verify(&cordon_core::badge::BadgeClaim {
                badge: t.badge.clone(),
                merchant_token_id: t.token_id,
                pay_to: Some(t.pay_to),
            })
            .await;
        assert_eq!(res.unwrap_err().code, cordon_core::errors::RejectCode::CardHashMismatch);
        let s = w.merchant("rogue-sybil").unwrap();
        let (_, res) = verifier
            .verify(&cordon_core::badge::BadgeClaim {
                badge: s.badge.clone(),
                merchant_token_id: s.token_id,
                pay_to: Some(s.pay_to),
            })
            .await;
        assert_eq!(res.unwrap_err().code, cordon_core::errors::RejectCode::PaytoWalletMismatch);
        let (id, _) = w.create_mandate(&DemoMandateParams::default()).unwrap();
        assert_eq!(id, 1);
    }
}
