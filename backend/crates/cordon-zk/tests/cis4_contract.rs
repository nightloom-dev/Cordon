//! The CIS-4 parameter builders against the real compiled
//! `credential_registry` module (in-memory ledger).

use cordon_core::address::account_from_seed;
use cordon_core::chain::memory::MemoryLedger;
use cordon_core::chain::Ledger;
use cordon_core::errors::RejectCode;
use cordon_core::tx::AccessStructure;
use cordon_zk::cis4;
use cordon_zk::credential::{credential_info, DelegationAttributes, Issuer};
use std::path::PathBuf;

fn module() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/credential-registry/concordium-out/module.wasm.v1")
}

#[tokio::test]
async fn issue_status_and_revoke_other() {
    let ledger = MemoryLedger::new();
    let issuer_acc = account_from_seed("issuer");
    let principal_key = ed25519_dalek::SigningKey::from_bytes(&[11; 32]);
    let issuer_key = ed25519_dalek::SigningKey::from_bytes(&[12; 32]);
    let agent = ed25519_dalek::SigningKey::from_bytes(&[13; 32]);
    ledger.create_account(issuer_acc, AccessStructure::single(1, [(0, [0; 32])]), 1_000_000_000);

    let init = cis4::init_params(
        "http://localhost:4001/issuer.json",
        "CordonDelegationCredential",
        "http://localhost:4001/schemas/cordon-delegation-v1.json",
        None,
        issuer_key.verifying_key().to_bytes(),
        vec![],
    );
    let registry = ledger
        .deploy_and_init(&module(), cis4::CONTRACT_NAME, init, issuer_acc)
        .expect("init registry");

    // registerRevocationKeys (principal k0).
    let out = ledger
        .update_as(
            issuer_acc,
            registry,
            "credential_registry.registerRevocationKeys",
            cis4::register_revocation_keys_param(&[principal_key.verifying_key().to_bytes()]),
        )
        .unwrap();
    assert!(out.success, "{out:?}");

    // Issue + registerCredential.
    let gctx = ledger.global_context().await.unwrap();
    let iss = Issuer {
        key: issuer_key.clone(),
        registry,
        network: cordon_core::base::web3id::did::Network::Testnet,
        schema_url: "http://localhost:4001/schemas/cordon-delegation-v1.json".into(),
    };
    let now = ledger.now_ms();
    let cred = iss
        .issue(
            &gctx,
            agent.verifying_key().to_bytes(),
            &DelegationAttributes {
                principal_age_over18: true,
                principal_eu_resident: true,
                principal_not_sanctioned: true,
                mandate_id: 1,
                max_per_tx_micro: 20_000_000,
                consent_anchor_tx: "aa".repeat(32),
                vaa_anchor_tx: "bb".repeat(32),
            },
            now - 1_000,
            Some(now + 7 * 86_400_000),
        )
        .unwrap();
    let info = credential_info(&cred, "http://localhost:4001/credentials/1.json");
    let out = ledger
        .update_as(issuer_acc, registry, "credential_registry.registerCredential", cis4::register_credential_param(info))
        .unwrap();
    assert!(out.success, "{out:?}");

    let holder = agent.verifying_key().to_bytes();
    let st = cis4::credential_status(&ledger, registry, holder).await.unwrap();
    assert_eq!(cis4::status_str(st), "Active");
    assert_eq!(cis4::issuer_key(&ledger, registry).await.unwrap(), iss.public_key());

    // Unknown holder.
    let err = cis4::credential_status(&ledger, registry, [99; 32]).await.unwrap_err();
    assert_eq!(err.code, RejectCode::CredentialNotFound);

    // revokeCredentialOther signed by the principal (k0).
    let nonce = cis4::revocation_key_nonce(&ledger, registry, principal_key.verifying_key().to_bytes())
        .await
        .unwrap()
        .expect("key registered");
    let param = cis4::revoke_other_param(registry, holder, &principal_key, nonce, ledger.now_ms() + 600_000, Some("emergency kill"));
    ledger.create_account(account_from_seed("anyone2"), AccessStructure::single(1, [(0, [0; 32])]), 1_000_000);
    let out = ledger
        .update_as(account_from_seed("anyone2"), registry, "credential_registry.revokeCredentialOther", param.clone())
        .unwrap();
    assert!(out.success, "{out:?}");
    let st = cis4::credential_status(&ledger, registry, holder).await.unwrap();
    assert_eq!(cis4::status_str(st), "Revoked");
    assert_eq!(cis4::require_active(st).unwrap_err().code, RejectCode::CredentialRevoked);

    // Replaying the same signed revocation fails on the nonce.
    let out = ledger
        .update_as(account_from_seed("anyone2"), registry, "credential_registry.revokeCredentialOther", param)
        .unwrap();
    assert!(!out.success);
}
