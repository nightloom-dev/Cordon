//! Typed client for the `cordon_mandate` contract (views through
//! `invokeContract`, updates through the Guardian account).

use cordon_core::base::contracts_common::{AccountAddress, ContractAddress, Deserial};
use cordon_core::chain::{InvokeOutcome, LedgerError, SharedLedger, TxOutcome};
use cordon_core::errors::{RejectCode, Rejection};
use cordon_core::mandate::{
    from_return, to_param, ApproveConsentParams, AuditRoot, CheckDrawOk, CheckDrawParams, ConfigView,
    GetMandateParams, HashSha2256, ListMandatesParams, MandateView, PendingConsent, CONTRACT_NAME,
};

/// Energy for Guardian-sent `cordon_mandate` updates.
pub const MANDATE_UPDATE_ENERGY: u64 = 60_000;
/// Energy for Guardian-sent CIS-4 registry updates.
pub const CIS4_UPDATE_ENERGY: u64 = 60_000;

/// Map an on-chain reject code of `cordon_mandate` to a [`Rejection`].
pub fn contract_rejection(code: i32, reason: &str) -> Rejection {
    match RejectCode::from_contract_code(code) {
        Some(c) => Rejection::new(c, format!("cordon_mandate rejected with {} ({code})", c.as_str())),
        None => Rejection::new(
            RejectCode::ChainUnavailable,
            format!("contract call failed ({code}): {reason}"),
        ),
    }
}

/// Map a failed update outcome to a [`Rejection`].
pub fn outcome_rejection(out: &TxOutcome) -> Rejection {
    match out.reject_code {
        Some(code) => contract_rejection(code, out.reject_reason.as_deref().unwrap_or("")),
        None => Rejection::new(
            RejectCode::ChainUnavailable,
            format!(
                "transaction {} failed: {}",
                out.tx_hash,
                out.reject_reason.as_deref().unwrap_or("unknown reason")
            ),
        ),
    }
}

fn ledger_rejection(e: LedgerError) -> Rejection {
    Rejection::new(RejectCode::ChainUnavailable, e.to_string())
}

#[derive(Clone)]
pub struct MandateClient {
    pub ledger: SharedLedger,
    pub contract: ContractAddress,
}

impl MandateClient {
    pub fn new(ledger: SharedLedger, contract: ContractAddress) -> Self {
        Self { ledger, contract }
    }

    pub fn receive_name(entry: &str) -> String {
        format!("{CONTRACT_NAME}.{entry}")
    }

    async fn view<R: Deserial>(
        &self,
        entry: &str,
        param: Vec<u8>,
        invoker: Option<AccountAddress>,
    ) -> Result<Result<R, (i32, String)>, LedgerError> {
        match self
            .ledger
            .invoke(self.contract, &Self::receive_name(entry), param, invoker)
            .await?
        {
            InvokeOutcome::Success { return_value } => Ok(Ok(from_return(&return_value)
                .map_err(|e| LedgerError::Other(format!("{entry}: {e}")))?)),
            InvokeOutcome::Reject { code, reason } => Ok(Err((code, reason))),
        }
    }

    pub async fn get_mandate(&self, id: u64) -> Result<Option<MandateView>, LedgerError> {
        match self
            .view::<MandateView>("get_mandate", to_param(&GetMandateParams { mandate_id: id }), None)
            .await?
        {
            Ok(v) => Ok(Some(v)),
            Err((code, _)) if Some(code) == RejectCode::MandateNotFound.contract_code() => Ok(None),
            Err((code, reason)) => Err(LedgerError::Other(format!("get_mandate rejected ({code}): {reason}"))),
        }
    }

    /// All mandates (paged through `list_mandates`).
    pub async fn list_all(&self) -> Result<Vec<MandateView>, LedgerError> {
        let mut out = vec![];
        let mut from = 1u64;
        loop {
            let page = match self
                .view::<Vec<MandateView>>("list_mandates", to_param(&ListMandatesParams { from, limit: 50 }), None)
                .await?
            {
                Ok(p) => p,
                Err((code, reason)) => {
                    return Err(LedgerError::Other(format!("list_mandates rejected ({code}): {reason}")))
                }
            };
            let n = page.len();
            if let Some(last) = page.last() {
                from = last.node.id + 1;
            }
            out.extend(page);
            if n < 50 {
                break;
            }
        }
        Ok(out)
    }

    /// `check_draw` simulation. Contract rejections are returned as
    /// `Ok(Err(rejection))`; infrastructure failures as `Err`.
    pub async fn check_draw(
        &self,
        p: &CheckDrawParams,
        invoker: Option<AccountAddress>,
    ) -> Result<Result<CheckDrawOk, Rejection>, LedgerError> {
        Ok(self
            .view::<CheckDrawOk>("check_draw", to_param(p), invoker)
            .await?
            .map_err(|(code, reason)| contract_rejection(code, &reason)))
    }

    pub async fn get_consent(&self, intent: [u8; 32]) -> Result<Option<PendingConsent>, LedgerError> {
        match self
            .view::<Option<PendingConsent>>(
                "get_consent",
                to_param(&ApproveConsentParams {
                    intent_hash: HashSha2256(intent),
                }),
                None,
            )
            .await?
        {
            Ok(c) => Ok(c),
            Err((code, reason)) => Err(LedgerError::Other(format!("get_consent rejected ({code}): {reason}"))),
        }
    }

    pub async fn get_audit_root(&self, epoch: u64) -> Result<Option<AuditRoot>, LedgerError> {
        match self.view::<Option<AuditRoot>>("get_audit_root", to_param(&epoch), None).await? {
            Ok(r) => Ok(r),
            Err((code, reason)) => Err(LedgerError::Other(format!("get_audit_root rejected ({code}): {reason}"))),
        }
    }

    pub async fn view_config(&self) -> Result<ConfigView, LedgerError> {
        match self.view::<ConfigView>("view_config", vec![], None).await? {
            Ok(c) => Ok(c),
            Err((code, reason)) => Err(LedgerError::Other(format!("view_config rejected ({code}): {reason}"))),
        }
    }

    /// The mandate and every ancestor, root first.
    pub async fn lineage(&self, view: &MandateView) -> Result<Vec<MandateView>, Rejection> {
        let mut out = vec![];
        for id in &view.node.ancestor_ids {
            match self.get_mandate(*id).await.map_err(ledger_rejection)? {
                Some(v) => out.push(v),
                None => {
                    return Err(Rejection::new(
                        RejectCode::MandateNotFound,
                        format!("ancestor mandate {id} not found"),
                    ))
                }
            }
        }
        out.push(view.clone());
        Ok(out)
    }

    /// The mandate and all its descendants (breadth first).
    pub async fn subtree(&self, view: &MandateView) -> Result<Vec<MandateView>, LedgerError> {
        let mut out = vec![view.clone()];
        let mut i = 0;
        while i < out.len() {
            let children = out[i].children.clone();
            for c in children {
                if let Some(v) = self.get_mandate(c).await? {
                    out.push(v);
                }
            }
            i += 1;
        }
        Ok(out)
    }
}

/// Parse a 32-byte hex hash (with or without `0x`).
pub fn parse_hash_hex(s: &str) -> Option<[u8; 32]> {
    let b = hex::decode(s.trim().trim_start_matches("0x")).ok()?;
    b.try_into().ok()
}
