//! Agent-side helpers (what `cordon-mcp` does in TypeScript): build the
//! V1 sponsored `TokenUpdate` for an x402 `402` answer, sign it with `k2`,
//! and wrap the co-signed transaction into an `X-PAYMENT` payload. Used by
//! the CLI, the dev simulator and the tests.

use anyhow::{anyhow, Context, Result};
use cordon_core::address::{fmt_account, parse_account};
use cordon_core::base::contracts_common::AccountAddress;
use cordon_core::hashing::{decision_id, intent_hash, req_hash, Hash32};
use cordon_core::memo::CordonMemo;
use cordon_core::tx::{build_token_transfer, IndexedKey, ParsedTx, SignedTransactionJson};
use cordon_core::x402::{select_requirement, CordonProof, ExactCcdPayload, ExactRequirement, PaymentPayload, X402_VERSION};
use serde_json::{json, Value};

/// A k2-signed payment, ready for `POST /api/cosign`.
#[derive(Debug, Clone)]
pub struct PaymentDraft {
    pub mandate_id: u64,
    pub tx: ParsedTx,
    /// The `accepts[]` entry being paid.
    pub accepted: Value,
    pub requirement: ExactRequirement,
    pub resource: Option<Value>,
    pub resource_url: Option<String>,
    pub req_hash: Hash32,
    pub decision_id: Hash32,
    pub intent_hash: Hash32,
    pub amount: u64,
    pub pay_to: AccountAddress,
    pub sponsor: AccountAddress,
}

impl PaymentDraft {
    /// Body of `POST /api/cosign`.
    pub fn cosign_request(&self, payment_required: &Value, zk_presentation: Option<Value>) -> Value {
        let scope = self.requirement.mandate_ext().map(|e| e.scope_bit);
        json!({
            "mandateId": self.mandate_id,
            "paymentRequirements": payment_required,
            "partialSignedTx": self.tx.to_json(),
            "scopeBit": scope,
            "zkPresentation": zk_presentation,
            "resourceUrl": self.resource_url,
        })
    }

    /// Body of `POST /api/zk/prove` for this payment (when the merchant
    /// requires statements).
    pub fn prove_request(&self, holder_hex: &str) -> Option<Value> {
        let ext = self.requirement.mandate_ext()?;
        if ext.required_statements.is_empty() {
            return None;
        }
        let origin = self.requirement.merchant_origin(self.resource_url.as_deref()).unwrap_or_default();
        Some(json!({
            "cis4HolderKey": holder_hex,
            "merchantOrigin": origin,
            "payTo": self.requirement.pay_to,
            "amount": self.requirement.amount,
            "asset": self.requirement.asset,
            "challengeNonce": ext.challenge_nonce.clone().unwrap_or_default(),
            "requiredStatements": ext.required_statements,
        }))
    }

    pub fn intent_hash_hex(&self) -> String {
        hex::encode(self.intent_hash)
    }
}

/// Build and `k2`-sign the transfer for a `402` answer (or a single
/// requirement). `expiry_secs` is absolute (unix seconds).
#[allow(clippy::too_many_arguments)]
pub fn draft_payment(
    payment_required: &Value,
    lock: AccountAddress,
    nonce: u64,
    expiry_secs: u64,
    mandate_id: u64,
    decimals: u8,
    k2: &IndexedKey,
) -> Result<PaymentDraft> {
    let (accepted, resource_url) = select_requirement(payment_required).map_err(|r| anyhow!(r.reason()))?;
    let requirement = ExactRequirement::from_value(&accepted).map_err(|r| anyhow!(r.reason()))?;
    let amount = requirement.amount_u64().map_err(|r| anyhow!(r.reason()))?;
    let pay_to = parse_account(&requirement.pay_to).context("payTo")?;
    let sponsor = parse_account(
        requirement
            .extra
            .fee_payer
            .as_deref()
            .ok_or_else(|| anyhow!("requirements carry no extra.feePayer"))?,
    )
    .context("feePayer")?;
    let rh = req_hash(&accepted);
    let did = decision_id(&fmt_account(&lock), nonce, mandate_id, &rh);
    let memo = CordonMemo::new(mandate_id, rh, did);
    let mut tx = build_token_transfer(
        lock,
        2,
        nonce,
        expiry_secs,
        &requirement.asset,
        decimals,
        amount,
        pay_to,
        Some(&memo),
        Some((sponsor, 1)),
    )?;
    tx.sign_sender(&[k2]);
    let ih = intent_hash(mandate_id, &pay_to, &requirement.asset, amount, &rh);
    Ok(PaymentDraft {
        mandate_id,
        tx,
        resource: payment_required.get("resource").cloned(),
        resource_url,
        accepted,
        requirement,
        req_hash: rh,
        decision_id: did,
        intent_hash: ih,
        amount,
        pay_to,
        sponsor,
    })
}

/// The `X-PAYMENT` payload from a draft and the Guardian's `200` answer.
pub fn payment_payload(
    draft: &PaymentDraft,
    cosign_body: &Value,
    holder_hex: &str,
    zk_presentation: Option<Value>,
) -> Result<PaymentPayload> {
    let signed: SignedTransactionJson = match cosign_body.get("signedTransaction") {
        Some(v) => serde_json::from_value(v.clone()).context("signedTransaction")?,
        None => {
            // Merge the Guardian's k3 signature ourselves.
            let sig = cosign_body
                .get("guardianSigHex")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("cosign answer has neither signedTransaction nor guardianSigHex"))?;
            let mut tx = draft.tx.clone();
            tx.add_sender_signature(0, 3, hex::decode(sig)?);
            tx.to_json()
        }
    };
    Ok(PaymentPayload {
        x402_version: X402_VERSION,
        accepted: draft.accepted.clone(),
        payload: ExactCcdPayload {
            signed_transaction: signed,
            cordon_proof: Some(CordonProof {
                mandate_id: draft.mandate_id,
                decision_id: hex::encode(draft.decision_id),
                cis4_holder_key: holder_hex.to_string(),
                zk_presentation,
            }),
        },
        resource: draft.resource.clone(),
    })
}
