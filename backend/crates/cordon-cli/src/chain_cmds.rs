//! Testnet commands: contract deployment, Lock Account setup, the leaked-key
//! attack, P11 export, key generation and status.

use anyhow::{anyhow, bail, Context, Result};
use cordon_core::address::{fmt_account, fmt_contract, parse_account, parse_contract};
use cordon_core::base::base::CredentialRegistrationID;
use cordon_core::base::common::types::{Amount, CredentialIndex, KeyIndex};
use cordon_core::base::contracts_common::{
    AccountAddress, ContractAddress, OwnedContractName, OwnedParameter, SignatureThreshold,
};
use cordon_core::base::hashes::TransactionHash;
use cordon_core::base::id::types::{CredentialPublicKeys, VerifyKey};
use cordon_core::base::smart_contracts::WasmModule;
use cordon_core::base::transactions::{send, BlockItem, InitContractPayload};
use cordon_core::chain::{connect_grpc, AccountSigner, LedgerError, SharedLedger, TxSender};
use cordon_core::config::Config;
use cordon_core::mandate::{self, to_param, InitParams};
use cordon_core::sdk::types::{BlockItemSummary, RejectReason};
use cordon_core::sdk::v2::{AccountIdentifier, BlockIdentifier, Upward};
use cordon_core::tx::{build_token_transfer, IndexedKey};
use cordon_guardian::chain_ops::MandateClient;
use cordon_guardian::demo::{CIS4_WASM, MANDATE_WASM};
use cordon_zk::{cis4, credential};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

async fn ledger(cfg: &Config) -> Result<SharedLedger> {
    connect_grpc(&cfg.grpc_endpoint)
        .await
        .with_context(|| format!("connecting to {}", cfg.grpc_endpoint))
}

fn random_key() -> ed25519_dalek::SigningKey {
    let mut b = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut b);
    ed25519_dalek::SigningKey::from_bytes(&b)
}

fn parse_pub(name: &str, hexs: &str) -> Result<[u8; 32]> {
    let b = hex::decode(hexs.trim().trim_start_matches("0x")).with_context(|| format!("{name}: not hex"))?;
    let a: [u8; 32] = b.try_into().map_err(|_| anyhow!("{name}: an Ed25519 public key is 32 bytes"))?;
    ed25519_dalek::VerifyingKey::from_bytes(&a).map_err(|e| anyhow!("{name}: {e}"))?;
    Ok(a)
}

fn write_secret(path: &Path, v: &Value) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(v)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------

pub fn keygen(count: usize, labels: Vec<String>) -> Result<()> {
    let n = count.max(labels.len()).max(1);
    let keys: Vec<Value> = (0..n)
        .map(|i| {
            let k = random_key();
            json!({
                "label": labels.get(i),
                "pubKeyHex": hex::encode(k.verifying_key().to_bytes()),
                "privKeyHex": hex::encode(k.to_bytes()),
            })
        })
        .collect();
    print_json(&json!({ "keys": keys }));
    Ok(())
}

// ---------------------------------------------------------------------------
// deploy-contracts
// ---------------------------------------------------------------------------

/// Submit with `sender` and wait for the block item summary (gRPC only).
async fn submit_summary(
    ledger: &SharedLedger,
    sender: &TxSender,
    make: impl FnOnce(u64, cordon_core::base::common::types::TransactionTime) -> BlockItem<cordon_core::base::transactions::EncodedPayload> + Send,
) -> Result<(String, BlockItemSummary)> {
    let h = sender.submit_payload(make).await.map_err(|e| anyhow!("{e}"))?;
    let mut client = ledger.grpc_client().context("a gRPC node is required")?;
    let th = TransactionHash::new(h);
    let (_, summary) = tokio::time::timeout(Duration::from_secs(120), client.wait_until_finalized(&th))
        .await
        .map_err(|_| anyhow!("timed out waiting for {}", hex::encode(h)))??;
    Ok((hex::encode(h), summary))
}

async fn deploy_module(ledger: &SharedLedger, sender: &TxSender, signer: &AccountSigner, name: &str, bytes: &[u8]) -> Result<cordon_core::base::contracts_common::ModuleReference> {
    let module: WasmModule = cordon_core::base::common::from_bytes(&mut std::io::Cursor::new(bytes))
        .map_err(|e| anyhow!("{name}: not a versioned wasm module: {e}"))?;
    let mod_ref = module.get_module_ref();
    eprintln!("deploying {name} module {mod_ref} …");
    let signer = signer.clone();
    let addr = signer.address;
    let (tx, summary) = submit_summary(ledger, sender, move |nonce, expiry| {
        BlockItem::AccountTransaction(send::deploy_module(&signer, addr, nonce.into(), expiry, module))
    })
    .await?;
    match summary.is_rejected_account_transaction() {
        None => eprintln!("  deployed in {tx}"),
        Some(Upward::Known(RejectReason::ModuleHashAlreadyExists { .. })) => eprintln!("  already deployed"),
        Some(r) => bail!("deploying {name} failed: {r:?}"),
    }
    Ok(mod_ref)
}

async fn init_contract(
    ledger: &SharedLedger,
    sender: &TxSender,
    signer: &AccountSigner,
    mod_ref: cordon_core::base::contracts_common::ModuleReference,
    contract: &str,
    param: Vec<u8>,
) -> Result<ContractAddress> {
    let payload = InitContractPayload {
        amount: Amount::zero(),
        mod_ref,
        init_name: OwnedContractName::new(format!("init_{contract}")).map_err(|e| anyhow!("{e}"))?,
        param: OwnedParameter::try_from(param).map_err(|e| anyhow!("{e}"))?,
    };
    let signer = signer.clone();
    let addr = signer.address;
    let (tx, summary) = submit_summary(ledger, sender, move |nonce, expiry| {
        BlockItem::AccountTransaction(send::init_contract(&signer, addr, nonce.into(), expiry, payload, 60_000.into()))
    })
    .await?;
    if let Some(r) = summary.is_rejected_account_transaction() {
        bail!("init_{contract} failed: {r:?}");
    }
    let ev = summary.contract_init().context("no ContractInitialized event")?;
    eprintln!("  {contract} = {} (tx {tx})", fmt_contract(&ev.address));
    Ok(ev.address)
}

pub async fn deploy_contracts(dry_run: bool, existing_cis4: Option<String>) -> Result<()> {
    let cfg = Config::from_env()?;
    let key_path = cfg.guardian_key_path.clone().context("GUARDIAN_KEY_PATH is not set")?;
    let guardian = AccountSigner::from_export_file(&key_path)?;
    let issuer_pub = match &cfg.cis4_issuer_key_path {
        Some(p) if p.exists() => AccountSigner::from_export_file(p)?.keys[0].public(),
        _ => guardian.keys[0].public(),
    };
    let public = std::env::var("GUARDIAN_PUBLIC_URL").unwrap_or_else(|_| cfg.guardian_url.clone());
    let public = public.trim_end_matches('/');
    let plan = json!({
        "deployer (guardian)": fmt_account(&guardian.address),
        "cordon_mandate.wasm": format!("{} bytes", MANDATE_WASM.len()),
        "credential_registry.wasm": format!("{} bytes", CIS4_WASM.len()),
        "cis8004Registry": fmt_contract(&cfg.cis8004),
        "cis4IssuerKey": hex::encode(issuer_pub),
        "issuerMetadata": format!("{public}/issuer.json"),
        "credentialSchema": format!("{public}/schemas/cordon-delegation-v1.json"),
        "existingCis4": existing_cis4,
    });
    if dry_run {
        print_json(&json!({ "dryRun": true, "plan": plan }));
        return Ok(());
    }
    let ledger = ledger(&cfg).await?;
    let sender = TxSender::new(ledger.clone(), guardian.clone());
    let cis4_addr = match existing_cis4 {
        Some(c) => parse_contract(&c)?,
        None => {
            let r = deploy_module(&ledger, &sender, &guardian, "credential_registry", CIS4_WASM).await?;
            init_contract(
                &ledger,
                &sender,
                &guardian,
                r,
                cis4::CONTRACT_NAME,
                cis4::init_params(
                    &format!("{public}/issuer.json"),
                    credential::CREDENTIAL_TYPE,
                    &format!("{public}/schemas/cordon-delegation-v1.json"),
                    Some(guardian.address),
                    issuer_pub,
                    vec![],
                ),
            )
            .await?
        }
    };
    let r = deploy_module(&ledger, &sender, &guardian, "cordon_mandate", MANDATE_WASM).await?;
    let mandate_addr = init_contract(
        &ledger,
        &sender,
        &guardian,
        r,
        mandate::CONTRACT_NAME,
        to_param(&InitParams {
            cis8004_registry: cfg.cis8004,
            cis4_registry: cis4_addr,
            guardian_account: guardian.address,
        }),
    )
    .await?;
    println!("CORDON_MANDATE_INDEX={}", mandate_addr.index);
    println!("CORDON_CIS4_INDEX={}", cis4_addr.index);
    println!("GUARDIAN_ACCOUNT={}", fmt_account(&guardian.address));
    Ok(())
}

// ---------------------------------------------------------------------------
// lock-setup
// ---------------------------------------------------------------------------

pub struct LockSetup {
    pub lock_key: PathBuf,
    pub k0: Option<String>,
    pub k1: Option<String>,
    pub k2: Option<String>,
    pub k3: Option<String>,
    pub threshold: u8,
    pub keys_out: PathBuf,
    pub fund_from: Option<PathBuf>,
    pub amount: u64,
    pub dry_run: bool,
}

pub async fn lock_setup(a: LockSetup) -> Result<()> {
    let cfg = Config::from_env()?;
    let lock = AccountSigner::from_export_file(&a.lock_key)
        .with_context(|| format!("reading {}", a.lock_key.display()))?;
    anyhow::ensure!(a.threshold >= 2, "a Lock Account needs keyThreshold >= 2 (k2 alone must never suffice)");

    // Keys: given public keys, or previously generated ones, or fresh ones.
    let mut stored: Value = std::fs::read(&a.keys_out)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    if let Some(prev) = stored.get("lockAccount").and_then(Value::as_str) {
        anyhow::ensure!(
            prev == fmt_account(&lock.address),
            "{} holds keys of another Lock Account ({prev}); pass --keys-out",
            a.keys_out.display()
        );
    }
    stored["lockAccount"] = json!(fmt_account(&lock.address));
    let mut generated = false;
    let mut key = |label: &str, given: &Option<String>| -> Result<[u8; 32]> {
        if let Some(h) = given {
            return parse_pub(label, h);
        }
        if let Some(p) = stored.pointer(&format!("/{label}/pubKeyHex")).and_then(Value::as_str) {
            return parse_pub(label, p);
        }
        let k = random_key();
        stored[label] = json!({
            "pubKeyHex": hex::encode(k.verifying_key().to_bytes()),
            "privKeyHex": hex::encode(k.to_bytes()),
        });
        generated = true;
        Ok(k.verifying_key().to_bytes())
    };
    let k0 = key("k0", &a.k0)?;
    let k1 = key("k1", &a.k1)?;
    let k2 = key("k2", &a.k2)?;
    let k3 = match &a.k3 {
        Some(h) => parse_pub("k3", h)?,
        None => {
            let p = cfg.guardian_key_path.clone().context("pass --k3 or set GUARDIAN_KEY_PATH")?;
            AccountSigner::from_export_file(&p)?.keys[0].public()
        }
    };
    let keys_json = json!({
        "k0 (principal)": hex::encode(k0),
        "k1 (recovery)": hex::encode(k1),
        "k2 (agent, published in the demo)": hex::encode(k2),
        "k3 (guardian)": hex::encode(k3),
        "keyThreshold": a.threshold,
    });
    if generated && !a.dry_run {
        write_secret(&a.keys_out, &stored)?;
        eprintln!("generated keys written to {} (keep it out of git)", a.keys_out.display());
    }
    if a.dry_run {
        print_json(&json!({ "dryRun": true, "lockAccount": fmt_account(&lock.address), "keys": keys_json }));
        return Ok(());
    }

    let ledger = ledger(&cfg).await?;
    let mut client = ledger.grpc_client().context("a gRPC node is required")?;
    let info = client
        .get_account_info(&AccountIdentifier::Address(lock.address), BlockIdentifier::LastFinal)
        .await
        .context("getAccountInfo")?
        .response;
    let cred0 = info
        .account_credentials
        .get(&CredentialIndex { index: 0 })
        .context("the account has no credential 0")?;
    let cred = cred0.value.as_known().context("credential 0 has an unknown type")?;
    let cred_id = CredentialRegistrationID::new(*cred.cred_id());
    let num_creds = info.account_credentials.len() as u16;

    let mut map = BTreeMap::new();
    for (i, k) in [k0, k1, k2, k3].iter().enumerate() {
        map.insert(
            KeyIndex(i as u8),
            VerifyKey::Ed25519VerifyKey(ed25519_dalek::VerifyingKey::from_bytes(k)?),
        );
    }
    let new_keys = CredentialPublicKeys {
        keys: map,
        threshold: SignatureThreshold::try_from(a.threshold).map_err(|_| anyhow!("threshold must be >= 1"))?,
    };
    let sender = TxSender::new(ledger.clone(), lock.clone());
    let signer = lock.clone();
    let addr = lock.address;
    eprintln!("updating credential keys of {} …", fmt_account(&addr));
    let h = sender
        .submit_payload(move |nonce, expiry| {
            BlockItem::AccountTransaction(send::update_credential_keys(
                &signer,
                addr,
                nonce.into(),
                expiry,
                num_creds,
                cred_id,
                new_keys,
            ))
        })
        .await
        .map_err(|e| anyhow!("{e}"))?;
    let out = sender.wait(&h).await.map_err(|e| anyhow!("{e}"))?;
    anyhow::ensure!(out.success, "UpdateCredentialKeys failed: {:?}", out.reject_reason);
    let acct = ledger.account(&addr).await.map_err(|e| anyhow!("{e}"))?;
    eprintln!(
        "  {} keys, {} signatures required (tx {})",
        acct.access.num_keys(),
        acct.access.required_signatures(),
        out.tx_hash
    );

    let mut funded = Value::Null;
    if let Some(p) = &a.fund_from {
        let principal = AccountSigner::from_export_file(p)?;
        let nonce = ledger.next_nonce(&principal.address).await.map_err(|e| anyhow!("{e}"))?;
        let mut tx = build_token_transfer(
            principal.address,
            principal.keys.len() as u32,
            nonce,
            ledger.now_ms() / 1000 + 300,
            &cfg.plt_token_id,
            cfg.plt_decimals,
            a.amount,
            addr,
            None,
            None,
        )?;
        let ks: Vec<&IndexedKey> = principal.keys.iter().collect();
        tx.sign_sender(&ks);
        let h = ledger.submit(&tx.to_block_item()).await.map_err(|e| anyhow!("{e}"))?;
        let o = ledger.wait_finalized(&h, Duration::from_secs(120)).await.map_err(|e| anyhow!("{e}"))?;
        anyhow::ensure!(o.success, "funding transfer failed: {:?}", o.reject_reason);
        eprintln!("  funded with {} {} (tx {})", a.amount, cfg.plt_token_id, o.tx_hash);
        funded = json!({ "txHash": o.tx_hash, "amount": a.amount.to_string() });
    }

    print_json(&json!({
        "lockAccount": fmt_account(&addr),
        "updateCredentialKeysTx": out.tx_hash,
        "keys": keys_json,
        "requiredSignatures": acct.access.required_signatures(),
        "funding": funded,
    }));
    println!("DEMO_LOCK_ACCOUNT={}", fmt_account(&addr));
    if let Some(k2) = stored.pointer("/k2/privKeyHex").and_then(Value::as_str) {
        println!("DEMO_AGENT_K2_PRIVKEY_HEX={k2}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// attack-leaked-key
// ---------------------------------------------------------------------------

pub async fn attack(
    mandate_id: u64,
    attack_type: &str,
    amount: Option<u64>,
    attacker: Option<String>,
    direct: bool,
    guardian_url: &str,
) -> Result<()> {
    if !direct {
        let body = json!({
            "mandateId": mandate_id,
            "attackType": attack_type,
            "amount": amount.map(|a| a.to_string()),
            "attackerAddress": attacker,
        });
        let r = reqwest::Client::new()
            .post(format!("{}/api/attack/leaked-key", guardian_url.trim_end_matches('/')))
            .json(&body)
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .with_context(|| format!("calling {guardian_url}"))?;
        let st = r.status();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        print_json(&v);
        anyhow::ensure!(st.is_success(), "guardian answered {st}");
        anyhow::ensure!(v["blocked"] == true, "the attack was NOT blocked");
        return Ok(());
    }
    // Direct: we are the attacker, with the published k2 and a node.
    anyhow::ensure!(attack_type == "single_sig_transfer", "--direct supports single_sig_transfer only");
    let cfg = Config::from_env()?;
    let k2 = IndexedKey::from_secret_hex(
        0,
        2,
        cfg.demo_agent_k2_privkey_hex.as_deref().context("DEMO_AGENT_K2_PRIVKEY_HEX is not set")?,
    )?;
    let ledger = ledger(&cfg).await?;
    let mandates = MandateClient::new(ledger.clone(), cfg.require_mandate_contract()?);
    let view = mandates
        .get_mandate(mandate_id)
        .await
        .map_err(|e| anyhow!("{e}"))?
        .with_context(|| format!("mandate {mandate_id} does not exist"))?;
    let lock = view.node.lock_account;
    let to: AccountAddress = match attacker {
        Some(a) => parse_account(&a)?,
        None => cordon_core::address::account_from_seed("cordon:attacker"),
    };
    let amt = amount.unwrap_or(view.node.max_per_tx.max(1));
    let before = ledger.account(&lock).await.map_err(|e| anyhow!("{e}"))?;
    let mut tx = build_token_transfer(
        lock,
        1,
        before.next_nonce,
        ledger.now_ms() / 1000 + 60,
        &view.node.allowed_token_id,
        cfg.plt_decimals,
        amt,
        to,
        None,
        None,
    )?;
    tx.sign_sender(&[&k2]);
    let res = ledger.submit(&tx.to_block_item()).await;
    let after = ledger.account(&lock).await.map_err(|e| anyhow!("{e}"))?;
    let tok = &view.node.allowed_token_id;
    match res {
        Err(LedgerError::Rejected(raw)) => {
            print_json(&json!({
                "blocked": true,
                "layer": "L1_NODE",
                "rawNodeError": raw,
                "lockAccount": fmt_account(&lock),
                "requiredSignatures": before.access.required_signatures(),
                "lockAccountBalanceBefore": before.token_balance(tok),
                "lockAccountBalanceAfter": after.token_balance(tok),
            }));
            Ok(())
        }
        Err(e) => Err(anyhow!("{e}")),
        Ok(h) => bail!("the node ACCEPTED a k2-only transfer ({}): the Lock Account is misconfigured", hex::encode(h)),
    }
}

// ---------------------------------------------------------------------------
// migrate --pll
// ---------------------------------------------------------------------------

pub async fn migrate_pll(mandate_id: u64, out: Option<PathBuf>, via_guardian: bool, guardian_url: &str) -> Result<()> {
    let cfg = Config::from_env()?;
    let use_guardian = via_guardian || cfg.ledger == cordon_core::config::LedgerKind::Memory;
    let v: Value = if use_guardian {
        let r = reqwest::Client::new()
            .get(format!("{}/api/mandates/{mandate_id}/pll-export", guardian_url.trim_end_matches('/')))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .with_context(|| format!("calling {guardian_url}"))?;
        anyhow::ensure!(r.status().is_success(), "guardian answered {}", r.status());
        r.json().await?
    } else {
        let ledger = ledger(&cfg).await?;
        let contract = cfg.require_mandate_contract()?;
        let view = MandateClient::new(ledger.clone(), contract)
            .get_mandate(mandate_id)
            .await
            .map_err(|e| anyhow!("{e}"))?
            .with_context(|| format!("mandate {mandate_id} does not exist"))?;
        let e = cordon_core::p11::export_mandate(&view, contract, ledger.now_ms())?;
        json!({
            "mandateId": mandate_id,
            "lockConfigV0": e.json,
            "cborHex": hex::encode(&e.create_cbor),
            "createCborHex": hex::encode(&e.create_cbor),
            "outputCborHex": hex::encode(&e.output_cbor),
            "metadataCborHex": hex::encode(&e.metadata_cbor),
            "p11DevnetEligible": e.devnet_eligible,
            "eligibilityNotes": e.eligibility_notes,
            "enhancedPredicateContract": fmt_contract(&contract),
        })
    };
    if let Some(dir) = out {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("lock-config.json"), serde_json::to_vec_pretty(&v["lockConfigV0"])?)?;
        for k in ["createCborHex", "outputCborHex", "metadataCborHex"] {
            if let Some(h) = v[k].as_str() {
                std::fs::write(dir.join(format!("{k}.txt")), h)?;
            }
        }
        eprintln!("written to {}", dir.display());
    }
    print_json(&v);
    Ok(())
}

// ---------------------------------------------------------------------------

pub async fn status(guardian_url: &str, facilitator_url: &str) -> Result<()> {
    let c = reqwest::Client::new();
    let mut out = json!({});
    for (name, url) in [("guardian", guardian_url), ("facilitator", facilitator_url)] {
        let v = match c.get(format!("{}/health", url.trim_end_matches('/'))).timeout(Duration::from_secs(5)).send().await {
            Ok(r) => r.json::<Value>().await.unwrap_or(Value::Null),
            Err(e) => json!({ "ok": false, "error": e.to_string() }),
        };
        out[name] = v;
    }
    print_json(&out);
    Ok(())
}
