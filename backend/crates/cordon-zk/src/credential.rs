//! The `cordon-delegation-v1` Web3 ID credential (TECH_SPEC §3.3).
//!
//! The Guardian acts as the CIS-4 issuer (in production: the Concordium
//! Agent IDP). For each mandate it commits (Pedersen, on-chain commitment
//! key) to:
//!
//! | attribute                | encoding                                    |
//! |--------------------------|---------------------------------------------|
//! | `principalAgeOver18`     | `Numeric(1)` / `Numeric(0)`                 |
//! | `principalEuResident`    | `Numeric(1)` / `Numeric(0)`                 |
//! | `principalNotSanctioned` | `Numeric(1)` / `Numeric(0)`                 |
//! | `mandateId`              | `String` (decimal)                          |
//! | `maxPerTxMicro`          | `String` (decimal)                          |
//! | `consentAnchorTx`        | `String`, first 30 hex chars of the tx hash |
//! | `vaaAnchorTx`            | `String`, first 30 hex chars of the tx hash |
//!
//! (Web3 ID string attributes are limited to 31 bytes, so transaction hashes
//! are carried as a 120-bit prefix; the full hashes live in the mandate
//! (`consent_anchor_hash` / `vaa_anchor_hash`) and in the Guardian DB.)
//!
//! The issuer signs the commitments together with the holder key (`k2`) and
//! the registry address; the secrets (values + randomness + signature) are
//! the agent's [`DelegationCredential`] from which it proves statements.

use crate::{ArCurve, Web3IdAttribute};
use anyhow::{anyhow, ensure, Context, Result};
use cordon_core::base::{
    cis4_types::{CredentialInfo, IssuerKey},
    contracts_common::{ContractAddress, Timestamp},
    id::types::GlobalContext,
    pedersen_commitment::Randomness,
    web3id::{did::Network, CredentialHolderId, SignedCommitments, Web3IdCredential},
};
use std::collections::{BTreeMap, BTreeSet};

/// A credential together with all secrets needed to prove from it.
pub type DelegationCredential = Web3IdCredential<ArCurve, Web3IdAttribute>;

pub const SCHEMA_NAME: &str = "cordon-delegation-v1";
pub const CREDENTIAL_TYPE: &str = "CordonDelegationCredential";

pub const ATTR_AGE_OVER_18: &str = "principalAgeOver18";
pub const ATTR_EU_RESIDENT: &str = "principalEuResident";
pub const ATTR_NOT_SANCTIONED: &str = "principalNotSanctioned";
pub const ATTR_MANDATE_ID: &str = "mandateId";
pub const ATTR_MAX_PER_TX: &str = "maxPerTxMicro";
pub const ATTR_CONSENT_ANCHOR: &str = "consentAnchorTx";
pub const ATTR_VAA_ANCHOR: &str = "vaaAnchorTx";

/// Length of the tx-hash prefix stored in string attributes.
pub const TX_PREFIX_LEN: usize = 30;

/// Credential type set as used in Web3 ID statements.
pub fn credential_types() -> BTreeSet<String> {
    [
        "VerifiableCredential".to_string(),
        "ConcordiumVerifiableCredential".to_string(),
        CREDENTIAL_TYPE.to_string(),
    ]
    .into_iter()
    .collect()
}

/// JSON schema of the credential (served by the Guardian at
/// `/schemas/cordon-delegation-v1.json`).
pub fn json_schema() -> serde_json::Value {
    let bool_attr = |title: &str| {
        serde_json::json!({ "title": title, "type": "integer", "minimum": 0, "maximum": 1 })
    };
    let str_attr = |title: &str| serde_json::json!({ "title": title, "type": "string", "maxLength": 31 });
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": SCHEMA_NAME,
        "name": CREDENTIAL_TYPE,
        "description": "Cordon agent delegation credential: verified principal attributes (V&A) and mandate binding",
        "type": "object",
        "properties": {
            "credentialSubject": {
                "type": "object",
                "properties": {
                    "id": { "title": "Credential subject id (agent k2 Ed25519 key)", "type": "string" },
                    "attributes": {
                        "type": "object",
                        "properties": {
                            ATTR_AGE_OVER_18: bool_attr("Principal is over 18"),
                            ATTR_EU_RESIDENT: bool_attr("Principal is an EU resident"),
                            ATTR_NOT_SANCTIONED: bool_attr("Principal nationality is not sanctioned"),
                            ATTR_MANDATE_ID: str_attr("cordon_mandate id"),
                            ATTR_MAX_PER_TX: str_attr("Mandate max per transaction (micro units)"),
                            ATTR_CONSENT_ANCHOR: str_attr("Consent register_data tx hash (30-hex prefix)"),
                            ATTR_VAA_ANCHOR: str_attr("Verify & Access VAA tx hash (30-hex prefix)"),
                        },
                        "required": [ATTR_AGE_OVER_18, ATTR_EU_RESIDENT, ATTR_NOT_SANCTIONED, ATTR_MANDATE_ID, ATTR_MAX_PER_TX, ATTR_CONSENT_ANCHOR, ATTR_VAA_ANCHOR]
                    }
                },
                "required": ["id", "attributes"]
            }
        },
        "required": ["credentialSubject"]
    })
}

/// The attribute values of a delegation credential.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelegationAttributes {
    pub principal_age_over18: bool,
    pub principal_eu_resident: bool,
    pub principal_not_sanctioned: bool,
    pub mandate_id: u64,
    pub max_per_tx_micro: u64,
    /// Full hex hash; truncated to [`TX_PREFIX_LEN`] in the credential.
    pub consent_anchor_tx: String,
    /// Full hex hash; truncated to [`TX_PREFIX_LEN`] in the credential.
    pub vaa_anchor_tx: String,
}

fn str_attr(s: &str) -> Result<Web3IdAttribute> {
    Ok(Web3IdAttribute::String(
        s.parse().map_err(|_| anyhow!("attribute value {s:?} longer than 31 bytes"))?,
    ))
}

fn tx_prefix(h: &str) -> String {
    h.trim().to_ascii_lowercase().chars().take(TX_PREFIX_LEN).collect()
}

impl DelegationAttributes {
    pub fn to_values(&self) -> Result<BTreeMap<String, Web3IdAttribute>> {
        let b = |v: bool| Web3IdAttribute::Numeric(u64::from(v));
        let mut m = BTreeMap::new();
        m.insert(ATTR_AGE_OVER_18.to_string(), b(self.principal_age_over18));
        m.insert(ATTR_EU_RESIDENT.to_string(), b(self.principal_eu_resident));
        m.insert(ATTR_NOT_SANCTIONED.to_string(), b(self.principal_not_sanctioned));
        m.insert(ATTR_MANDATE_ID.to_string(), str_attr(&self.mandate_id.to_string())?);
        m.insert(ATTR_MAX_PER_TX.to_string(), str_attr(&self.max_per_tx_micro.to_string())?);
        m.insert(ATTR_CONSENT_ANCHOR.to_string(), str_attr(&tx_prefix(&self.consent_anchor_tx))?);
        m.insert(ATTR_VAA_ANCHOR.to_string(), str_attr(&tx_prefix(&self.vaa_anchor_tx))?);
        Ok(m)
    }
}

/// The CIS-4 issuer (the Guardian's issuer key).
pub struct Issuer {
    pub key: ed25519_dalek::SigningKey,
    pub registry: ContractAddress,
    pub network: Network,
    pub schema_url: String,
}

impl Issuer {
    pub fn public_key(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    /// Issue a credential for `holder` (the agent's `k2` public key).
    pub fn issue(
        &self,
        global: &GlobalContext<ArCurve>,
        holder: [u8; 32],
        attributes: &DelegationAttributes,
        valid_from_ms: u64,
        valid_until_ms: Option<u64>,
    ) -> Result<DelegationCredential> {
        let holder_vk = ed25519_dalek::VerifyingKey::from_bytes(&holder)
            .context("holder key is not a valid Ed25519 public key")?;
        let holder_id = CredentialHolderId::new(holder_vk);
        let values = attributes.to_values()?;
        let mut rng = rand::thread_rng();
        let randomness: BTreeMap<String, Randomness<ArCurve>> = values
            .keys()
            .map(|k| (k.clone(), Randomness::generate(&mut rng)))
            .collect();
        let signed = SignedCommitments::from_secrets(
            global,
            &values,
            &randomness,
            &holder_id,
            &self.key,
            self.registry,
        )
        .ok_or_else(|| anyhow!("attribute and randomness keys differ"))?;
        let to_dt = |ms: u64| {
            chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms as i64)
                .ok_or_else(|| anyhow!("timestamp {ms} out of range"))
        };
        Ok(Web3IdCredential {
            holder_id,
            network: self.network,
            registry: self.registry,
            credential_type: credential_types(),
            credential_schema: self.schema_url.clone(),
            issuer_key: IssuerKey::from(self.key.verifying_key()),
            valid_from: to_dt(valid_from_ms)?,
            valid_until: valid_until_ms.map(to_dt).transpose()?,
            values,
            randomness,
            signature: signed.signature,
        })
    }
}

/// The public `CredentialInfo` registered in the CIS-4 contract.
pub fn credential_info(cred: &DelegationCredential, metadata_url: &str) -> CredentialInfo {
    CredentialInfo {
        holder_id: cred.holder_id.clone(),
        holder_revocable: false,
        valid_from: Timestamp::from_timestamp_millis(cred.valid_from.timestamp_millis().max(0) as u64),
        valid_until: cred
            .valid_until
            .map(|d| Timestamp::from_timestamp_millis(d.timestamp_millis().max(0) as u64)),
        metadata_url: crate::cis4::metadata_url(metadata_url, None),
    }
}

/// Holder key bytes of a credential.
pub fn holder_key(cred: &DelegationCredential) -> [u8; 32] {
    cred.holder_id.public_key.to_bytes()
}

/// Serialize a credential (with secrets) for storage.
pub fn to_json(cred: &DelegationCredential) -> Result<serde_json::Value> {
    Ok(serde_json::to_value(cred)?)
}

pub fn from_json(v: &serde_json::Value) -> Result<DelegationCredential> {
    let cred: DelegationCredential =
        serde_json::from_value(v.clone()).context("invalid stored delegation credential")?;
    ensure!(cred.credential_type.contains(CREDENTIAL_TYPE), "not a Cordon delegation credential");
    Ok(cred)
}

/// Public (secret-free) view of a credential for APIs.
pub fn public_view(cred: &DelegationCredential) -> serde_json::Value {
    serde_json::json!({
        "holderId": hex::encode(holder_key(cred)),
        "issuer": format!("<{},{}>", cred.registry.index, cred.registry.subindex),
        "issuerKey": cred.issuer_key.to_string(),
        "credentialType": cred.credential_type,
        "credentialSchema": cred.credential_schema,
        "validFrom": cred.valid_from.to_rfc3339(),
        "validUntil": cred.valid_until.map(|d| d.to_rfc3339()),
        "network": cred.network.to_string(),
        "attributeNames": cred.values.keys().collect::<Vec<_>>(),
    })
}
