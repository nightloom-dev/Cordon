//! Ledger abstraction.
//!
//! * [`GrpcLedger`] talks to a real Concordium node (testnet) through
//!   `concordium-rust-sdk` v2 gRPC.
//! * [`memory::MemoryLedger`] (feature `memory-ledger`) is an in-process
//!   simulator: it executes the *real compiled* Wasm contracts
//!   (`cordon_mandate`, CIS-4 `credential_registry`, a CIS-8004 test double)
//!   with `concordium-smart-contract-testing`, and models accounts with
//!   multi-key access structures, nonces, CCD fees, PLT balances and V1
//!   sponsored transactions with the node's signature-threshold rule. It is
//!   what the integration tests and the offline demo (`CORDON_LEDGER=memory`)
//!   run against.
//!
//! On top of the trait, [`TxSender`] signs and submits account transactions
//! for a backend key (guardian / sponsor / issuer) with local nonce tracking.

use crate::base::{
    common::types::{Amount, TransactionSignature, TransactionTime},
    contracts_common::{AccountAddress, Address, ContractAddress, OwnedParameter, OwnedReceiveName},
    hashes::{TransactionHash, TransactionSignHash},
    id::{constants::ArCurve, types::GlobalContext},
    transactions::{
        send, BlockItem, EncodedPayload, ExactSizeTransactionSigner, Payload, RegisteredData,
        TransactionSigner, UpdateContractPayload,
    },
};
use crate::hashing::Hash32;
use crate::tx::{AccessStructure, CredentialKeys, IndexedKey};
use async_trait::async_trait;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "memory-ledger")]
pub mod memory;

/// Snapshot of an account.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    pub address: String,
    pub next_nonce: u64,
    /// Total CCD balance in micro-CCD.
    pub ccd_micro: u64,
    pub access: AccessStructure,
    /// token id -> (raw balance, decimals)
    pub tokens: BTreeMap<String, (u64, u8)>,
}

impl AccountState {
    pub fn token_balance(&self, token_id: &str) -> Option<u64> {
        self.tokens.get(token_id).map(|(v, _)| *v)
    }
}

/// Result of a read-only contract invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvokeOutcome {
    Success { return_value: Vec<u8> },
    Reject {
        /// Contract reject code (negative), or 0 if the failure was not a
        /// contract-level rejection.
        code: i32,
        reason: String,
    },
}

/// Outcome of a finalized transaction.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TxOutcome {
    pub tx_hash: String,
    pub success: bool,
    pub block_hash: Option<String>,
    /// Contract reject code, for rejected contract updates.
    pub reject_code: Option<i32>,
    pub reject_reason: Option<String>,
    /// Contract events (hex) logged by a contract update, in order.
    pub contract_events: Vec<String>,
    /// Return value of a contract update (hex), if any.
    pub return_value: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// The node refused to accept the transaction into its pool.
    #[error("{0}")]
    Rejected(String),
    #[error("chain unavailable: {0}")]
    Unavailable(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("timed out waiting for {0}")]
    Timeout(String),
    #[error("{0}")]
    Other(String),
}

impl From<anyhow::Error> for LedgerError {
    fn from(e: anyhow::Error) -> Self {
        LedgerError::Other(format!("{e:#}"))
    }
}

#[async_trait]
pub trait Ledger: Send + Sync {
    /// `"grpc"` or `"memory"`.
    fn kind(&self) -> &'static str;

    /// Current chain time in milliseconds (the simulator may run ahead of
    /// the wall clock in tests).
    fn now_ms(&self) -> u64 {
        crate::now_ms()
    }

    /// The raw node client, for live-node-only features (V&A presentation
    /// verification).
    fn grpc_client(&self) -> Option<crate::sdk::v2::Client> {
        None
    }

    async fn account(&self, addr: &AccountAddress) -> Result<AccountState, LedgerError>;

    /// Next nonce including pending transactions.
    async fn next_nonce(&self, addr: &AccountAddress) -> Result<u64, LedgerError> {
        Ok(self.account(addr).await?.next_nonce)
    }

    /// Submit a block item; returns its transaction hash.
    async fn submit(&self, item: &BlockItem<EncodedPayload>) -> Result<Hash32, LedgerError>;

    async fn wait_finalized(&self, hash: &Hash32, timeout: Duration) -> Result<TxOutcome, LedgerError>;

    /// Read-only contract invocation. `receive_name` is `"contract.entrypoint"`.
    async fn invoke(
        &self,
        contract: ContractAddress,
        receive_name: &str,
        param: Vec<u8>,
        invoker: Option<AccountAddress>,
    ) -> Result<InvokeOutcome, LedgerError>;

    /// Cryptographic parameters (Web3 ID proofs).
    async fn global_context(&self) -> Result<GlobalContext<ArCurve>, LedgerError>;
}

pub type SharedLedger = Arc<dyn Ledger>;

// ---------------------------------------------------------------------------
// Signers
// ---------------------------------------------------------------------------

/// An account and (some of) its keys.
#[derive(Clone)]
pub struct AccountSigner {
    pub address: AccountAddress,
    pub keys: Vec<IndexedKey>,
}

impl std::fmt::Debug for AccountSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AccountSigner({}, {} keys)", self.address, self.keys.len())
    }
}

impl AccountSigner {
    /// Load a Browser Wallet / genesis-format key export.
    pub fn from_export_file(path: impl AsRef<std::path::Path>) -> anyhow::Result<Self> {
        let wa = crate::sdk::types::WalletAccount::from_json_file(path.as_ref())?;
        let mut keys = vec![];
        for (c, cd) in &wa.keys.keys {
            for (k, kp) in &cd.keys {
                let sk: ed25519_dalek::SigningKey = kp.clone().into();
                keys.push(IndexedKey::new(c.index, k.0, sk));
            }
        }
        anyhow::ensure!(!keys.is_empty(), "no keys in {}", path.as_ref().display());
        Ok(Self {
            address: wa.address,
            keys,
        })
    }

    /// A single-key signer from a hex secret.
    pub fn from_secret_hex(address: AccountAddress, cred: u8, key: u8, secret_hex: &str) -> anyhow::Result<Self> {
        Ok(Self {
            address,
            keys: vec![IndexedKey::from_secret_hex(cred, key, secret_hex)?],
        })
    }

    pub fn single(address: AccountAddress, key: IndexedKey) -> Self {
        Self {
            address,
            keys: vec![key],
        }
    }

    /// Load from `path` if it exists, else from `<path>`'s sibling hex.
    pub fn access_structure(&self) -> AccessStructure {
        let mut creds: BTreeMap<u8, CredentialKeys> = BTreeMap::new();
        for k in &self.keys {
            creds
                .entry(k.cred)
                .or_insert_with(|| CredentialKeys {
                    threshold: 1,
                    keys: BTreeMap::new(),
                })
                .keys
                .insert(k.key, k.public());
        }
        AccessStructure {
            threshold: 1,
            credentials: creds,
        }
    }

    pub fn key_at(&self, cred: u8, key: u8) -> Option<&IndexedKey> {
        self.keys.iter().find(|k| k.cred == cred && k.key == key)
    }
}

impl TransactionSigner for AccountSigner {
    fn sign_transaction_hash(&self, hash_to_sign: &TransactionSignHash) -> TransactionSignature {
        let mut h = [0u8; 32];
        h.copy_from_slice(hash_to_sign.as_ref());
        let mut sig = TransactionSignature {
            signatures: BTreeMap::new(),
        };
        for k in &self.keys {
            sig.signatures
                .entry(crate::base::common::types::CredentialIndex { index: k.cred })
                .or_default()
                .insert(
                    crate::base::common::types::KeyIndex(k.key),
                    crate::base::common::types::Signature { sig: k.sign(&h) },
                );
        }
        sig
    }
}

impl ExactSizeTransactionSigner for AccountSigner {
    fn num_keys(&self) -> u32 {
        self.keys.len() as u32
    }
}

// ---------------------------------------------------------------------------
// Transaction sender with local nonce tracking
// ---------------------------------------------------------------------------

/// Signs and submits account transactions for one backend account.
pub struct TxSender {
    pub ledger: SharedLedger,
    pub signer: AccountSigner,
    next_nonce: tokio::sync::Mutex<Option<u64>>,
    pub expiry_secs: u64,
    pub finalization_timeout: Duration,
}

impl TxSender {
    pub fn new(ledger: SharedLedger, signer: AccountSigner) -> Self {
        Self {
            ledger,
            signer,
            next_nonce: tokio::sync::Mutex::new(None),
            expiry_secs: 300,
            finalization_timeout: Duration::from_secs(60),
        }
    }

    pub fn address(&self) -> AccountAddress {
        self.signer.address
    }

    /// Build, sign and submit (serialised per account); returns the hash.
    pub async fn submit_payload(
        &self,
        make: impl FnOnce(u64, TransactionTime) -> BlockItem<EncodedPayload> + Send,
    ) -> Result<Hash32, LedgerError> {
        let mut guard = self.next_nonce.lock().await;
        let chain_next = self.ledger.next_nonce(&self.signer.address).await?;
        let nonce = guard.map_or(chain_next, |n| n.max(chain_next));
        let expiry = TransactionTime::from_seconds(self.ledger.now_ms() / 1000 + self.expiry_secs);
        let item = make(nonce, expiry);
        match self.ledger.submit(&item).await {
            Ok(h) => {
                *guard = Some(nonce + 1);
                Ok(h)
            }
            Err(e) => {
                *guard = None;
                Err(e)
            }
        }
    }

    pub async fn wait(&self, hash: &Hash32) -> Result<TxOutcome, LedgerError> {
        self.ledger.wait_finalized(hash, self.finalization_timeout).await
    }

    /// Contract update; waits for finalization.
    pub async fn update_contract(
        &self,
        contract: ContractAddress,
        receive_name: &str,
        param: Vec<u8>,
        energy: u64,
    ) -> Result<TxOutcome, LedgerError> {
        let receive_name = OwnedReceiveName::new(receive_name.to_string())
            .map_err(|e| LedgerError::Other(format!("receive name: {e}")))?;
        let message = OwnedParameter::try_from(param)
            .map_err(|e| LedgerError::Other(format!("parameter: {e}")))?;
        let signer = self.signer.clone();
        let sender = self.signer.address;
        let hash = self
            .submit_payload(move |nonce, expiry| {
                let payload = UpdateContractPayload {
                    amount: Amount::zero(),
                    address: contract,
                    receive_name,
                    message,
                };
                BlockItem::AccountTransaction(send::update_contract(
                    &signer,
                    sender,
                    nonce.into(),
                    expiry,
                    payload,
                    energy.into(),
                ))
            })
            .await?;
        self.wait(&hash).await
    }

    /// `RegisterData` (≤ 256 bytes); waits for finalization.
    pub async fn register_data(&self, data: Vec<u8>) -> Result<TxOutcome, LedgerError> {
        let data = RegisteredData::try_from(data)
            .map_err(|_| LedgerError::Other("register_data payload exceeds 256 bytes".into()))?;
        let signer = self.signer.clone();
        let sender = self.signer.address;
        let hash = self
            .submit_payload(move |nonce, expiry| {
                BlockItem::AccountTransaction(send::register_data(&signer, sender, nonce.into(), expiry, data))
            })
            .await?;
        self.wait(&hash).await
    }

    /// Arbitrary payload signed by this account (CLI use).
    pub async fn send_payload(&self, payload: Payload, energy: u64) -> Result<TxOutcome, LedgerError> {
        let signer = self.signer.clone();
        let sender = self.signer.address;
        let hash = self
            .submit_payload(move |nonce, expiry| {
                BlockItem::AccountTransaction(send::make_and_sign_transaction(
                    &signer,
                    sender,
                    nonce.into(),
                    expiry,
                    send::GivenEnergy::Add(energy.into()),
                    payload,
                ))
            })
            .await?;
        self.wait(&hash).await
    }
}

/// Parse `"contract.entrypoint"`.
pub fn receive_name(s: &str) -> Result<OwnedReceiveName, LedgerError> {
    OwnedReceiveName::new(s.to_string()).map_err(|e| LedgerError::Other(format!("receive name {s:?}: {e}")))
}

// ---------------------------------------------------------------------------
// gRPC ledger
// ---------------------------------------------------------------------------

/// A live Concordium node.
pub struct GrpcLedger {
    client: crate::sdk::v2::Client,
    pub endpoint: String,
}

impl GrpcLedger {
    pub async fn connect(endpoint: &str) -> anyhow::Result<Self> {
        use std::str::FromStr;
        let mut ep = crate::sdk::v2::Endpoint::from_str(endpoint)?
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30));
        if endpoint.starts_with("https") {
            ep = ep.tls_config(tonic::transport::ClientTlsConfig::new().with_enabled_roots())?;
        }
        let client = crate::sdk::v2::Client::new(ep).await?;
        Ok(Self {
            client,
            endpoint: endpoint.to_string(),
        })
    }

    pub fn client(&self) -> crate::sdk::v2::Client {
        self.client.clone()
    }
}

fn unavailable(e: impl std::fmt::Display) -> LedgerError {
    LedgerError::Unavailable(e.to_string())
}

fn to_h32(h: impl AsRef<[u8]>) -> Hash32 {
    let mut out = [0u8; 32];
    out.copy_from_slice(h.as_ref());
    out
}

#[async_trait]
impl Ledger for GrpcLedger {
    fn kind(&self) -> &'static str {
        "grpc"
    }

    fn grpc_client(&self) -> Option<crate::sdk::v2::Client> {
        Some(self.client())
    }

    async fn account(&self, addr: &AccountAddress) -> Result<AccountState, LedgerError> {
        use crate::sdk::v2::{BlockIdentifier, Upward};
        let mut c = self.client();
        let info = c
            .get_account_info(&(*addr).into(), BlockIdentifier::LastFinal)
            .await
            .map_err(|e| {
                if e.is_not_found() {
                    LedgerError::NotFound(format!("account {addr}"))
                } else {
                    unavailable(e)
                }
            })?
            .response;
        let access = match crate::sdk::types::AccountInfo::clone(&info) {
            ref i => match Upward::<crate::base::transactions::AccountAccessStructure>::from(i) {
                Upward::Known(a) => a,
                Upward::Unknown(_) => {
                    return Err(LedgerError::Other("unknown credential type on account".into()))
                }
            },
        };
        let access = AccessStructure {
            threshold: u8::from(access.threshold),
            credentials: access
                .keys
                .iter()
                .map(|(ci, ck)| {
                    (
                        ci.index,
                        CredentialKeys {
                            threshold: u8::from(ck.threshold),
                            keys: ck
                                .keys
                                .iter()
                                .map(|(ki, vk)| {
                                    let crate::base::id::types::VerifyKey::Ed25519VerifyKey(k) = vk;
                                    (ki.0, k.to_bytes())
                                })
                                .collect(),
                        },
                    )
                })
                .collect(),
        };
        let tokens = info
            .tokens
            .iter()
            .map(|t| {
                (
                    t.token_id.as_ref().to_string(),
                    (t.state.balance.value(), t.state.balance.decimals()),
                )
            })
            .collect();
        let next = c
            .get_next_account_sequence_number(addr)
            .await
            .map_err(unavailable)?
            .nonce
            .nonce;
        Ok(AccountState {
            address: addr.to_string(),
            next_nonce: next,
            ccd_micro: info.account_amount.micro_ccd(),
            access,
            tokens,
        })
    }

    async fn next_nonce(&self, addr: &AccountAddress) -> Result<u64, LedgerError> {
        let mut c = self.client();
        Ok(c.get_next_account_sequence_number(addr)
            .await
            .map_err(unavailable)?
            .nonce
            .nonce)
    }

    async fn submit(&self, item: &BlockItem<EncodedPayload>) -> Result<Hash32, LedgerError> {
        let mut c = self.client();
        match c.send_block_item(item).await {
            Ok(h) => Ok(to_h32(h)),
            Err(crate::sdk::endpoints::RPCError::CallError(status)) => Err(LedgerError::Rejected(format!(
                "{:?}: {}",
                status.code(),
                status.message()
            ))),
            Err(e) => Err(unavailable(e)),
        }
    }

    async fn wait_finalized(&self, hash: &Hash32, timeout: Duration) -> Result<TxOutcome, LedgerError> {
        use crate::sdk::types::RejectReason;
        use crate::sdk::v2::Upward;
        let mut c = self.client();
        let th = TransactionHash::new(*hash);
        let (block, summary) = tokio::time::timeout(timeout, c.wait_until_finalized(&th))
            .await
            .map_err(|_| LedgerError::Timeout(hex::encode(hash)))?
            .map_err(unavailable)?;
        let mut out = TxOutcome {
            tx_hash: hex::encode(hash),
            success: false,
            block_hash: Some(block.to_string()),
            reject_code: None,
            reject_reason: None,
            contract_events: vec![],
            return_value: None,
        };
        match summary.is_rejected_account_transaction() {
            Some(reason) => {
                if let Upward::Known(RejectReason::RejectedReceive { reject_reason, .. }) = &reason {
                    out.reject_code = Some(*reject_reason);
                }
                out.reject_reason = Some(format!("{reason:?}"));
            }
            None => {
                out.success = summary.is_success().known_or(()).unwrap_or(false);
                if let Some(logs) = summary.contract_update_logs() {
                    for (_, events) in logs.filter_map(|u| u.known()) {
                        out.contract_events.extend(events.iter().map(|e| e.to_string()));
                    }
                }
            }
        }
        Ok(out)
    }

    async fn invoke(
        &self,
        contract: ContractAddress,
        receive_name_s: &str,
        param: Vec<u8>,
        invoker: Option<AccountAddress>,
    ) -> Result<InvokeOutcome, LedgerError> {
        use crate::sdk::types::smart_contracts::{ContractContext, InvokeContractResult};
        use crate::sdk::types::RejectReason;
        use crate::sdk::v2::{BlockIdentifier, Upward};
        let mut c = self.client();
        let ctx = ContractContext {
            invoker: invoker.map(Address::Account),
            contract,
            amount: Amount::zero(),
            method: receive_name(receive_name_s)?,
            parameter: OwnedParameter::try_from(param).map_err(|e| LedgerError::Other(e.to_string()))?,
            energy: Some(3_000_000.into()),
        };
        let res = c
            .invoke_instance(BlockIdentifier::LastFinal, &ctx)
            .await
            .map_err(unavailable)?
            .response;
        Ok(match res {
            InvokeContractResult::Success { return_value, .. } => InvokeOutcome::Success {
                return_value: return_value.map(|r| r.value).unwrap_or_default(),
            },
            InvokeContractResult::Failure { reason, .. } => {
                let code = match &reason {
                    Upward::Known(RejectReason::RejectedReceive { reject_reason, .. }) => *reject_reason,
                    _ => 0,
                };
                InvokeOutcome::Reject {
                    code,
                    reason: format!("{reason:?}"),
                }
            }
        })
    }

    async fn global_context(&self) -> Result<GlobalContext<ArCurve>, LedgerError> {
        let mut c = self.client();
        Ok(c.get_cryptographic_parameters(crate::sdk::v2::BlockIdentifier::LastFinal)
            .await
            .map_err(unavailable)?
            .response)
    }
}

/// Decode contract events (e.g. `CordonEvent`) from a transaction outcome.
pub fn decode_events<T: crate::base::contracts_common::Deserial>(out: &TxOutcome) -> Vec<T> {
    out.contract_events
        .iter()
        .filter_map(|h| hex::decode(h).ok())
        .filter_map(|b| crate::mandate::from_return::<T>(&b).ok())
        .collect()
}

/// Connect to a gRPC node.
pub async fn connect_grpc(endpoint: &str) -> anyhow::Result<SharedLedger> {
    Ok(Arc::new(GrpcLedger::connect(endpoint).await?))
}
