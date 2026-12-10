//! Verify & Access (V&A) adapter: VRA → VAR → VAA.
//!
//! Uses the official Concordium V1 verification-request types
//! (`concordium_base::web3id::v1::anchor`) so every artefact is in the
//! format the Concordium ID App and auditors expect:
//!
//! 1. [`request_data`] builds a `ConcordiumVerificationRequestDataV1` for
//!    the principal statements (18+, EU resident, not sanctioned) bound to a
//!    fresh nonce and the session id;
//! 2. its `CCDVRA` anchor ([`vra_payload`]) is registered on chain with
//!    `register_data`, and the resulting `ConcordiumVerificationRequestV1`
//!    ([`verification_request`]) is what the dashboard hands to the ID App
//!    (QR / deeplink via WalletConnect);
//! 3. the ID App answers with a `VerifiablePresentationV1`, verified against
//!    the anchored request and the chain (`verify_on_node`, live node only);
//! 4. the Verification Audit Record (VAR, kept off-chain) is hashed into a
//!    `CCDVAA` anchor ([`vaa_payload`]) registered on chain.
//!
//! **Demo attestation.** Without a live node (or without an ID App in an
//! automated E2E run) a session can be completed by an explicit, labelled
//! attestation ([`demo_vaa_payload`]): the VRA and VAA are still real
//! `register_data` anchors in the official CBOR format, but the anchor's
//! public info carries `mode = "demo-attestation"` and no presentation is
//! recorded. This is TECH_SPEC spike S5's documented fallback and is never
//! silently substituted for a real verification.

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, NaiveDate};
use cordon_core::base::{
    common::cbor,
    hashes::{self, TransactionHash},
    id::{
        constants::AttributeKind,
        id_proof_types::{AttributeInRangeStatement, AttributeInSetStatement, AttributeNotInSetStatement},
        types::AttributeTag,
    },
    web3id::{
        did::Network,
        v1::anchor::{
            IdentityCredentialType, IdentityProviderDid, LabeledContextProperty, Nonce,
            PresentationVerificationResult, RequestedIdentitySubjectClaimsBuilder,
            RequestedStatement, UnfilledContextInformationBuilder, VerifiablePresentationV1,
            VerificationAuditAnchor, VerificationAuditRecord, VerificationRequest,
            VerificationRequestData, VerificationRequestDataBuilder,
        },
        Web3IdAttribute,
    },
};
use cordon_core::hashing::Hash32;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::str::FromStr;

/// EU member states (ISO 3166-1 alpha-2) accepted as `countryOfResidence`.
pub const EU_COUNTRIES: [&str; 27] = [
    "AT", "BE", "BG", "HR", "CY", "CZ", "DK", "EE", "FI", "FR", "DE", "GR", "HU", "IE", "IT",
    "LV", "LT", "LU", "MT", "NL", "PL", "PT", "RO", "SK", "SI", "ES", "SE",
];

/// Demo sanctions policy: nationalities under comprehensive EU/UN
/// sanctions regimes. A production deployment loads this list from its
/// compliance provider.
pub const SANCTIONED_NATIONALITIES: [&str; 6] = ["BY", "CU", "IR", "KP", "RU", "SY"];

/// The principal statements Cordon requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VaStatement {
    Age18,
    EuResident,
    NotSanctioned,
}

impl VaStatement {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "age18" | "ageOver18" | "principalAgeOver18" => Ok(Self::Age18),
            "eu" | "euResident" | "principalEuResident" => Ok(Self::EuResident),
            "notSanctioned" | "principalNotSanctioned" => Ok(Self::NotSanctioned),
            other => Err(anyhow!("unknown V&A statement {other:?} (expected age18, eu, notSanctioned)")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Age18 => "age18",
            Self::EuResident => "eu",
            Self::NotSanctioned => "notSanctioned",
        }
    }

    /// Name of the delegation-credential attribute this statement backs.
    pub fn credential_attribute(&self) -> &'static str {
        match self {
            Self::Age18 => crate::credential::ATTR_AGE_OVER_18,
            Self::EuResident => crate::credential::ATTR_EU_RESIDENT,
            Self::NotSanctioned => crate::credential::ATTR_NOT_SANCTIONED,
        }
    }
}

pub fn parse_statements(list: &[String]) -> Result<Vec<VaStatement>> {
    let set: BTreeSet<VaStatement> = list.iter().map(|s| VaStatement::parse(s)).collect::<Result<_>>()?;
    anyhow::ensure!(!set.is_empty(), "at least one statement is required");
    Ok(set.into_iter().collect())
}

/// Verifier policy.
#[derive(Debug, Clone)]
pub struct VaPolicy {
    pub network: Network,
    /// Identity providers whose credentials are accepted.
    pub identity_providers: Vec<u32>,
    /// `ResourceID` context (the verifier's origin).
    pub resource_id: String,
}

fn attr(s: &str) -> Web3IdAttribute {
    Web3IdAttribute::String(AttributeKind::from_str(s).expect("short attribute value"))
}

fn tag(name: &str) -> AttributeTag {
    AttributeTag::from_str(name).expect("standard attribute tag")
}

fn ymd(d: NaiveDate) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

/// Requested identity statement for one Cordon statement, evaluated at
/// `today`.
pub fn requested_statement(s: VaStatement, today: NaiveDate) -> RequestedStatement<AttributeTag> {
    match s {
        VaStatement::Age18 => {
            // dob ∈ [1800-01-01, today − 18y + 1d)
            let limit = today
                .with_year(today.year() - 18)
                .unwrap_or_else(|| NaiveDate::from_ymd_opt(today.year() - 18, 2, 28).unwrap())
                .succ_opt()
                .unwrap();
            RequestedStatement::AttributeInRange(AttributeInRangeStatement {
                attribute_tag: tag("dob"),
                lower: attr("18000101"),
                upper: attr(&ymd(limit)),
                _phantom: std::marker::PhantomData,
            })
        }
        VaStatement::EuResident => RequestedStatement::AttributeInSet(AttributeInSetStatement {
            attribute_tag: tag("countryOfResidence"),
            set: EU_COUNTRIES.iter().map(|c| attr(c)).collect(),
            _phantom: std::marker::PhantomData,
        }),
        VaStatement::NotSanctioned => RequestedStatement::AttributeNotInSet(AttributeNotInSetStatement {
            attribute_tag: tag("nationality"),
            set: SANCTIONED_NATIONALITIES.iter().map(|c| attr(c)).collect(),
            _phantom: std::marker::PhantomData,
        }),
    }
}

/// What the ID App shows the person it asks.
pub const CONTEXT_STRING: &str = "Cordon: the principal behind an agent's allowance";

/// Build the verification request data of a session. `connection_id` is the
/// WalletConnect topic the request is sent over: the ID App refuses a request
/// bound to another connection.
pub fn request_data(
    statements: &[VaStatement],
    nonce: [u8; 32],
    connection_id: &str,
    policy: &VaPolicy,
    today: NaiveDate,
) -> VerificationRequestData {
    let context = UnfilledContextInformationBuilder::new_simple(
        Nonce(nonce),
        connection_id.to_string(),
        policy.resource_id.clone(),
    )
    .given(LabeledContextProperty::ContextString(CONTEXT_STRING.to_string()))
    .build();
    let claims = RequestedIdentitySubjectClaimsBuilder::new()
        .sources([IdentityCredentialType::IdentityCredential, IdentityCredentialType::AccountCredential])
        .issuers(policy.identity_providers.iter().map(|ip| IdentityProviderDid::new(*ip, policy.network)))
        .statements(statements.iter().map(|s| requested_statement(*s, today)))
        .build();
    VerificationRequestDataBuilder::new(context).subject_claim(claims).build()
}

/// `register_data` payload of the `CCDVRA` anchor.
pub fn vra_payload(data: &VerificationRequestData) -> Result<Vec<u8>> {
    let anchor = data.to_anchor(None);
    let bytes = cbor::cbor_encode(&anchor).map_err(|e| anyhow!("CBOR VRA: {e}"))?;
    anyhow::ensure!(bytes.len() <= 256, "VRA anchor exceeds register_data limit");
    Ok(bytes)
}

/// The verification request handed to the ID App, once the VRA is anchored.
pub fn verification_request(data: &VerificationRequestData, vra_tx: &Hash32) -> VerificationRequest {
    VerificationRequest {
        context: data.context.clone(),
        subject_claims: data.subject_claims.clone(),
        anchor_transaction_hash: TransactionHash::new(*vra_tx),
    }
}

/// The presentation as the ID App answers it: the JSON itself, or wrapped in
/// `verifiablePresentationJson`, either as an object or as a string.
pub fn parse_presentation(v: &Value) -> Result<VerifiablePresentationV1> {
    let v = v.get("verifiablePresentationJson").unwrap_or(v);
    let v = match v {
        Value::String(s) => serde_json::from_str(s).context("verifiablePresentationJson is not JSON")?,
        other => other.clone(),
    };
    serde_json::from_value(v).context("invalid VerifiablePresentationV1")
}

/// The VAR (kept off-chain by the verifier).
pub fn audit_record(
    session_id: &str,
    request: VerificationRequest,
    presentation: VerifiablePresentationV1,
) -> VerificationAuditRecord {
    VerificationAuditRecord::new(session_id.to_string(), request, presentation)
}

/// `register_data` payload of the `CCDVAA` anchor of a VAR.
pub fn vaa_payload(record: &VerificationAuditRecord) -> Result<Vec<u8>> {
    let bytes = cbor::cbor_encode(&record.to_anchor(None)).map_err(|e| anyhow!("CBOR VAA: {e}"))?;
    anyhow::ensure!(bytes.len() <= 256, "VAA anchor exceeds register_data limit");
    Ok(bytes)
}

/// The demo-attestation VAR (no presentation; explicitly labelled).
pub fn demo_audit_record(
    session_id: &str,
    request: &VerificationRequest,
    principal: &str,
    statements: &[VaStatement],
    attested_at_ms: u64,
) -> Value {
    json!({
        "type": "CordonDemoVerificationAuditRecord",
        "version": 1,
        "id": session_id,
        "mode": "demo-attestation",
        "principalAccount": principal,
        "statements": statements.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        "request": serde_json::to_value(request).unwrap_or(Value::Null),
        "attestedAt": attested_at_ms,
    })
}

/// `CCDVAA` anchor of a demo-attestation VAR. Public info:
/// `{"mode": "demo-attestation"}`.
pub fn demo_vaa_payload(var: &Value) -> Result<Vec<u8>> {
    let digest = cordon_core::hashing::sha256(cordon_core::hashing::canonical_json(var).as_bytes());
    let mut public = HashMap::new();
    public.insert("mode".to_string(), cbor::value::Value::Text("demo-attestation".into()));
    let anchor = VerificationAuditAnchor {
        r#type: "CCDVAA".to_string(),
        version: 1,
        hash: hashes::Hash::new(digest),
        public: Some(public),
    };
    let bytes = cbor::cbor_encode(&anchor).map_err(|e| anyhow!("CBOR VAA: {e}"))?;
    anyhow::ensure!(bytes.len() <= 256, "VAA anchor exceeds register_data limit");
    Ok(bytes)
}

/// Attributes established by a successful verification, keyed by the
/// delegation-credential attribute names.
pub fn verified_attributes(statements: &[VaStatement]) -> Value {
    let mut m = serde_json::Map::new();
    for s in statements {
        m.insert(s.credential_attribute().to_string(), Value::Bool(true));
    }
    Value::Object(m)
}

/// Verify a presentation against its anchored request on a live node
/// (official SDK lookups: VRA transaction, credential material, validity).
pub async fn verify_on_node(
    client: &mut cordon_core::sdk::v2::Client,
    network: Network,
    request: &VerificationRequest,
    presentation: &VerifiablePresentationV1,
) -> Result<PresentationVerificationResult> {
    use cordon_core::base::web3id::v1::anchor::{verify_presentation_with_request_anchor, VerificationContext};
    use cordon_core::sdk::v2::BlockIdentifier;
    use cordon_core::sdk::web3id::v1 as sdkv1;
    let global = client
        .get_cryptographic_parameters(BlockIdentifier::LastFinal)
        .await?
        .response;
    let block = client.get_block_info(BlockIdentifier::LastFinal).await?.response;
    let anchor = sdkv1::lookup_request_anchor(client, request)
        .await
        .map_err(|e| anyhow!("VRA lookup: {e}"))?;
    let material =
        sdkv1::lookup_verification_materials_and_validity(client, BlockIdentifier::LastFinal, presentation)
            .await
            .map_err(|e| anyhow!("credential material lookup: {e}"))?;
    let ctx = VerificationContext {
        network,
        validity_time: block.block_slot_time,
    };
    Ok(verify_presentation_with_request_anchor(&global, &ctx, request, presentation, &anchor, &material))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> VaPolicy {
        VaPolicy {
            network: Network::Testnet,
            identity_providers: vec![0, 1, 2, 3],
            resource_id: "http://localhost:4001".into(),
        }
    }

    #[test]
    fn vra_and_vaa_fit_register_data() {
        let st = parse_statements(&["age18".into(), "eu".into(), "notSanctioned".into(), "eu".into()]).unwrap();
        assert_eq!(st.len(), 3);
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let data = request_data(&st, [7; 32], "sess-1", &policy(), today);
        let vra = vra_payload(&data).unwrap();
        assert!(vra.len() <= 256);
        let req = verification_request(&data, &[1; 32]);
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["type"], "ConcordiumVerificationRequestV1");
        // The fields the ID App reads, as in the JS SDK's VerificationRequestV1 fixture.
        let given = json["context"]["given"].as_array().unwrap();
        let label = |l: &str| given.iter().find(|g| g["label"] == l).map(|g| g["context"].clone());
        assert_eq!(label("ConnectionID"), Some(json!("sess-1")));
        assert_eq!(label("ContextString"), Some(json!(CONTEXT_STRING)));
        assert_eq!(json["context"]["requested"], json!(["BlockHash"]));
        assert_eq!(json["subjectClaims"][0]["source"], json!(["identityCredential", "accountCredential"]));
        assert_eq!(json["transactionRef"], json!(hex::encode([1u8; 32])));
        let var = demo_audit_record("sess-1", &req, "4Principal", &st, 1);
        let vaa = demo_vaa_payload(&var).unwrap();
        assert!(vaa.len() <= 256);
        let attrs = verified_attributes(&st);
        assert_eq!(attrs["principalAgeOver18"], true);
    }

    #[test]
    fn age_limit_is_18_years() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let RequestedStatement::AttributeInRange(r) = requested_statement(VaStatement::Age18, today) else {
            panic!()
        };
        assert_eq!(r.upper.to_string(), "20081206");
        assert!(VaStatement::parse("ethereum").is_err());
    }

    /// The presentation of the JS SDK's `VerificationAuditRecordV1` fixture
    /// (concordium-node-sdk-js, Apache-2.0), in the three forms an ID App answer
    /// may take.
    #[test]
    fn reads_the_id_apps_presentation() {
        let raw: Value = serde_json::from_str(include_str!("../tests/fixtures/presentation-v1.json")).unwrap();
        let parsed = parse_presentation(&raw).unwrap();
        let wrapped = parse_presentation(&json!({ "verifiablePresentationJson": raw })).unwrap();
        let text = parse_presentation(&json!({ "verifiablePresentationJson": raw.to_string() })).unwrap();
        assert_eq!(serde_json::to_value(&wrapped).unwrap(), serde_json::to_value(&parsed).unwrap());
        assert_eq!(serde_json::to_value(&text).unwrap(), serde_json::to_value(&parsed).unwrap());
        assert!(parse_presentation(&json!({ "verifiablePresentationJson": "{" })).is_err());
    }
}
