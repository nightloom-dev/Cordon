//! Strict codec for the only transaction the Guardian will ever co-sign:
//! a V1 (optionally sponsored) `TokenUpdate` (payload tag 27) carrying
//! exactly one PLT `transfer` with the Cordon CBOR memo.
//!
//! Two interchangeable wire forms are accepted:
//!
//! * **JSON** (`SignedTransactionJson`, TECH_SPEC §3.4). For a byte-exact
//!   sign-hash the producer should include `header.energyAmount` and
//!   `payload.operationsCborHex`; when absent they are derived with
//!   `concordium-base` (`construct::token_update_operations` → `extend` →
//!   `add_sponsor`).
//! * **Binary**: `serializedHex` = `AccountTransactionV1` serialization
//!   (signatures ‖ header ‖ payload), as produced by `@concordium/web-sdk`.
//!   Any payload type parses here, so forbidden types (e.g.
//!   `UpdateCredentialKeys`) are *recognised* and refused by name.

use crate::base::{
    base::{Energy, Nonce},
    common::{
        self,
        types::{
            CredentialIndex, KeyIndex, Signature, TransactionSignature, TransactionSignaturesV1,
            TransactionTime,
        },
        Deserial,
    },
    contracts_common::AccountAddress,
    protocol_level_tokens::{
        operations, CborMemo, RawCbor, TokenAmount, TokenId, TokenOperation, TokenOperations,
        TokenOperationsPayload,
    },
    transactions::{
        compute_transaction_sign_hash_v1, construct, AccountTransactionV1, BlockItem,
        EncodedPayload, Memo, Payload, PayloadLike, TransactionHeaderV1,
    },
};
use crate::errors::{RejectCode, Rejection};
use crate::hashing::Hash32;
use crate::memo::CordonMemo;
use anyhow::{anyhow, Context};
use ed25519_dalek::{Signer as _, Verifier as _};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Serialization tag of `Payload::TokenUpdate` in a transaction payload.
pub const TOKEN_UPDATE_PAYLOAD_TAG: u8 = 27;

// ---------------------------------------------------------------------------
// JSON form
// ---------------------------------------------------------------------------

/// `{ "0": { "2": "<sig hex>", "3": "<sig hex>" } }`
pub type SignatureMapJson = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SignedTransactionJson {
    #[serde(default = "one")]
    pub version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<TxHeaderJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<TxPayloadJson>,
    #[serde(default)]
    pub signatures: TxSignaturesJson,
    /// Alternative binary form: hex of the serialized `AccountTransactionV1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serialized_hex: Option<String>,
}

fn one() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TxHeaderJson {
    pub sender: String,
    pub nonce: u64,
    /// Seconds since the Unix epoch.
    pub expiry: u64,
    /// Energy for executing the payload (the SDK's `executionEnergyAmount`).
    /// The header's energy adds the size and signature cost to it
    /// ([`v1_base_energy`]). Computed from the payload when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_energy_amount: Option<u64>,
    /// Number of sender signatures the energy is budgeted for (2 for a Lock Account).
    pub num_signatures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<SponsorJson>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SponsorJson {
    /// The sponsor's account (`address` in the decoded form of TECH_SPEC 3.4).
    #[serde(alias = "address")]
    pub account: String,
    pub num_signatures: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TxPayloadJson {
    /// Transaction type: `"tokenUpdate"` (SDK) or `"TokenUpdate"`.
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub token_id: String,
    /// The SDK form carries the CBOR of the operations in hex; the decoded
    /// form a list of operations.
    #[serde(default)]
    pub operations: OperationsJson,
    /// Authoritative CBOR of the operations list (hex), with the decoded form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operations_cbor_hex: Option<String>,
}

/// `payload.operations`: CBOR hex (`@concordium/web-sdk`) or decoded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum OperationsJson {
    Cbor(String),
    List(Vec<OperationJson>),
}

impl Default for OperationsJson {
    fn default() -> Self {
        OperationsJson::List(vec![])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OperationJson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<TransferJson>,
    /// Any other operation (`mint`, `burn`, `pause`, …) — always refused.
    #[serde(flatten)]
    pub other: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TransferJson {
    pub amount: AmountJson,
    pub recipient: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memo_hex: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AmountJson {
    /// Raw integer value, decimal string.
    pub value: String,
    pub decimals: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TxSignaturesJson {
    #[serde(default)]
    pub sender: SignatureMapJson,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sponsor: SignatureMapJson,
}

// ---------------------------------------------------------------------------
// Parsed form
// ---------------------------------------------------------------------------

/// A decoded V1 transaction (header + still-encoded payload + signatures).
#[derive(Debug, Clone)]
pub struct ParsedTx {
    pub header: TransactionHeaderV1,
    pub payload: EncodedPayload,
    pub sender_sigs: TransactionSignature,
    pub sponsor_sigs: Option<TransactionSignature>,
    /// Number of sender signatures the producer declared (JSON form only).
    pub declared_num_signatures: Option<u32>,
}

/// The single PLT transfer inside an acceptable `TokenUpdate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedTransfer {
    pub token_id: String,
    /// Raw integer amount (in units of `10^-decimals`).
    pub amount: u64,
    pub decimals: u8,
    pub recipient: AccountAddress,
    /// Inner memo bytes (the Cordon CBOR map), if any.
    pub memo: Option<Vec<u8>>,
    /// Whether the memo is CBOR-tagged (tag 24) as Cordon requires.
    pub memo_is_cbor: bool,
}

impl ParsedTx {
    /// The hash every signer (agent `k2`, guardian `k3`, sponsor) signs.
    pub fn sign_hash(&self) -> Hash32 {
        let h = compute_transaction_sign_hash_v1(&self.header, &self.payload);
        let mut out = [0u8; 32];
        out.copy_from_slice(h.as_ref());
        out
    }

    pub fn sender(&self) -> AccountAddress {
        self.header.sender
    }

    pub fn nonce(&self) -> u64 {
        self.header.nonce.nonce
    }

    pub fn expiry_secs(&self) -> u64 {
        self.header.expiry.seconds
    }

    pub fn sponsor(&self) -> Option<AccountAddress> {
        self.header.sponsor
    }

    /// The header's energy: size and signatures plus execution.
    pub fn energy(&self) -> u64 {
        self.header.energy_amount.energy
    }

    /// The part of [`Self::energy`] that pays for executing the payload.
    pub fn execution_energy(&self) -> u64 {
        let sender = self
            .declared_num_signatures
            .unwrap_or_else(|| self.sender_sigs.num_signatures());
        let sponsor = self.header.sponsor.map(|_| {
            self.sponsor_sigs
                .as_ref()
                .map(|s| s.num_signatures().max(1))
                .unwrap_or(1)
        });
        self.energy()
            .saturating_sub(v1_base_energy(u32::from(self.header.payload_size), sender, sponsor))
    }

    /// First payload byte (the payload serialization tag).
    pub fn payload_tag(&self) -> Option<u8> {
        self.payload_bytes().first().copied()
    }

    pub fn payload_bytes(&self) -> &[u8] {
        self.payload.as_ref()
    }

    /// Human-readable transaction type (`"TokenUpdate"`, `"UpdateCredentialKeys"`, …).
    pub fn type_name(&self) -> String {
        match self.payload.decode() {
            Ok(p) => format!("{:?}", p.transaction_type()),
            Err(_) => match self.payload_tag() {
                Some(t) => format!("UnknownPayloadTag({t})"),
                None => "EmptyPayload".into(),
            },
        }
    }

    /// Strict inspection: the payload must be a `TokenUpdate` (tag 27) with
    /// exactly one `transfer` operation and nothing else.
    pub fn inspect(&self) -> Result<InspectedTransfer, Rejection> {
        let forbidden = |what: String| Rejection::new(RejectCode::ForbiddenTxType, what);
        if self.payload_tag() != Some(TOKEN_UPDATE_PAYLOAD_TAG) {
            return Err(forbidden(format!(
                "transaction type {} is not co-signable; only TokenUpdate (payload tag 27) is",
                self.type_name()
            )));
        }
        let payload = self.payload.decode().map_err(|e| {
            Rejection::new(RejectCode::MalformedTx, format!("TokenUpdate payload does not parse: {e}"))
        })?;
        let Payload::TokenUpdate { payload } = payload else {
            return Err(forbidden(format!("unexpected payload {}", self.type_name())));
        };
        let ops = payload.decode_operations().map_err(|e| {
            Rejection::new(RejectCode::MalformedTx, format!("token operations CBOR invalid: {e}"))
        })?;
        if ops.operations.len() != 1 {
            return Err(forbidden(format!(
                "TokenUpdate must contain exactly one operation, found {}",
                ops.operations.len()
            )));
        }
        let op = match &ops.operations[0] {
            common::upward::Upward::Known(op) => op,
            common::upward::Upward::Unknown(_) => {
                return Err(forbidden("unknown token operation".into()));
            }
        };
        let TokenOperation::Transfer(t) = op else {
            return Err(forbidden(format!(
                "token operation {} is not a transfer",
                op_name(op)
            )));
        };
        let (memo, memo_is_cbor) = match &t.memo {
            None => (None, false),
            Some(CborMemo::Raw(m)) => (Some(memo_bytes(m)), false),
            Some(CborMemo::Cbor(m)) => (Some(memo_bytes(m)), true),
        };
        Ok(InspectedTransfer {
            token_id: payload.token_id.as_ref().to_string(),
            amount: t.amount.value(),
            decimals: t.amount.decimals(),
            recipient: t.recipient.address,
            memo,
            memo_is_cbor,
        })
    }

    /// Decode the Cordon memo of an inspected transfer.
    pub fn cordon_memo(t: &InspectedTransfer) -> Result<CordonMemo, Rejection> {
        let bytes = t
            .memo
            .as_ref()
            .ok_or_else(|| Rejection::new(RejectCode::MemoMismatch, "transfer carries no memo"))?;
        if !t.memo_is_cbor {
            return Err(Rejection::new(
                RejectCode::MemoMismatch,
                "memo must be CBOR-tagged (tag 24)",
            ));
        }
        CordonMemo::decode(bytes)
            .map_err(|e| Rejection::new(RejectCode::MemoMismatch, format!("memo invalid: {e}")))
    }

    /// Hex of the serialized `AccountTransactionV1` (signatures ‖ header ‖ payload).
    pub fn to_serialized_hex(&self) -> String {
        hex::encode(common::to_bytes(&self.to_account_transaction()))
    }

    pub fn to_account_transaction(&self) -> AccountTransactionV1<EncodedPayload> {
        AccountTransactionV1 {
            signatures: TransactionSignaturesV1 {
                sender: self.sender_sigs.clone(),
                sponsor: self.sponsor_sigs.clone(),
            },
            header: self.header.clone(),
            payload: self.payload.clone(),
        }
    }

    pub fn to_block_item(&self) -> BlockItem<EncodedPayload> {
        BlockItem::AccountTransactionV1(self.to_account_transaction())
    }

    /// Transaction hash (as the node will report it).
    pub fn tx_hash(&self) -> Hash32 {
        let h = self.to_block_item().hash();
        let mut out = [0u8; 32];
        out.copy_from_slice(h.as_ref());
        out
    }

    /// Insert one signature of the sender at `(cred, key)`.
    pub fn add_sender_signature(&mut self, cred: u8, key: u8, sig: Vec<u8>) {
        self.sender_sigs
            .signatures
            .entry(CredentialIndex { index: cred })
            .or_default()
            .insert(KeyIndex(key), Signature { sig });
    }

    /// Insert one signature of the sponsor at `(cred, key)`.
    pub fn add_sponsor_signature(&mut self, cred: u8, key: u8, sig: Vec<u8>) {
        self.sponsor_sigs
            .get_or_insert_with(|| TransactionSignature {
                signatures: BTreeMap::new(),
            })
            .signatures
            .entry(CredentialIndex { index: cred })
            .or_default()
            .insert(KeyIndex(key), Signature { sig });
    }

    pub fn sender_signature_at(&self, cred: u8, key: u8) -> Option<&[u8]> {
        self.sender_sigs
            .signatures
            .get(&CredentialIndex { index: cred })
            .and_then(|m| m.get(&KeyIndex(key)))
            .map(|s| s.sig.as_slice())
    }

    /// Re-render as JSON in the form `@concordium/web-sdk` writes
    /// (`Transaction.toJSON`): what the x402 scheme for Concordium carries.
    pub fn to_json(&self) -> SignedTransactionJson {
        let payload = match self.payload.decode() {
            Ok(Payload::TokenUpdate { payload }) => TxPayloadJson {
                ty: "tokenUpdate".into(),
                token_id: payload.token_id.as_ref().to_string(),
                operations: OperationsJson::Cbor(hex::encode(payload.operations.as_ref())),
                operations_cbor_hex: None,
            },
            _ => TxPayloadJson {
                ty: self.type_name(),
                token_id: String::new(),
                operations: OperationsJson::default(),
                operations_cbor_hex: None,
            },
        };
        let is_token_update = payload.ty == "tokenUpdate";
        SignedTransactionJson {
            version: 1,
            header: Some(TxHeaderJson {
                sender: self.header.sender.to_string(),
                nonce: self.nonce(),
                expiry: self.expiry_secs(),
                execution_energy_amount: Some(self.execution_energy()),
                num_signatures: self
                    .declared_num_signatures
                    .unwrap_or_else(|| self.sender_sigs.num_signatures()),
                sponsor: self.header.sponsor.map(|a| SponsorJson {
                    account: a.to_string(),
                    num_signatures: self
                        .sponsor_sigs
                        .as_ref()
                        .map(|s| s.num_signatures().max(1))
                        .unwrap_or(1),
                }),
            }),
            payload: Some(payload),
            signatures: TxSignaturesJson {
                sender: sigs_to_json(&self.sender_sigs),
                sponsor: self
                    .sponsor_sigs
                    .as_ref()
                    .map(sigs_to_json)
                    .unwrap_or_default(),
            },
            // Anything but a token update has no JSON form here: carry the bytes.
            serialized_hex: (!is_token_update).then(|| self.to_serialized_hex()),
        }
    }

    /// The decoded transfer for people (`{ amount, recipient, memoHex }`).
    pub fn describe_operations(&self) -> Vec<OperationJson> {
        let Ok(Payload::TokenUpdate { payload }) = self.payload.decode() else {
            return vec![];
        };
        let Ok(ops) = payload.decode_operations() else {
            return vec![];
        };
        ops.operations
            .iter()
            .map(|op| match op {
                common::upward::Upward::Known(TokenOperation::Transfer(t)) => OperationJson {
                    transfer: Some(TransferJson {
                        amount: AmountJson {
                            value: t.amount.value().to_string(),
                            decimals: t.amount.decimals(),
                        },
                        recipient: t.recipient.address.to_string(),
                        memo_hex: t.memo.as_ref().map(|m| match m {
                            CborMemo::Raw(m) | CborMemo::Cbor(m) => hex::encode(memo_bytes(m)),
                        }),
                    }),
                    other: BTreeMap::new(),
                },
                common::upward::Upward::Known(other) => OperationJson {
                    transfer: None,
                    other: BTreeMap::from([(
                        op_name(other).to_string(),
                        serde_json::Value::Object(Default::default()),
                    )]),
                },
                common::upward::Upward::Unknown(_) => OperationJson {
                    transfer: None,
                    other: BTreeMap::from([("unknown".to_string(), serde_json::Value::Null)]),
                },
            })
            .collect()
    }
}

fn memo_bytes(m: &Memo) -> Vec<u8> {
    let v: &Vec<u8> = m.as_ref();
    v.clone()
}

fn op_name(op: &TokenOperation) -> &'static str {
    match op {
        TokenOperation::Transfer(_) => "transfer",
        TokenOperation::Mint(_) => "mint",
        TokenOperation::Burn(_) => "burn",
        TokenOperation::AddAllowList(_) => "addAllowList",
        TokenOperation::RemoveAllowList(_) => "removeAllowList",
        TokenOperation::AddDenyList(_) => "addDenyList",
        TokenOperation::RemoveDenyList(_) => "removeDenyList",
        TokenOperation::Pause(_) => "pause",
        TokenOperation::Unpause(_) => "unpause",
    }
}

fn sigs_to_json(s: &TransactionSignature) -> SignatureMapJson {
    s.signatures
        .iter()
        .map(|(c, keys)| {
            (
                c.index.to_string(),
                keys.iter()
                    .map(|(k, sig)| (k.0.to_string(), hex::encode(&sig.sig)))
                    .collect(),
            )
        })
        .collect()
}

fn sigs_from_json(m: &SignatureMapJson) -> anyhow::Result<TransactionSignature> {
    let mut signatures = BTreeMap::new();
    for (c, keys) in m {
        let cred: u8 = c.parse().with_context(|| format!("credential index {c:?}"))?;
        let mut inner = BTreeMap::new();
        for (k, sig) in keys {
            let key: u8 = k.parse().with_context(|| format!("key index {k:?}"))?;
            let sig = hex::decode(sig.trim()).with_context(|| format!("signature hex at {c}/{k}"))?;
            anyhow::ensure!(sig.len() == 64, "signature at {c}/{k} must be 64 bytes");
            inner.insert(KeyIndex(key), Signature { sig });
        }
        signatures.insert(CredentialIndex { index: cred }, inner);
    }
    Ok(TransactionSignature { signatures })
}

/// Size and signature cost of a V1 transaction (`cost::base_cost`): the
/// header (2-byte bitmap, 60 bytes, 32 more with a sponsor) and the payload
/// at 1 per byte, 100 per signature of the sender and the sponsor.
pub fn v1_base_energy(payload_size: u32, sender_sigs: u32, sponsor_sigs: Option<u32>) -> u64 {
    let header = 2 + 60 + if sponsor_sigs.is_some() { 32 } else { 0 };
    header + u64::from(payload_size) + 100 * u64::from(sender_sigs + sponsor_sigs.unwrap_or(0))
}

/// Energy a sponsored TokenUpdate needs, exactly as `concordium-base`
/// computes it: base cost for `num_sigs` sender signatures, +2 for the V1
/// header bitmap, +32 + 100·`sponsor_sigs` for the sponsor.
pub fn token_update_energy(
    num_sigs: u32,
    sender: AccountAddress,
    nonce: u64,
    expiry: u64,
    token_id: &TokenId,
    operations: TokenOperations,
    sponsor: Option<(AccountAddress, u32)>,
) -> anyhow::Result<(TransactionHeaderV1, EncodedPayload)> {
    let pre = construct::token_update_operations(
        num_sigs,
        sender,
        Nonce::from(nonce),
        TransactionTime::from_seconds(expiry),
        token_id.clone(),
        operations,
    )
    .map_err(|e| anyhow!("cbor: {e:?}"))?;
    let mut v1 = pre.extend();
    if let Some((addr, n)) = sponsor {
        v1.add_sponsor(addr, n).map_err(|e| anyhow!(e))?;
    }
    Ok((v1.header, v1.encoded))
}

impl SignedTransactionJson {
    /// Parse into a [`ParsedTx`]. Errors map to `MALFORMED_TX`, except an
    /// explicitly non-TokenUpdate JSON type which is reported as
    /// `FORBIDDEN_TX_TYPE` straight away.
    pub fn parse(&self) -> Result<ParsedTx, Rejection> {
        if let Some(hexs) = &self.serialized_hex {
            return parse_serialized_hex(hexs).map_err(|e| {
                Rejection::new(RejectCode::MalformedTx, format!("serializedHex: {e:#}"))
            });
        }
        let payload = self
            .payload
            .as_ref()
            .ok_or_else(|| Rejection::new(RejectCode::MalformedTx, "missing payload"))?;
        if !payload.ty.eq_ignore_ascii_case("tokenUpdate") {
            return Err(Rejection::new(
                RejectCode::ForbiddenTxType,
                format!(
                    "transaction type {} is not co-signable; only TokenUpdate (payload tag 27) is",
                    payload.ty
                ),
            ));
        }
        if self.version != 1 {
            return Err(Rejection::new(
                RejectCode::MalformedTx,
                format!("only transaction version 1 is accepted, got {}", self.version),
            ));
        }
        self.parse_json()
            .map_err(|e| Rejection::new(RejectCode::MalformedTx, format!("{e:#}")))
    }

    fn parse_json(&self) -> anyhow::Result<ParsedTx> {
        let h = self.header.as_ref().ok_or_else(|| anyhow!("missing header"))?;
        let p = self.payload.as_ref().ok_or_else(|| anyhow!("missing payload"))?;
        let sender = crate::address::parse_account(&h.sender)?;
        let token_id: TokenId = p
            .token_id
            .parse()
            .map_err(|e| anyhow!("invalid tokenId {:?}: {e:?}", p.token_id))?;
        let cbor_hex = match (&p.operations, &p.operations_cbor_hex) {
            (_, Some(h)) => Some(h.clone()),
            (OperationsJson::Cbor(h), None) => Some(h.clone()),
            (OperationsJson::List(_), None) => None,
        };
        let operations: TokenOperations = match &cbor_hex {
            Some(cbor_hex) => {
                let raw = RawCbor::from(hex::decode(cbor_hex.trim())?);
                TokenOperationsPayload {
                    token_id: token_id.clone(),
                    operations: raw,
                }
                .decode_operations()
                .map_err(|e| anyhow!("operationsCborHex: {e:?}"))?
            }
            None => {
                let OperationsJson::List(list) = &p.operations else {
                    unreachable!("handled above")
                };
                let mut ops = Vec::new();
                for op in list {
                    if !op.other.is_empty() {
                        let names: Vec<_> = op.other.keys().cloned().collect();
                        anyhow::bail!("only transfer operations are supported, got {names:?}");
                    }
                    let t = op
                        .transfer
                        .as_ref()
                        .ok_or_else(|| anyhow!("empty operation"))?;
                    let recipient = crate::address::parse_account(&t.recipient)?;
                    let value: u64 = t.amount.value.parse().context("amount.value")?;
                    let amount = TokenAmount::from_raw(value, t.amount.decimals);
                    let op = match &t.memo_hex {
                        Some(m) => {
                            let memo = Memo::try_from(hex::decode(m.trim())?)
                                .map_err(|_| anyhow!("memo exceeds 256 bytes"))?;
                            operations::transfer_tokens_with_memo(
                                recipient,
                                amount,
                                CborMemo::Cbor(memo),
                            )
                        }
                        None => operations::transfer_tokens(recipient, amount),
                    };
                    ops.push(op);
                }
                ops.into_iter().collect()
            }
        };
        let sponsor = match &h.sponsor {
            Some(s) => Some((crate::address::parse_account(&s.account)?, s.num_signatures)),
            None => None,
        };
        let (mut header, mut encoded) = token_update_energy(
            h.num_signatures,
            sender,
            h.nonce,
            h.expiry,
            &token_id,
            operations,
            sponsor,
        )?;
        if let Some(cbor_hex) = &cbor_hex {
            // Keep the producer's exact operation bytes for the sign hash.
            let raw = RawCbor::from(hex::decode(cbor_hex.trim())?);
            let payload = Payload::TokenUpdate {
                payload: TokenOperationsPayload {
                    token_id: token_id.clone(),
                    operations: raw,
                },
            };
            encoded = payload.encode();
            header.payload_size = encoded.size();
        }
        if let Some(e) = h.execution_energy_amount {
            let base = v1_base_energy(
                u32::from(header.payload_size),
                h.num_signatures,
                h.sponsor.as_ref().map(|s| s.num_signatures),
            );
            header.energy_amount = Energy::from(base + e);
        }
        let sender_sigs = sigs_from_json(&self.signatures.sender)?;
        let sponsor_sigs = if self.signatures.sponsor.is_empty() {
            None
        } else {
            Some(sigs_from_json(&self.signatures.sponsor)?)
        };
        Ok(ParsedTx {
            header,
            payload: encoded,
            sender_sigs,
            sponsor_sigs,
            declared_num_signatures: Some(h.num_signatures),
        })
    }
}

/// Parse the hex of a serialized `AccountTransactionV1` (or a `BlockItem`
/// with tag 3 in front).
pub fn parse_serialized_hex(s: &str) -> anyhow::Result<ParsedTx> {
    let bytes = hex::decode(s.trim().trim_start_matches("0x"))?;
    let mut cursor = std::io::Cursor::new(&bytes);
    let tx = AccountTransactionV1::<EncodedPayload>::deserial(&mut cursor);
    let tx = match tx {
        Ok(tx) if cursor.position() as usize == bytes.len() => tx,
        first => {
            let first_err = match first {
                Ok(_) => "trailing bytes".to_string(),
                Err(e) => e.to_string(),
            };
            // Maybe a block item (tag 3 = AccountTransactionV1).
            anyhow::ensure!(
                bytes.first() == Some(&3),
                "not a serialized AccountTransactionV1 / BlockItem::AccountTransactionV1 ({first_err})"
            );
            let mut cursor = std::io::Cursor::new(&bytes[1..]);
            let tx = AccountTransactionV1::<EncodedPayload>::deserial(&mut cursor)?;
            anyhow::ensure!(
                cursor.position() as usize == bytes.len() - 1,
                "trailing bytes after transaction"
            );
            tx
        }
    };
    Ok(ParsedTx {
        header: tx.header,
        payload: tx.payload,
        sender_sigs: tx.signatures.sender,
        sponsor_sigs: tx.signatures.sponsor,
        declared_num_signatures: None,
    })
}

// ---------------------------------------------------------------------------
// Access structures and signature verification
// ---------------------------------------------------------------------------

/// Public keys and thresholds of an account (from `getAccountInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessStructure {
    /// Number of credentials that must sign.
    pub threshold: u8,
    pub credentials: BTreeMap<u8, CredentialKeys>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialKeys {
    pub threshold: u8,
    /// key index -> Ed25519 public key.
    #[serde(with = "key_map_hex")]
    pub keys: BTreeMap<u8, [u8; 32]>,
}

mod key_map_hex {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(m: &BTreeMap<u8, [u8; 32]>, s: S) -> Result<S::Ok, S::Error> {
        let h: BTreeMap<String, String> =
            m.iter().map(|(k, v)| (k.to_string(), hex::encode(v))).collect();
        h.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u8, [u8; 32]>, D::Error> {
        let h: BTreeMap<String, String> = BTreeMap::deserialize(d)?;
        h.into_iter()
            .map(|(k, v)| {
                let k: u8 = k.parse().map_err(serde::de::Error::custom)?;
                let b = hex::decode(v).map_err(serde::de::Error::custom)?;
                let arr: [u8; 32] = b
                    .try_into()
                    .map_err(|_| serde::de::Error::custom("key must be 32 bytes"))?;
                Ok((k, arr))
            })
            .collect()
    }
}

impl AccessStructure {
    /// Single-credential structure.
    pub fn single(threshold: u8, keys: impl IntoIterator<Item = (u8, [u8; 32])>) -> Self {
        Self {
            threshold: 1,
            credentials: BTreeMap::from([(
                0,
                CredentialKeys {
                    threshold,
                    keys: keys.into_iter().collect(),
                },
            )]),
        }
    }

    pub fn key(&self, cred: u8, key: u8) -> Option<&[u8; 32]> {
        self.credentials.get(&cred).and_then(|c| c.keys.get(&key))
    }

    pub fn num_keys(&self) -> u32 {
        self.credentials.values().map(|c| c.keys.len() as u32).sum()
    }

    /// Total number of signatures a fully-authorised transaction carries
    /// (sum of credential thresholds of the first `threshold` credentials).
    pub fn required_signatures(&self) -> u32 {
        self.credentials
            .values()
            .take(self.threshold as usize)
            .map(|c| c.threshold as u32)
            .sum()
    }
}

/// Result of checking a signature map against an access structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureReport {
    /// `(cred, key)` pairs whose signatures verified.
    pub valid: Vec<(u8, u8)>,
    /// `(cred, key)` pairs present but invalid or for unknown keys.
    pub invalid: Vec<(u8, u8)>,
    pub threshold_met: bool,
}

/// Verify one Ed25519 signature over a 32-byte sign hash.
pub fn verify_ed25519(pubkey: &[u8; 32], msg: &[u8], sig: &[u8]) -> bool {
    let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(pubkey) else {
        return false;
    };
    let Ok(sig) = ed25519_dalek::Signature::from_slice(sig) else {
        return false;
    };
    vk.verify(msg, &sig).is_ok()
}

/// Check a signature map; `threshold_met` mirrors the node's rule: at least
/// `threshold` credentials each with at least their own threshold of valid
/// signatures, and no invalid signatures at all.
pub fn check_signatures(
    access: &AccessStructure,
    hash: &Hash32,
    sigs: &TransactionSignature,
) -> SignatureReport {
    let mut valid = vec![];
    let mut invalid = vec![];
    let mut creds_ok = 0u32;
    for (c, keys) in &sigs.signatures {
        let mut ok_here = 0u32;
        for (k, sig) in keys {
            match access.key(c.index, k.0) {
                Some(pk) if verify_ed25519(pk, hash, &sig.sig) => {
                    valid.push((c.index, k.0));
                    ok_here += 1;
                }
                _ => invalid.push((c.index, k.0)),
            }
        }
        if let Some(cred) = access.credentials.get(&c.index) {
            if ok_here >= cred.threshold as u32 {
                creds_ok += 1;
            }
        }
    }
    let threshold_met = invalid.is_empty() && creds_ok >= access.threshold as u32;
    SignatureReport {
        valid,
        invalid,
        threshold_met,
    }
}

// ---------------------------------------------------------------------------
// Builder (CLI, attack endpoint, tests)
// ---------------------------------------------------------------------------

/// Ed25519 key with its position in an account's access structure.
#[derive(Clone)]
pub struct IndexedKey {
    pub cred: u8,
    pub key: u8,
    pub signing: ed25519_dalek::SigningKey,
}

impl std::fmt::Debug for IndexedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "IndexedKey({}/{}, pk={})",
            self.cred,
            self.key,
            hex::encode(self.signing.verifying_key().as_bytes())
        )
    }
}

impl IndexedKey {
    pub fn new(cred: u8, key: u8, signing: ed25519_dalek::SigningKey) -> Self {
        Self { cred, key, signing }
    }

    pub fn from_secret_hex(cred: u8, key: u8, secret_hex: &str) -> anyhow::Result<Self> {
        let b = hex::decode(secret_hex.trim().trim_start_matches("0x"))?;
        let arr: [u8; 32] = b
            .get(..32)
            .ok_or_else(|| anyhow!("secret key must be at least 32 bytes"))?
            .try_into()?;
        Ok(Self::new(cred, key, ed25519_dalek::SigningKey::from_bytes(&arr)))
    }

    pub fn public(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }

    pub fn sign(&self, hash: &Hash32) -> Vec<u8> {
        self.signing.sign(hash).to_bytes().to_vec()
    }
}

/// Build an unsigned (or partially signed) sponsored transfer with the
/// Cordon memo.
#[allow(clippy::too_many_arguments)]
pub fn build_token_transfer(
    sender: AccountAddress,
    num_sender_sigs: u32,
    nonce: u64,
    expiry: u64,
    token_id: &str,
    decimals: u8,
    amount: u64,
    recipient: AccountAddress,
    memo: Option<&CordonMemo>,
    sponsor: Option<(AccountAddress, u32)>,
) -> anyhow::Result<ParsedTx> {
    let token_id: TokenId = token_id
        .parse()
        .map_err(|e| anyhow!("invalid token id {token_id:?}: {e:?}"))?;
    let amount = TokenAmount::from_raw(amount, decimals);
    let op = match memo {
        Some(m) => operations::transfer_tokens_with_memo(
            recipient,
            amount,
            CborMemo::Cbor(Memo::try_from(m.encode()).map_err(|_| anyhow!("memo too big"))?),
        ),
        None => operations::transfer_tokens(recipient, amount),
    };
    let ops: TokenOperations = [op].into_iter().collect();
    let (header, payload) =
        token_update_energy(num_sender_sigs, sender, nonce, expiry, &token_id, ops, sponsor)?;
    Ok(ParsedTx {
        header,
        payload,
        sender_sigs: TransactionSignature {
            signatures: BTreeMap::new(),
        },
        sponsor_sigs: None,
        declared_num_signatures: Some(num_sender_sigs),
    })
}

/// Build an arbitrary V1 transaction around an already-built payload (used
/// by the leaked-key attack to craft non-TokenUpdate payloads).
pub fn build_v1_raw(
    sender: AccountAddress,
    nonce: u64,
    expiry: u64,
    energy: u64,
    payload: &Payload,
    sponsor: Option<AccountAddress>,
) -> ParsedTx {
    let encoded = payload.encode();
    let header = TransactionHeaderV1 {
        sender,
        nonce: Nonce::from(nonce),
        energy_amount: Energy::from(energy),
        payload_size: encoded.size(),
        expiry: TransactionTime::from_seconds(expiry),
        sponsor,
    };
    ParsedTx {
        header,
        payload: encoded,
        sender_sigs: TransactionSignature {
            signatures: BTreeMap::new(),
        },
        sponsor_sigs: None,
        declared_num_signatures: None,
    }
}

impl ParsedTx {
    /// Sign as sender with the given key(s).
    pub fn sign_sender(&mut self, keys: &[&IndexedKey]) {
        let h = self.sign_hash();
        for k in keys {
            self.add_sender_signature(k.cred, k.key, k.sign(&h));
        }
    }

    /// Sign as sponsor.
    pub fn sign_sponsor(&mut self, keys: &[&IndexedKey]) {
        let h = self.sign_hash();
        for k in keys {
            self.add_sponsor_signature(k.cred, k.key, k.sign(&h));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::account_from_seed;

    fn key(seed: u8, cred: u8, idx: u8) -> IndexedKey {
        IndexedKey::new(cred, idx, ed25519_dalek::SigningKey::from_bytes(&[seed; 32]))
    }

    fn sample() -> (ParsedTx, IndexedKey, IndexedKey, IndexedKey, AccessStructure) {
        let lock = account_from_seed("lock");
        let sponsor = account_from_seed("sponsor");
        let merchant = account_from_seed("merchant-a");
        let memo = CordonMemo::new(1, [1; 32], [2; 32]);
        let tx = build_token_transfer(
            lock,
            2,
            7,
            1_796_574_120,
            "EUDemo",
            6,
            2_000_000,
            merchant,
            Some(&memo),
            Some((sponsor, 1)),
        )
        .unwrap();
        let k2 = key(2, 0, 2);
        let k3 = key(3, 0, 3);
        let ks = key(9, 0, 0);
        let access = AccessStructure::single(
            2,
            [(0, key(0, 0, 0).public()), (1, key(1, 0, 1).public()), (2, k2.public()), (3, k3.public())],
        );
        (tx, k2, k3, ks, access)
    }

    #[test]
    fn json_and_binary_roundtrip_preserve_sign_hash() {
        let (mut tx, k2, k3, ks, _) = sample();
        tx.sign_sender(&[&k2, &k3]);
        tx.sign_sponsor(&[&ks]);
        let h = tx.sign_hash();

        let json = tx.to_json();
        assert!(json.serialized_hex.is_none(), "a token update is written in the SDK's form");
        // Binary form
        let from_bin = parse_serialized_hex(&tx.to_serialized_hex()).unwrap();
        assert_eq!(from_bin.sign_hash(), h);
        assert_eq!(from_bin.tx_hash(), tx.tx_hash());
        // JSON form: must rebuild the identical header/payload.
        let pure = json.clone();
        let reparsed = pure.parse().unwrap();
        assert_eq!(reparsed.sign_hash(), h);
        assert_eq!(reparsed.energy(), tx.energy());
        // ... also in the decoded form, without the execution energy (derived).
        let mut minimal = pure.clone();
        minimal.header.as_mut().unwrap().execution_energy_amount = None;
        minimal.payload.as_mut().unwrap().operations = OperationsJson::List(tx.describe_operations());
        assert_eq!(minimal.parse().unwrap().sign_hash(), h);

        let t = reparsed.inspect().unwrap();
        assert_eq!(t.token_id, "EUDemo");
        assert_eq!(t.amount, 2_000_000);
        assert_eq!(t.decimals, 6);
        assert!(t.memo_is_cbor);
        assert_eq!(ParsedTx::cordon_memo(&t).unwrap().mandate_id, 1);
        assert_eq!(reparsed.payload_tag(), Some(TOKEN_UPDATE_PAYLOAD_TAG));
    }

    #[test]
    fn signature_threshold_rules() {
        let (mut tx, k2, k3, _, access) = sample();
        tx.sign_sender(&[&k2]);
        let r = check_signatures(&access, &tx.sign_hash(), &tx.sender_sigs);
        assert_eq!(r.valid, vec![(0, 2)]);
        assert!(!r.threshold_met, "1 of 2 must not pass");
        tx.sign_sender(&[&k3]);
        let r = check_signatures(&access, &tx.sign_hash(), &tx.sender_sigs);
        assert!(r.threshold_met);
        // A forged signature at index 1 poisons the whole set.
        tx.add_sender_signature(0, 1, vec![0u8; 64]);
        let r = check_signatures(&access, &tx.sign_hash(), &tx.sender_sigs);
        assert!(!r.threshold_met);
        assert_eq!(r.invalid, vec![(0, 1)]);
        assert_eq!(access.required_signatures(), 2);
    }

    #[test]
    fn forbidden_types_are_named() {
        let json = SignedTransactionJson {
            payload: Some(TxPayloadJson {
                ty: "UpdateCredentialKeys".into(),
                token_id: String::new(),
                operations: OperationsJson::default(),
                operations_cbor_hex: None,
            }),
            ..Default::default()
        };
        assert_eq!(json.parse().unwrap_err().code, RejectCode::ForbiddenTxType);

        // Binary CCD transfer (payload tag 3) is recognised and refused.
        let payload = Payload::Transfer {
            to_address: account_from_seed("attacker"),
            amount: crate::base::common::types::Amount::from_micro_ccd(1),
        };
        let mut raw = build_v1_raw(account_from_seed("lock"), 1, 1, 1000, &payload, None);
        raw.sign_sender(&[&IndexedKey::from_secret_hex(0, 2, &"22".repeat(32)).unwrap()]);
        let parsed = parse_serialized_hex(&raw.to_serialized_hex()).unwrap();
        let err = parsed.inspect().unwrap_err();
        assert_eq!(err.code, RejectCode::ForbiddenTxType);
        assert!(err.detail.contains("Transfer"), "{}", err.detail);
    }

    #[test]
    fn multiple_operations_refused() {
        let lock = account_from_seed("lock");
        let merchant = account_from_seed("m");
        let token_id: TokenId = "EUDemo".parse().unwrap();
        let ops: TokenOperations = [
            operations::transfer_tokens(merchant, TokenAmount::from_raw(1, 6)),
            operations::transfer_tokens(merchant, TokenAmount::from_raw(1, 6)),
        ]
        .into_iter()
        .collect();
        let (header, payload) = token_update_energy(2, lock, 1, 1, &token_id, ops, None).unwrap();
        let tx = ParsedTx {
            header,
            payload,
            sender_sigs: TransactionSignature {
                signatures: BTreeMap::new(),
            },
            sponsor_sigs: None,
            declared_num_signatures: None,
        };
        assert_eq!(tx.inspect().unwrap_err().code, RejectCode::ForbiddenTxType);
    }
}
