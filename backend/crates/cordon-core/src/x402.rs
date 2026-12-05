//! x402 v2 types for the `exact` scheme on Concordium with the
//! `cordonMandate` extension (TECH_SPEC §3.4).

use crate::errors::{RejectCode, Rejection};
use crate::tx::SignedTransactionJson;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const X402_VERSION: u32 = 2;
pub const SCHEME_EXACT: &str = "exact";
pub const EXTENSION_NAME: &str = "cordonMandate";

/// The body of a `402 Payment Required` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRequired {
    pub x402_version: u32,
    /// Raw entries: kept as JSON so `reqHash` is computed over exactly what
    /// the merchant sent.
    pub accepts: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One `accepts[]` entry of the `exact` scheme (typed view).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExactRequirement {
    pub scheme: String,
    pub network: String,
    /// Amount in the token's smallest unit, decimal string.
    pub amount: String,
    /// PLT token id (e.g. `EUDemo`).
    pub asset: String,
    pub pay_to: String,
    #[serde(default = "default_timeout")]
    pub max_timeout_seconds: u64,
    /// Optional resource URL (x402 v1 placed it in the requirement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(default)]
    pub extra: ExactExtra,
}

fn default_timeout() -> u64 {
    60
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExactExtra {
    /// Sponsor account of the facilitator (V1 sponsored transaction).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee_payer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cordon_mandate: Option<CordonMandateExt>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CordonMandateExt {
    /// Base58Check CIS-2 token address of the merchant's CIS-8004 badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merchant_badge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merchant_token_id: Option<u64>,
    /// Single scope bit of this purchase (1 = data, 2 = regulated goods, 4 = compute).
    #[serde(default)]
    pub scope_bit: u64,
    /// 32 hex chars, fresh per order (ZK anti-replay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub challenge_nonce: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_statements: Vec<RequiredStatement>,
    /// Origin bound into the ZK challenge. Defaults to the resource origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merchant_origin: Option<String>,
}

/// `{ "attribute": "principalAgeOver18", "eq": true }`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RequiredStatement {
    pub attribute: String,
    pub eq: Value,
}

impl ExactRequirement {
    pub fn from_value(v: &Value) -> Result<Self, Rejection> {
        serde_json::from_value(v.clone()).map_err(|e| {
            Rejection::new(
                RejectCode::RequirementsMismatch,
                format!("malformed payment requirements: {e}"),
            )
        })
    }

    pub fn amount_u64(&self) -> Result<u64, Rejection> {
        self.amount.parse::<u64>().map_err(|_| {
            Rejection::new(
                RejectCode::RequirementsMismatch,
                format!("amount {:?} is not a u64 decimal string", self.amount),
            )
        })
    }

    pub fn mandate_ext(&self) -> Option<&CordonMandateExt> {
        self.extra.cordon_mandate.as_ref()
    }

    /// Origin bound into the ZK challenge: explicit `merchantOrigin`, else the
    /// origin of the resource URL.
    pub fn merchant_origin(&self, resource_url: Option<&str>) -> Option<String> {
        if let Some(o) = self.mandate_ext().and_then(|m| m.merchant_origin.clone()) {
            return Some(o);
        }
        self.resource
            .as_deref()
            .or(resource_url)
            .map(crate::hashing::url_origin)
    }
}

/// Extract the selected `accepts` entry from whatever the caller sent: a full
/// `402` body (`{x402Version, accepts:[…]}`), or a single requirement.
pub fn select_requirement(v: &Value) -> Result<(Value, Option<String>), Rejection> {
    let resource_url = v
        .get("resource")
        .and_then(|r| r.get("url").and_then(Value::as_str).or(r.as_str()))
        .map(str::to_string);
    if let Some(accepts) = v.get("accepts") {
        let first = accepts
            .as_array()
            .and_then(|a| {
                a.iter()
                    .find(|e| e.get("scheme").and_then(Value::as_str) == Some(SCHEME_EXACT))
            })
            .cloned()
            .ok_or_else(|| {
                Rejection::new(RejectCode::RequirementsMismatch, "no `exact` entry in accepts[]")
            })?;
        Ok((first, resource_url))
    } else if v.is_object() {
        Ok((v.clone(), resource_url))
    } else {
        Err(Rejection::new(
            RejectCode::RequirementsMismatch,
            "paymentRequirements must be an object",
        ))
    }
}

/// `X-PAYMENT` header payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentPayload {
    pub x402_version: u32,
    /// Exact copy of the `accepts[]` entry being paid.
    pub accepted: Value,
    pub payload: ExactCcdPayload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExactCcdPayload {
    pub signed_transaction: SignedTransactionJson,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cordon_proof: Option<CordonProof>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CordonProof {
    pub mandate_id: u64,
    /// 64 hex chars.
    pub decision_id: String,
    /// Ed25519 public key of the agent (`k2`) = CIS-4 holder id, 64 hex chars.
    pub cis4_holder_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zk_presentation: Option<Value>,
}

impl PaymentPayload {
    /// Decode the base64 `X-PAYMENT` header.
    pub fn from_header(header: &str) -> anyhow::Result<Self> {
        let raw = base64::engine::general_purpose::STANDARD.decode(header.trim())?;
        Ok(serde_json::from_slice(&raw)?)
    }

    /// Encode as a base64 `X-PAYMENT` header value.
    pub fn to_header(&self) -> String {
        base64::engine::general_purpose::STANDARD
            .encode(serde_json::to_vec(self).expect("payload serializes"))
    }
}

/// Body of the facilitator's `/verify` and `/settle`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FacilitatorRequest {
    pub payment_payload: PaymentPayload,
    pub payment_requirements: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResponse {
    pub is_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SettleResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction: Option<String>,
    pub network: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explorer_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_spec_example() {
        let body = json!({
          "x402Version": 2,
          "accepts": [{
              "scheme": "exact",
              "network": "ccd:4221332d34e1694168c2a0c0b3fd0f27",
              "amount": "12000000",
              "asset": "EUDemo",
              "payTo": "4MerchantWalletBase58",
              "maxTimeoutSeconds": 60,
              "extra": {
                "feePayer": "3CordonSponsorBase58",
                "cordonMandate": {
                  "merchantBadge": "Mf22soLh1NuZYFgBK8iSs",
                  "merchantTokenId": 1822,
                  "scopeBit": 2,
                  "challengeNonce": "00112233445566778899aabbccddeeff",
                  "requiredStatements": [
                    { "attribute": "principalAgeOver18", "eq": true },
                    { "attribute": "principalEuResident", "eq": true }
                  ]
                }
              }
          }],
          "resource": { "url": "http://localhost:4010/merchant-b/wine" }
        });
        let (sel, url) = select_requirement(&body).unwrap();
        let r = ExactRequirement::from_value(&sel).unwrap();
        assert_eq!(r.amount_u64().unwrap(), 12_000_000);
        let ext = r.mandate_ext().unwrap();
        assert_eq!(ext.scope_bit, 2);
        assert_eq!(ext.required_statements.len(), 2);
        assert_eq!(url.as_deref(), Some("http://localhost:4010/merchant-b/wine"));
        assert_eq!(r.merchant_origin(url.as_deref()).unwrap(), "http://localhost:4010");
        // A single requirement is accepted as-is.
        let (sel2, _) = select_requirement(&sel).unwrap();
        assert_eq!(sel2, sel);
    }
}
