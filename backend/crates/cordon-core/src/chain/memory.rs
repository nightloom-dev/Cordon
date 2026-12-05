//! In-process ledger simulator (see the [`super`] module docs).
//!
//! Faithfulness notes:
//! * Contracts are the real compiled modules (`contracts/*/concordium-out/
//!   module.wasm.v1`) executed by `concordium-smart-contract-testing`.
//! * Transaction admission mirrors the node: the sender's signatures must
//!   meet the account's access structure (credential + account thresholds,
//!   no invalid signatures), a sponsor's likewise; the nonce must be the
//!   next one; the fee payer (sponsor if present, else sender) must hold
//!   enough CCD for `energy × price`; expired transactions are refused.
//! * Executed payloads: PLT `TokenUpdate` transfers, `Update` (contract
//!   calls), `RegisterData`, CCD `Transfer`. Others are included but fail
//!   with a "not simulated" reject.
//! * Error strings from this simulator are prefixed with `[memory-ledger]`;
//!   they are *not* the node's literal error messages.

use super::*;
use crate::base::{
    contracts_common::{Duration as CDuration, OwnedContractName},
    protocol_level_tokens::TokenOperation,
    transactions::InitContractPayload,
};
use crate::tx::check_signatures;
use concordium_smart_contract_testing as cst;
use std::collections::HashMap;
use std::sync::Mutex;

/// micro-CCD charged per unit of energy (flat; the testnet rate is similar
/// in magnitude).
pub const MICRO_CCD_PER_ENERGY: u64 = 1;

struct MemAccount {
    access: AccessStructure,
    next_nonce: u64,
    ccd: u64,
    tokens: BTreeMap<String, u64>,
}

struct State {
    chain: cst::Chain,
    accounts: BTreeMap<AccountAddress, MemAccount>,
    token_decimals: BTreeMap<String, u8>,
    outcomes: HashMap<Hash32, TxOutcome>,
    registered_data: Vec<(Hash32, AccountAddress, Vec<u8>)>,
    time_offset_ms: u64,
    counter: u64,
    /// Public contract address -> simulated one (`alias_contract`).
    aliases: BTreeMap<ContractAddress, ContractAddress>,
}

/// See the module docs.
pub struct MemoryLedger {
    state: Mutex<State>,
    gctx: GlobalContext<ArCurve>,
}

/// Account used as invoker for read-only calls without an explicit invoker.
fn view_invoker() -> AccountAddress {
    crate::address::account_from_seed("memory-ledger-view-invoker")
}

fn mem_err(e: impl std::fmt::Display) -> LedgerError {
    LedgerError::Rejected(format!("[memory-ledger] {e}"))
}

impl Default for MemoryLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryLedger {
    pub fn new() -> Self {
        let now = crate::now_ms();
        let mut chain = cst::Chain::new_with_time(cst::Timestamp::from_timestamp_millis(now));
        chain.create_account(cst::Account::new(view_invoker(), cst::Amount::from_ccd(1_000_000_000)));
        Self {
            state: Mutex::new(State {
                chain,
                accounts: BTreeMap::new(),
                token_decimals: BTreeMap::new(),
                outcomes: HashMap::new(),
                registered_data: vec![],
                time_offset_ms: 0,
                counter: 0,
                aliases: BTreeMap::new(),
            }),
            gctx: GlobalContext::generate("cordon-memory-ledger".into()),
        }
    }

    /// Current simulated time in ms (wall clock + offset).
    pub fn now_ms(&self) -> u64 {
        let s = self.state.lock().unwrap();
        crate::now_ms() + s.time_offset_ms
    }

    /// Move simulated time forward (tests: consent TTL, daily windows).
    pub fn advance_time(&self, ms: u64) {
        let mut s = self.state.lock().unwrap();
        s.time_offset_ms += ms;
        Self::sync_time(&mut s);
    }

    fn sync_time(s: &mut State) {
        let target = crate::now_ms() + s.time_offset_ms;
        let cur = s.chain.block_time().timestamp_millis();
        if target > cur {
            let _ = s.chain.tick_block_time(CDuration::from_millis(target - cur));
        }
    }

    /// Answer calls to `public` with the contract at `actual`. The simulated
    /// chain numbers its contracts from 0; this lets it stand in for a
    /// contract under its testnet address (e.g. the CIS-8004 registry at
    /// `<12802,0>`, which badges encode).
    pub fn alias_contract(&self, public: ContractAddress, actual: ContractAddress) {
        if public != actual {
            self.state.lock().unwrap().aliases.insert(public, actual);
        }
    }

    fn resolve(s: &State, c: ContractAddress) -> ContractAddress {
        s.aliases.get(&c).copied().unwrap_or(c)
    }

    /// Register a PLT (id, decimals).
    pub fn create_token(&self, token_id: &str, decimals: u8) {
        self.state
            .lock()
            .unwrap()
            .token_decimals
            .insert(token_id.to_string(), decimals);
    }

    /// Create an account with the given access structure and CCD balance.
    pub fn create_account(&self, address: AccountAddress, access: AccessStructure, ccd_micro: u64) {
        let mut s = self.state.lock().unwrap();
        // Contract-level fees are not modelled per account; give every
        // account a large balance inside the contract engine.
        s.chain
            .create_account(cst::Account::new(address, cst::Amount::from_ccd(1_000_000_000)));
        s.accounts.insert(
            address,
            MemAccount {
                access,
                next_nonce: 1,
                ccd: ccd_micro,
                tokens: BTreeMap::new(),
            },
        );
    }

    pub fn has_account(&self, address: &AccountAddress) -> bool {
        self.state.lock().unwrap().accounts.contains_key(address)
    }

    /// Mint PLT units to an account.
    pub fn mint(&self, address: &AccountAddress, token_id: &str, amount: u64) -> anyhow::Result<()> {
        let mut s = self.state.lock().unwrap();
        anyhow::ensure!(s.token_decimals.contains_key(token_id), "unknown token {token_id}");
        let acc = s
            .accounts
            .get_mut(address)
            .ok_or_else(|| anyhow::anyhow!("unknown account {address}"))?;
        *acc.tokens.entry(token_id.to_string()).or_default() += amount;
        Ok(())
    }

    pub fn set_ccd(&self, address: &AccountAddress, ccd_micro: u64) {
        if let Some(a) = self.state.lock().unwrap().accounts.get_mut(address) {
            a.ccd = ccd_micro;
        }
    }

    /// Replace an account's access structure (simulates `UpdateCredentialKeys`).
    pub fn set_access(&self, address: &AccountAddress, access: AccessStructure) {
        if let Some(a) = self.state.lock().unwrap().accounts.get_mut(address) {
            a.access = access;
        }
    }

    /// Deploy a module and initialise a contract; returns its address.
    pub fn deploy_and_init(
        &self,
        module_path: &std::path::Path,
        contract_name: &str,
        param: Vec<u8>,
        sender: AccountAddress,
    ) -> anyhow::Result<ContractAddress> {
        let bytes = std::fs::read(module_path)
            .map_err(|e| anyhow::anyhow!("loading {}: {e}", module_path.display()))?;
        self.deploy_and_init_bytes(&bytes, contract_name, param, sender)
    }

    /// Deploy a versioned module (`module.wasm.v1` bytes) and initialise a
    /// contract; returns its address.
    pub fn deploy_and_init_bytes(
        &self,
        module_bytes: &[u8],
        contract_name: &str,
        param: Vec<u8>,
        sender: AccountAddress,
    ) -> anyhow::Result<ContractAddress> {
        let module: crate::base::smart_contracts::WasmModule =
            crate::base::common::from_bytes(&mut std::io::Cursor::new(module_bytes))
                .map_err(|e| anyhow::anyhow!("parsing module of {contract_name}: {e}"))?;
        let mut s = self.state.lock().unwrap();
        Self::sync_time(&mut s);
        let deployed = s
            .chain
            .module_deploy_v1(cst::Signer::with_one_key(), sender, module)
            .map_err(|e| anyhow::anyhow!("deploy {contract_name}: {e:?}"))?;
        let init = s
            .chain
            .contract_init(
                cst::Signer::with_one_key(),
                sender,
                cst::Energy::from(1_000_000),
                InitContractPayload {
                    amount: cst::Amount::zero(),
                    mod_ref: deployed.module_reference,
                    init_name: OwnedContractName::new(format!("init_{contract_name}"))?,
                    param: OwnedParameter::try_from(param)?,
                },
            )
            .map_err(|e| anyhow::anyhow!("init {contract_name}: {e:?}"))?;
        Ok(init.contract_address)
    }

    /// Execute a contract update directly as `sender` (no signatures / fees;
    /// stands in for a wallet-signed transaction in tests and dev endpoints).
    /// Returns a synthetic transaction hash and the outcome.
    pub fn update_as(
        &self,
        sender: AccountAddress,
        contract: ContractAddress,
        receive_name: &str,
        param: Vec<u8>,
    ) -> Result<TxOutcome, LedgerError> {
        let mut s = self.state.lock().unwrap();
        Self::sync_time(&mut s);
        s.counter += 1;
        let hash = crate::hashing::sha256(
            format!("memory-tx|{}|{}|{receive_name}|{}", s.counter, sender, hex::encode(&param)).as_bytes(),
        );
        if let Some(a) = s.accounts.get_mut(&sender) {
            a.next_nonce += 1;
        }
        let out = Self::exec_update(&mut s, sender, contract, receive_name, param, 3_000_000, hash)?;
        s.outcomes.insert(hash, out.clone());
        Ok(out)
    }

    fn exec_update(
        s: &mut State,
        sender: AccountAddress,
        contract: ContractAddress,
        receive_name_s: &str,
        param: Vec<u8>,
        energy: u64,
        hash: Hash32,
    ) -> Result<TxOutcome, LedgerError> {
        let payload = UpdateContractPayload {
            amount: Amount::zero(),
            address: Self::resolve(s, contract),
            receive_name: receive_name(receive_name_s)?,
            message: OwnedParameter::try_from(param).map_err(mem_err)?,
        };
        let res = s.chain.contract_update(
            cst::Signer::with_one_key(),
            sender,
            Address::Account(sender),
            cst::Energy::from(energy),
            payload,
        );
        Ok(match res {
            Ok(ok) => TxOutcome {
                tx_hash: hex::encode(hash),
                success: true,
                block_hash: Some(format!("memory-block-{}", s.counter)),
                reject_code: None,
                reject_reason: None,
                contract_events: ok
                    .events()
                    .flat_map(|(_, evs)| evs.iter().map(|e| e.to_string()))
                    .collect(),
                return_value: Some(hex::encode(&ok.return_value)),
            },
            Err(e) => TxOutcome {
                tx_hash: hex::encode(hash),
                success: false,
                block_hash: Some(format!("memory-block-{}", s.counter)),
                reject_code: e.reject_code(),
                reject_reason: Some(match e.reject_code() {
                    Some(c) => format!("RejectedReceive {{ reject_reason: {c}, receive_name: {receive_name_s} }}"),
                    None => format!("{:?}", e.kind),
                }),
                contract_events: vec![],
                return_value: e.return_value().map(hex::encode),
            },
        })
    }

    /// Data registered with `RegisterData` (most recent last).
    pub fn registered_data(&self) -> Vec<(String, String, Vec<u8>)> {
        self.state
            .lock()
            .unwrap()
            .registered_data
            .iter()
            .map(|(h, a, d)| (hex::encode(h), a.to_string(), d.clone()))
            .collect()
    }

    pub fn outcome(&self, hash: &Hash32) -> Option<TxOutcome> {
        self.state.lock().unwrap().outcomes.get(hash).cloned()
    }

    fn charge_and_bump(
        s: &mut State,
        sender: AccountAddress,
        payer: AccountAddress,
        nonce: u64,
        energy: u64,
        expiry: u64,
    ) -> Result<(), LedgerError> {
        let now_s = (crate::now_ms() + s.time_offset_ms) / 1000;
        if expiry <= now_s {
            return Err(mem_err(format!("transaction expired (expiry {expiry} <= now {now_s})")));
        }
        let acc = s
            .accounts
            .get(&sender)
            .ok_or_else(|| mem_err(format!("sender account {sender} does not exist")))?;
        if nonce != acc.next_nonce {
            return Err(mem_err(format!(
                "nonce {nonce} is not the next nonce {} of {sender} (duplicate or out of order)",
                acc.next_nonce
            )));
        }
        let fee = energy * MICRO_CCD_PER_ENERGY;
        let payer_acc = s
            .accounts
            .get(&payer)
            .ok_or_else(|| mem_err(format!("fee payer {payer} does not exist")))?;
        if payer_acc.ccd < fee {
            return Err(mem_err(format!(
                "fee payer {payer} has {} microCCD, cannot pay the {fee} microCCD deposit for {energy} NRG",
                payer_acc.ccd
            )));
        }
        s.accounts.get_mut(&payer).unwrap().ccd -= fee;
        s.accounts.get_mut(&sender).unwrap().next_nonce += 1;
        Ok(())
    }

    fn exec_payload(
        s: &mut State,
        sender: AccountAddress,
        payload: &EncodedPayload,
        energy: u64,
        hash: Hash32,
    ) -> Result<TxOutcome, LedgerError> {
        s.counter += 1;
        let mut out = TxOutcome {
            tx_hash: hex::encode(hash),
            success: false,
            block_hash: Some(format!("memory-block-{}", s.counter)),
            reject_code: None,
            reject_reason: None,
            contract_events: vec![],
            return_value: None,
        };
        let decoded = match payload.decode() {
            Ok(p) => p,
            Err(e) => {
                out.reject_reason = Some(format!("SerializationFailure: {e}"));
                return Ok(out);
            }
        };
        match decoded {
            Payload::TokenUpdate { payload } => {
                let token = payload.token_id.as_ref().to_string();
                let Some(&decimals) = s.token_decimals.get(&token) else {
                    out.reject_reason = Some(format!("NonExistentTokenId({token})"));
                    return Ok(out);
                };
                let ops = match payload.decode_operations() {
                    Ok(o) => o,
                    Err(e) => {
                        out.reject_reason = Some(format!("TokenUpdateTransactionFailed: cbor {e:?}"));
                        return Ok(out);
                    }
                };
                // Validate all, then apply all (atomic).
                let mut balances: BTreeMap<AccountAddress, i128> = BTreeMap::new();
                for op in &ops.operations {
                    let crate::base::common::upward::Upward::Known(TokenOperation::Transfer(t)) = op else {
                        out.reject_reason = Some(
                            "TokenUpdateTransactionFailed: operation not simulated / not authorized".into(),
                        );
                        return Ok(out);
                    };
                    if t.amount.decimals() != decimals {
                        out.reject_reason = Some(format!(
                            "TokenUpdateTransactionFailed: amount has {} decimals, token has {decimals}",
                            t.amount.decimals()
                        ));
                        return Ok(out);
                    }
                    if !s.accounts.contains_key(&t.recipient.address) {
                        out.reject_reason = Some(format!(
                            "TokenUpdateTransactionFailed: recipient {} does not exist",
                            t.recipient.address
                        ));
                        return Ok(out);
                    }
                    *balances.entry(sender).or_default() -= t.amount.value() as i128;
                    *balances.entry(t.recipient.address).or_default() += t.amount.value() as i128;
                }
                for (a, delta) in &balances {
                    let have = s.accounts[a].tokens.get(&token).copied().unwrap_or(0) as i128;
                    if have + delta < 0 {
                        out.reject_reason = Some(format!(
                            "TokenUpdateTransactionFailed: TokenBalanceInsufficient (have {have}, need {})",
                            -delta
                        ));
                        return Ok(out);
                    }
                }
                for (a, delta) in balances {
                    let e = s.accounts.get_mut(&a).unwrap().tokens.entry(token.clone()).or_default();
                    *e = (*e as i128 + delta) as u64;
                }
                out.success = true;
            }
            Payload::Update { payload } => {
                let rn = payload.receive_name.as_receive_name().get_chain_name().to_string();
                return Self::exec_update(
                    s,
                    sender,
                    payload.address,
                    &rn,
                    payload.message.as_ref().to_vec(),
                    energy.max(10_000),
                    hash,
                );
            }
            Payload::RegisterData { data } => {
                let bytes: Vec<u8> = data.as_ref().to_vec();
                s.registered_data.push((hash, sender, bytes));
                out.success = true;
            }
            Payload::Transfer { to_address, amount } => {
                let amt = amount.micro_ccd();
                if !s.accounts.contains_key(&to_address) {
                    out.reject_reason = Some(format!("InvalidAccountReference({to_address})"));
                } else if s.accounts[&sender].ccd < amt {
                    out.reject_reason = Some("AmountTooLarge".into());
                } else {
                    s.accounts.get_mut(&sender).unwrap().ccd -= amt;
                    s.accounts.get_mut(&to_address).unwrap().ccd += amt;
                    out.success = true;
                }
            }
            other => {
                out.reject_reason = Some(format!(
                    "[memory-ledger] payload {:?} is not simulated",
                    other.transaction_type()
                ));
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl Ledger for MemoryLedger {
    fn kind(&self) -> &'static str {
        "memory"
    }

    fn now_ms(&self) -> u64 {
        MemoryLedger::now_ms(self)
    }

    async fn account(&self, addr: &AccountAddress) -> Result<AccountState, LedgerError> {
        let s = self.state.lock().unwrap();
        let a = s
            .accounts
            .get(addr)
            .ok_or_else(|| LedgerError::NotFound(format!("account {addr}")))?;
        Ok(AccountState {
            address: addr.to_string(),
            next_nonce: a.next_nonce,
            ccd_micro: a.ccd,
            access: a.access.clone(),
            tokens: a
                .tokens
                .iter()
                .map(|(t, v)| (t.clone(), (*v, s.token_decimals.get(t).copied().unwrap_or(0))))
                .collect(),
        })
    }

    async fn submit(&self, item: &BlockItem<EncodedPayload>) -> Result<Hash32, LedgerError> {
        let hash = to_h32(item.hash());
        let mut s = self.state.lock().unwrap();
        Self::sync_time(&mut s);
        if s.outcomes.contains_key(&hash) {
            return Err(mem_err("duplicate transaction"));
        }
        let out = match item {
            BlockItem::AccountTransactionV1(tx) => {
                let sign_hash = {
                    let h = crate::base::transactions::compute_transaction_sign_hash_v1(&tx.header, &tx.payload);
                    to_h32(h)
                };
                let sender = tx.header.sender;
                let access = &s
                    .accounts
                    .get(&sender)
                    .ok_or_else(|| mem_err(format!("sender account {sender} does not exist")))?
                    .access;
                let report = check_signatures(access, &sign_hash, &tx.signatures.sender);
                if !report.threshold_met {
                    return Err(mem_err(format!(
                        "transaction signature verification failed for {sender}: {} valid signature(s) {:?}, invalid {:?}; account requires {} credential(s) / {} signature(s)",
                        report.valid.len(),
                        report.valid,
                        report.invalid,
                        access.threshold,
                        access.required_signatures()
                    )));
                }
                let payer = match tx.header.sponsor {
                    Some(sp) => {
                        let sig = tx
                            .signatures
                            .sponsor
                            .as_ref()
                            .ok_or_else(|| mem_err("sponsored transaction without sponsor signature"))?;
                        let sp_access = &s
                            .accounts
                            .get(&sp)
                            .ok_or_else(|| mem_err(format!("sponsor account {sp} does not exist")))?
                            .access;
                        let r = check_signatures(sp_access, &sign_hash, sig);
                        if !r.threshold_met {
                            return Err(mem_err(format!("sponsor signature verification failed for {sp}")));
                        }
                        sp
                    }
                    None => {
                        if tx.signatures.sponsor.is_some() {
                            return Err(mem_err("sponsor signature present without sponsor"));
                        }
                        sender
                    }
                };
                let energy = tx.header.energy_amount.energy;
                Self::charge_and_bump(&mut s, sender, payer, tx.header.nonce.nonce, energy, tx.header.expiry.seconds)?;
                Self::exec_payload(&mut s, sender, &tx.payload, energy, hash)?
            }
            BlockItem::AccountTransaction(tx) => {
                let h = crate::base::transactions::compute_transaction_sign_hash(&tx.header, &tx.payload);
                let sign_hash = to_h32(h);
                let sender = tx.header.sender;
                let access = &s
                    .accounts
                    .get(&sender)
                    .ok_or_else(|| mem_err(format!("sender account {sender} does not exist")))?
                    .access;
                let report = check_signatures(access, &sign_hash, &tx.signature);
                if !report.threshold_met {
                    return Err(mem_err(format!(
                        "transaction signature verification failed for {sender}: {} valid signature(s), account requires {}",
                        report.valid.len(),
                        access.required_signatures()
                    )));
                }
                let energy = tx.header.energy_amount.energy;
                Self::charge_and_bump(&mut s, sender, sender, tx.header.nonce.nonce, energy, tx.header.expiry.seconds)?;
                Self::exec_payload(&mut s, sender, &tx.payload, energy, hash)?
            }
            _ => return Err(mem_err("only account transactions are simulated")),
        };
        s.outcomes.insert(hash, out);
        Ok(hash)
    }

    async fn wait_finalized(&self, hash: &Hash32, _timeout: Duration) -> Result<TxOutcome, LedgerError> {
        self.outcome(hash)
            .ok_or_else(|| LedgerError::NotFound(format!("transaction {}", hex::encode(hash))))
    }

    async fn invoke(
        &self,
        contract: ContractAddress,
        receive_name_s: &str,
        param: Vec<u8>,
        invoker: Option<AccountAddress>,
    ) -> Result<InvokeOutcome, LedgerError> {
        let mut s = self.state.lock().unwrap();
        Self::sync_time(&mut s);
        let invoker = invoker
            .filter(|a| s.chain.account_exists(*a))
            .unwrap_or_else(view_invoker);
        let payload = UpdateContractPayload {
            amount: Amount::zero(),
            address: Self::resolve(&s, contract),
            receive_name: receive_name(receive_name_s)?,
            message: OwnedParameter::try_from(param).map_err(mem_err)?,
        };
        match s.chain.contract_invoke(invoker, Address::Account(invoker), cst::Energy::from(3_000_000), payload) {
            Ok(ok) => Ok(InvokeOutcome::Success {
                return_value: ok.return_value,
            }),
            Err(e) => Ok(InvokeOutcome::Reject {
                code: e.reject_code().unwrap_or(0),
                reason: format!("{:?}", e.kind),
            }),
        }
    }

    async fn global_context(&self) -> Result<GlobalContext<ArCurve>, LedgerError> {
        Ok(self.gctx.clone())
    }
}


