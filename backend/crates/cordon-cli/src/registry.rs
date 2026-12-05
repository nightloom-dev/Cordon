//! `cordon register-agents`: CIS-8004 registration of the demo agents and
//! merchants. Payloads are built by the hosted Agent Registry MCP
//! (`build_register`, `build_cis8_canonical_bytes`, `build_cis8_register`),
//! signed locally with each owner's key and submitted over gRPC.

use anyhow::{anyhow, bail, Context, Result};
use cordon_core::address::{fmt_account, fmt_contract};
use cordon_core::badge::{McpAgentRegistry, TokenAddress};
use cordon_core::base::contracts_common::ContractAddress;
use cordon_core::chain::{connect_grpc, AccountSigner, TxOutcome, TxSender};
use cordon_core::config::Config;
use cordon_core::hashing::sha256;
use ed25519_dalek::Signer as _;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentEntry {
    /// e.g. `merchant-a`.
    pub slug: String,
    /// Key export of the owner account (signs and owns the agent NFT),
    /// relative to the manifest.
    pub key_path: PathBuf,
    /// Where the Agent Card is served (byte-exact).
    pub agent_uri: String,
    /// Local copy of the card; otherwise the served bytes are hashed.
    #[serde(default)]
    pub card_path: Option<PathBuf>,
    /// Already registered: update the token's URI and card hash
    /// (`set_agent_uri`) instead of registering a new one. The second pass,
    /// once the cards carry their token ids.
    #[serde(default)]
    pub token_id: Option<u64>,
    /// Bind an external key through CIS-8 (cross-chain agent).
    #[serde(default)]
    pub cis8: Option<Cis8Key>,
    /// `.env` variable that receives the badge (e.g. `MERCHANT_A_BADGE`).
    #[serde(default)]
    pub badge_env: Option<String>,
    /// `.env` variable that receives the token id (e.g. `DEMO_AGENT_TOKEN_ID`).
    #[serde(default)]
    pub token_env: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cis8Key {
    /// CAIP-2 chain id, e.g. `solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1`.
    pub namespace: String,
    #[serde(default = "default_key_type")]
    pub key_type: String,
    #[serde(default = "default_scheme")]
    pub proof_scheme: String,
    /// Ed25519 secret (hex), or the name of an env var holding it.
    #[serde(default)]
    pub secret_hex: Option<String>,
    #[serde(default)]
    pub secret_env: Option<String>,
}

fn default_key_type() -> String {
    "ed25519".into()
}
fn default_scheme() -> String {
    "solana-ed25519".into()
}

fn network_id(cfg: &Config) -> &'static str {
    if cfg.is_testnet() {
        "testnet"
    } else if cfg.network.contains("mainnet") || cfg.network == "ccd:9dd9ca4d19e9393877d2c44b70f89acb" {
        "mainnet"
    } else {
        "devnet"
    }
}

async fn card_bytes(e: &AgentEntry, base: &Path) -> Result<Vec<u8>> {
    if let Some(p) = &e.card_path {
        let p = if p.is_absolute() { p.clone() } else { base.join(p) };
        return std::fs::read(&p).with_context(|| format!("reading {}", p.display()));
    }
    let r = reqwest::get(&e.agent_uri).await.with_context(|| format!("fetching {}", e.agent_uri))?;
    anyhow::ensure!(r.status().is_success(), "{} answered {}", e.agent_uri, r.status());
    Ok(r.bytes().await?.to_vec())
}

/// Submit a payload the MCP built (`contract_address`, `receive_name`,
/// `parameter_hex`, `suggested_energy`).
async fn submit_built(sender: &TxSender, built: &Value) -> Result<TxOutcome> {
    let c = &built["contract_address"];
    let contract = ContractAddress::new(
        c["index"].as_u64().context("contract_address.index")?,
        c["subindex"].as_u64().unwrap_or(0),
    );
    let receive = built["receive_name"].as_str().context("receive_name")?;
    let param = hex::decode(built["parameter_hex"].as_str().context("parameter_hex")?)?;
    let energy = built["suggested_energy"].as_u64().unwrap_or(30_000);
    let out = sender
        .update_contract(contract, receive, param, energy)
        .await
        .map_err(|e| anyhow!("{receive}: {e}"))?;
    if !out.success {
        bail!("{receive} failed: {:?} {:?}", out.reject_code, out.reject_reason);
    }
    Ok(out)
}

/// Token id from the CIS-2 `Mint` event (tag 254, token id `08 ‖ u64 LE`).
fn minted_token_id(out: &TxOutcome) -> Option<u64> {
    if let Some(rv) = &out.return_value {
        let b = hex::decode(rv).ok()?;
        if b.len() == 9 && b[0] == 8 {
            return Some(u64::from_le_bytes(b[1..9].try_into().ok()?));
        }
    }
    out.contract_events.iter().find_map(|e| {
        let b = hex::decode(e).ok()?;
        (b.len() >= 10 && b[0] == 0xfe && b[1] == 8).then(|| u64::from_le_bytes(b[2..10].try_into().unwrap()))
    })
}

pub async fn register_agents(manifest: &Path, dry_run: bool) -> Result<()> {
    let cfg = Config::from_env()?;
    let raw = std::fs::read(manifest).with_context(|| format!("reading {}", manifest.display()))?;
    let entries: Vec<AgentEntry> = serde_json::from_slice(&raw).context("manifest must be a JSON array of agents")?;
    let base = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let net = network_id(&cfg);
    let mcp = McpAgentRegistry::new(cfg.registry_mcp_url.clone(), net);
    let ledger = if dry_run { None } else { Some(connect_grpc(&cfg.grpc_endpoint).await?) };
    let mut results = vec![];
    let mut env_lines = vec![];
    for e in &entries {
        // Paths in the manifest are relative to it.
        let key_path = if e.key_path.is_absolute() { e.key_path.clone() } else { base.join(&e.key_path) };
        let owner = AccountSigner::from_export_file(&key_path)
            .with_context(|| format!("{}: reading {}", e.slug, key_path.display()))?;
        let bytes = card_bytes(e, &base).await?;
        let hash = hex::encode(sha256(&bytes));
        eprintln!("{}: owner {}, card sha256 {hash}", e.slug, fmt_account(&owner.address));
        let mut external_reference = Value::Null;
        let mut cis8_tx = None;
        if let Some(t) = e.token_id {
            let built = mcp
                .call_tool(
                    "build_set_agent_uri",
                    json!({
                        "network": net,
                        "token_id": t,
                        "agent_uri": e.agent_uri,
                        "metadata_hash_hex": hash,
                        "sender": fmt_account(&owner.address),
                    }),
                )
                .await
                .map_err(|e| anyhow!("build_set_agent_uri: {e}"))?;
            let badge = TokenAddress::new(cfg.cis8004, t).encode();
            let tx = if dry_run {
                None
            } else {
                let sender = TxSender::new(ledger.clone().expect("ledger"), owner.clone());
                let out = submit_built(&sender, &built).await?;
                eprintln!("  card updated: token {t}, badge {badge} (tx {})", out.tx_hash);
                Some(out.tx_hash)
            };
            if let Some(v) = &e.badge_env {
                env_lines.push(format!("{v}={badge}"));
            }
            if let Some(v) = &e.token_env {
                env_lines.push(format!("{v}={t}"));
            }
            results.push(json!({
                "slug": e.slug,
                "owner": fmt_account(&owner.address),
                "tokenId": t,
                "badge": badge,
                "registry": fmt_contract(&cfg.cis8004),
                "metadataHash": hash,
                "setAgentUriTx": tx,
            }));
            continue;
        }
        if let Some(k) = &e.cis8 {
            let secret = match (&k.secret_hex, &k.secret_env) {
                (Some(s), _) => s.clone(),
                (None, Some(v)) => std::env::var(v).with_context(|| format!("{v} is not set"))?,
                _ => bail!("{}: cis8 needs secretHex or secretEnv", e.slug),
            };
            let sk = cordon_core::tx::IndexedKey::from_secret_hex(0, 0, &secret)?.signing;
            let pk_hex = hex::encode(sk.verifying_key().to_bytes());
            let canon = mcp
                .call_tool(
                    "build_cis8_canonical_bytes",
                    json!({
                        "network": net,
                        "concordium_account": fmt_account(&owner.address),
                        "external_namespace": k.namespace,
                        "external_key_namespace": k.namespace,
                        "external_key_type": k.key_type,
                        "external_public_key_hex": pk_hex,
                        "proof_scheme": k.proof_scheme,
                    }),
                )
                .await
                .map_err(|e| anyhow!("build_cis8_canonical_bytes: {e}"))?;
            let msg_hex = canon["canonical_bytes_hex"]
                .as_str()
                .or_else(|| canon["bytes_hex"].as_str())
                .or_else(|| canon["hex"].as_str())
                .ok_or_else(|| anyhow!("unexpected build_cis8_canonical_bytes answer: {canon}"))?;
            let sig = sk.sign(&hex::decode(msg_hex)?);
            let key_obj = json!({ "namespace": k.namespace, "key_type": k.key_type, "public_key_hex": pk_hex });
            if !dry_run {
                let built = mcp
                    .call_tool(
                        "build_cis8_register",
                        json!({
                            "network": net,
                            "external_key": key_obj,
                            "proof": { "scheme": k.proof_scheme, "signature_hex": hex::encode(sig.to_bytes()) },
                            "sender": fmt_account(&owner.address),
                        }),
                    )
                    .await
                    .map_err(|e| anyhow!("build_cis8_register: {e}"))?;
                let sender = TxSender::new(ledger.clone().expect("ledger"), owner.clone());
                let out = submit_built(&sender, &built).await?;
                eprintln!("  CIS-8 binding registered (tx {})", out.tx_hash);
                cis8_tx = Some(out.tx_hash);
            }
            external_reference = json!({
                "contract_address": { "index": cfg.cis8.index, "subindex": cfg.cis8.subindex },
                "kind": "Cis8",
                "key": key_obj,
            });
        }
        let mut args = json!({
            "network": net,
            "sender": fmt_account(&owner.address),
            "agent_uri": e.agent_uri,
            "metadata_hash_hex": hash,
        });
        if !external_reference.is_null() {
            args["external_reference"] = external_reference.clone();
        }
        let built = mcp
            .call_tool("build_register", args)
            .await
            .map_err(|e| anyhow!("build_register: {e}"))?;
        if dry_run {
            results.push(json!({ "slug": e.slug, "owner": fmt_account(&owner.address), "metadataHash": hash, "register": built }));
            continue;
        }
        let sender = TxSender::new(ledger.clone().expect("ledger"), owner.clone());
        let out = submit_built(&sender, &built).await?;
        let token_id = minted_token_id(&out);
        let badge = token_id.map(|t| TokenAddress::new(cfg.cis8004, t).encode());
        eprintln!("  registered: token {:?}, badge {:?} (tx {})", token_id, badge, out.tx_hash);
        if let (Some(v), Some(b)) = (&e.badge_env, &badge) {
            env_lines.push(format!("{v}={b}"));
        }
        if let (Some(v), Some(t)) = (&e.token_env, token_id) {
            env_lines.push(format!("{v}={t}"));
        }
        results.push(json!({
            "slug": e.slug,
            "owner": fmt_account(&owner.address),
            "tokenId": token_id,
            "badge": badge,
            "registry": fmt_contract(&cfg.cis8004),
            "metadataHash": hash,
            "registerTx": out.tx_hash,
            "cis8Tx": cis8_tx,
            "externalReference": external_reference,
        }));
    }
    println!("{}", serde_json::to_string_pretty(&json!({ "agents": results }))?);
    for l in env_lines {
        println!("{l}");
    }
    Ok(())
}
