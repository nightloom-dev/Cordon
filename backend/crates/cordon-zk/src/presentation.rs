//! Non-interactive Web3 ID verifiable presentations bound to an x402
//! payment (TECH_SPEC §3.3, PROJECT_SPEC "автономная ZK-презентация").
//!
//! * The challenge is `SHA-256("cordon:zkp:v1|origin|payTo|amount|asset|nonce")`
//!   ([`cordon_core::hashing::zk_challenge`]); it is the Web3 ID
//!   `presentation_context`, so a presentation for one order can never be
//!   replayed for another (`INVALID_CHALLENGE`).
//! * Each `requiredStatements` entry `{attribute, eq}` becomes an
//!   `AttributeInSet { attribute, set: {eq} }` zero-knowledge statement:
//!   the verifier learns that the committed value equals `eq` and nothing
//!   else about the credential (no other attribute, no principal identity).
//! * The presentation includes the holder's linking signature with `k2`, so
//!   it is bound to the agent key that also signs the payment transaction.

use crate::credential::DelegationCredential;
use crate::{ArCurve, Web3IdAttribute};
use cordon_core::base::{
    cis4_types::IssuerKey,
    contracts_common::ContractAddress,
    id::{
        id_proof_types::{AtomicStatement, AttributeInSetStatement},
        types::GlobalContext,
    },
    web3id::{
        Challenge, CredentialStatement, CredentialsInputs, Presentation, Request,
    },
};
use cordon_core::errors::{RejectCode, Rejection};
use cordon_core::hashing::Hash32;
use cordon_core::x402::RequiredStatement;
use serde_json::Value;
use std::collections::BTreeSet;

pub type DelegationPresentation = Presentation<ArCurve, Web3IdAttribute>;

fn rej(code: RejectCode, detail: impl Into<String>) -> Rejection {
    Rejection::new(code, detail)
}

/// Map a JSON `eq` value to the credential's attribute encoding.
pub fn eq_to_attribute(v: &Value) -> Result<Web3IdAttribute, Rejection> {
    match v {
        Value::Bool(b) => Ok(Web3IdAttribute::Numeric(u64::from(*b))),
        Value::Number(n) => n
            .as_u64()
            .map(Web3IdAttribute::Numeric)
            .ok_or_else(|| rej(RejectCode::StatementNotSatisfied, format!("unsupported numeric value {n}"))),
        Value::String(s) => s
            .parse()
            .map(Web3IdAttribute::String)
            .map_err(|_| rej(RejectCode::StatementNotSatisfied, format!("string value {s:?} too long"))),
        other => Err(rej(
            RejectCode::StatementNotSatisfied,
            format!("unsupported statement value {other}"),
        )),
    }
}

fn statement_for(
    req: &RequiredStatement,
) -> Result<AtomicStatement<ArCurve, String, Web3IdAttribute>, Rejection> {
    let value = eq_to_attribute(&req.eq)?;
    Ok(AtomicStatement::AttributeInSet {
        statement: AttributeInSetStatement {
            attribute_tag: req.attribute.clone(),
            set: BTreeSet::from([value]),
            _phantom: std::marker::PhantomData,
        },
    })
}

/// The Web3 ID request for a credential, challenge and required statements.
pub fn build_request(
    registry: ContractAddress,
    holder: [u8; 32],
    network: cordon_core::base::web3id::did::Network,
    challenge: &Hash32,
    required: &[RequiredStatement],
) -> Result<Request<ArCurve, Web3IdAttribute>, Rejection> {
    if required.is_empty() {
        return Err(rej(RejectCode::StatementNotSatisfied, "no statements requested"));
    }
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&holder)
        .map_err(|_| rej(RejectCode::ZkPresentationInvalid, "holder key is not a valid Ed25519 key"))?;
    let statement = required.iter().map(statement_for).collect::<Result<Vec<_>, _>>()?;
    Ok(Request {
        challenge: Challenge::new(*challenge),
        credential_statements: vec![CredentialStatement::Web3Id {
            ty: crate::credential::credential_types(),
            network,
            contract: registry,
            credential: cordon_core::base::web3id::CredentialHolderId::new(vk),
            statement,
        }],
    })
}

/// Prove the required statements from a delegation credential.
///
/// The prover refuses (`STATEMENT_NOT_SATISFIED`) when the credential does
/// not satisfy a statement, rather than producing an invalid proof.
pub fn prove(
    global: &GlobalContext<ArCurve>,
    cred: &DelegationCredential,
    holder_signer: &ed25519_dalek::SigningKey,
    challenge: &Hash32,
    required: &[RequiredStatement],
) -> Result<Value, Rejection> {
    let holder = crate::credential::holder_key(cred);
    if holder_signer.verifying_key().to_bytes() != holder {
        return Err(rej(
            RejectCode::AgentSignatureInvalid,
            "holder signing key does not match the credential holderId",
        ));
    }
    for r in required {
        let want = eq_to_attribute(&r.eq)?;
        match cred.values.get(&r.attribute) {
            Some(v) if *v == want => {}
            Some(_) => {
                return Err(rej(
                    RejectCode::StatementNotSatisfied,
                    format!("credential does not satisfy {} = {}", r.attribute, r.eq),
                ))
            }
            None => {
                return Err(rej(
                    RejectCode::StatementNotSatisfied,
                    format!("credential has no attribute {}", r.attribute),
                ))
            }
        }
    }
    let request = build_request(cred.registry, holder, cred.network, challenge, required)?;
    let presentation = request
        .prove(global, [cred.into_inputs(holder_signer)].into_iter())
        .map_err(|e| rej(RejectCode::InternalError, format!("prover failed: {e}")))?;
    serde_json::to_value(&presentation)
        .map_err(|e| rej(RejectCode::InternalError, format!("cannot encode presentation: {e}")))
}

/// What a successful verification established.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedPresentation {
    pub holder_key: String,
    pub registry: String,
    pub challenge: String,
    pub statements: Vec<String>,
}

/// Parse a presentation JSON.
pub fn parse(json: &Value) -> Result<DelegationPresentation, Rejection> {
    serde_json::from_value(json.clone())
        .map_err(|e| rej(RejectCode::ZkPresentationInvalid, format!("presentation does not parse: {e}")))
}

/// Holder key of the (single) Web3 ID credential in a presentation.
pub fn presentation_holder(p: &DelegationPresentation) -> Result<[u8; 32], Rejection> {
    let [proof] = p.verifiable_credential.as_slice() else {
        return Err(rej(
            RejectCode::ZkPresentationInvalid,
            format!("expected exactly 1 credential, found {}", p.verifiable_credential.len()),
        ));
    };
    match proof.statement() {
        CredentialStatement::Web3Id { credential, .. } => Ok(credential.public_key.to_bytes()),
        CredentialStatement::Account { .. } => Err(rej(
            RejectCode::ZkPresentationInvalid,
            "account credentials are not accepted; a CIS-4 delegation credential is required",
        )),
    }
}

/// Cryptographically verify a presentation and its binding:
///
/// 1. it parses and contains exactly one Web3 ID credential;
/// 2. `presentation_context == expected_challenge` (`INVALID_CHALLENGE`);
/// 3. the credential is from `registry` and, if given, held by
///    `expected_holder` (`ZK_PRESENTATION_INVALID`);
/// 4. the proofs verify against the issuer key (`ZK_PRESENTATION_INVALID`);
/// 5. the proven statements are exactly the required ones
///    (`STATEMENT_NOT_SATISFIED`).
///
/// The CIS-4 `credentialStatus` check is separate
/// ([`crate::cis4::credential_status`]).
pub fn verify(
    global: &GlobalContext<ArCurve>,
    json: &Value,
    expected_challenge: &Hash32,
    registry: ContractAddress,
    issuer_key: [u8; 32],
    expected_holder: Option<[u8; 32]>,
    required: &[RequiredStatement],
) -> Result<VerifiedPresentation, Rejection> {
    let p = parse(json)?;
    let holder = presentation_holder(&p)?;
    if p.presentation_context.as_ref() != expected_challenge.as_slice() {
        return Err(rej(
            RejectCode::InvalidChallenge,
            format!(
                "presentation is bound to challenge {}, expected {}",
                hex::encode(p.presentation_context.as_ref()),
                hex::encode(expected_challenge)
            ),
        ));
    }
    if let Some(h) = expected_holder {
        if h != holder {
            return Err(rej(
                RejectCode::ZkPresentationInvalid,
                format!(
                    "presentation holder {} is not the expected agent key {}",
                    hex::encode(holder),
                    hex::encode(h)
                ),
            ));
        }
    }
    let issuer_vk = ed25519_dalek::VerifyingKey::from_bytes(&issuer_key)
        .map_err(|_| rej(RejectCode::InternalError, "issuer key is not a valid Ed25519 key"))?;
    let inputs = [CredentialsInputs::Web3 {
        issuer_pk: IssuerKey::from(issuer_vk),
    }];
    let proven = p
        .verify(global, inputs.iter())
        .map_err(|e| rej(RejectCode::ZkPresentationInvalid, format!("proof verification failed: {e}")))?;
    let [CredentialStatement::Web3Id {
        contract,
        statement,
        network: _,
        ..
    }] = proven.credential_statements.as_slice()
    else {
        return Err(rej(RejectCode::ZkPresentationInvalid, "unexpected credential statements"));
    };
    if *contract != registry {
        return Err(rej(
            RejectCode::ZkPresentationInvalid,
            format!(
                "credential issued by <{},{}>, expected <{},{}>",
                contract.index, contract.subindex, registry.index, registry.subindex
            ),
        ));
    }
    let expected = required.iter().map(statement_for).collect::<Result<Vec<_>, _>>()?;
    for e in &expected {
        if !statement.contains(e) {
            return Err(rej(
                RejectCode::StatementNotSatisfied,
                format!("required statement not proven: {}", serde_json::to_string(e).unwrap_or_default()),
            ));
        }
    }
    Ok(VerifiedPresentation {
        holder_key: hex::encode(holder),
        registry: format!("<{},{}>", registry.index, registry.subindex),
        challenge: hex::encode(expected_challenge),
        statements: required.iter().map(|r| format!("{} = {}", r.attribute, r.eq)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credential::{DelegationAttributes, Issuer};
    use cordon_core::hashing::zk_challenge;
    use serde_json::json;

    fn setup() -> (GlobalContext<ArCurve>, Issuer, ed25519_dalek::SigningKey, DelegationCredential) {
        let global = GlobalContext::generate("cordon-zk-test".into());
        let issuer = Issuer {
            key: ed25519_dalek::SigningKey::from_bytes(&[9; 32]),
            registry: ContractAddress::new(7, 0),
            network: cordon_core::base::web3id::did::Network::Testnet,
            schema_url: "http://localhost:4001/schemas/cordon-delegation-v1.json".into(),
        };
        let agent = ed25519_dalek::SigningKey::from_bytes(&[2; 32]);
        let attrs = DelegationAttributes {
            principal_age_over18: true,
            principal_eu_resident: true,
            principal_not_sanctioned: true,
            mandate_id: 1,
            max_per_tx_micro: 20_000_000,
            consent_anchor_tx: "ab".repeat(32),
            vaa_anchor_tx: "cd".repeat(32),
        };
        let cred = issuer
            .issue(&global, agent.verifying_key().to_bytes(), &attrs, 0, Some(4_102_444_800_000))
            .unwrap();
        (global, issuer, agent, cred)
    }

    fn req() -> Vec<RequiredStatement> {
        vec![
            RequiredStatement { attribute: "principalAgeOver18".into(), eq: json!(true) },
            RequiredStatement { attribute: "principalEuResident".into(), eq: json!(true) },
        ]
    }

    #[test]
    fn prove_verify_and_replay() {
        let (global, issuer, agent, cred) = setup();
        let ch = zk_challenge("https://shop.example", "4Merchant", "12000000", "EUDemo", "nonce-1");
        let pres = prove(&global, &cred, &agent, &ch, &req()).unwrap();
        // Roundtrip through JSON text, as over HTTP.
        let pres: Value = serde_json::from_str(&pres.to_string()).unwrap();
        let holder = agent.verifying_key().to_bytes();
        let ok = verify(&global, &pres, &ch, issuer.registry, issuer.public_key(), Some(holder), &req()).unwrap();
        assert_eq!(ok.holder_key, hex::encode(holder));

        // Replay for another order -> INVALID_CHALLENGE.
        let other = zk_challenge("https://shop.example", "4Merchant", "12000000", "EUDemo", "nonce-2");
        let err = verify(&global, &pres, &other, issuer.registry, issuer.public_key(), Some(holder), &req()).unwrap_err();
        assert_eq!(err.code, RejectCode::InvalidChallenge);

        // Wrong issuer key -> invalid.
        let err = verify(&global, &pres, &ch, issuer.registry, [5; 32], Some(holder), &req());
        assert!(err.is_err());

        // Wrong holder -> invalid.
        let err = verify(&global, &pres, &ch, issuer.registry, issuer.public_key(), Some([1; 32]), &req()).unwrap_err();
        assert_eq!(err.code, RejectCode::ZkPresentationInvalid);

        // Requiring a statement that was not proven.
        let mut more = req();
        more.push(RequiredStatement { attribute: "principalNotSanctioned".into(), eq: json!(true) });
        let err = verify(&global, &pres, &ch, issuer.registry, issuer.public_key(), Some(holder), &more).unwrap_err();
        assert_eq!(err.code, RejectCode::StatementNotSatisfied);
    }

    #[test]
    fn prover_refuses_unsatisfied_statement() {
        let (global, _issuer, agent, cred) = setup();
        let ch = [0u8; 32];
        let bad = vec![RequiredStatement { attribute: "mandateId".into(), eq: json!("2") }];
        assert_eq!(prove(&global, &cred, &agent, &ch, &bad).unwrap_err().code, RejectCode::StatementNotSatisfied);
        let other_agent = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
        assert!(prove(&global, &cred, &other_agent, &ch, &req()).is_err());
    }

    #[test]
    fn credential_json_roundtrip() {
        let (_g, _i, _a, cred) = setup();
        let v = crate::credential::to_json(&cred).unwrap();
        let back = crate::credential::from_json(&v).unwrap();
        assert_eq!(back.values, cred.values);
        assert_eq!(back.signature, cred.signature);
    }
}
