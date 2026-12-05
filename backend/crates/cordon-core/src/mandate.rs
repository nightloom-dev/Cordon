//! Host-side mirror of the `cordon_mandate` contract wire types. Field order
//! and types are identical to `contracts/cordon-mandate/src/lib.rs` so the
//! binary (`Serial`/`Deserial`) encodings match exactly; the JSON views are
//! what the Guardian REST API returns (TECH_SPEC §4.1 `MandateView`).

// The contracts-common derive macros emit `concordium_std::…` paths.
use crate::base::contracts_common as concordium_std;
use concordium_std::{
    AccountAddress, ContractAddress, Deserial, ParseResult, PublicKeyEd25519, Read, Serial,
    Timestamp, Write,
};
use serde::Serialize;
use serde_json::{json, Value};

/// SHA-256 digest; same wire format as `concordium_std::HashSha2256`
/// (32 raw bytes, no length prefix).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct HashSha2256(pub [u8; 32]);

impl Serial for HashSha2256 {
    fn serial<W: Write>(&self, out: &mut W) -> Result<(), W::Err> {
        out.write_all(&self.0)
    }
}

impl Deserial for HashSha2256 {
    fn deserial<R: Read>(source: &mut R) -> ParseResult<Self> {
        Ok(HashSha2256(<[u8; 32]>::deserial(source)?))
    }
}

impl std::fmt::Display for HashSha2256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&hex::encode(self.0))
    }
}

pub const SCOPE_DATA: u64 = 1;
pub const SCOPE_REGULATED_GOODS: u64 = 2;
pub const SCOPE_COMPUTE: u64 = 4;

pub const CONTRACT_NAME: &str = "cordon_mandate";

#[derive(Serial, Deserial, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MandateStatus {
    Active,
    Paused,
    Revoked,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub enum P11LockRecipients {
    Any,
    Limited(Vec<AccountAddress>),
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct MandateNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub ancestor_ids: Vec<u64>,
    pub root_principal: AccountAddress,
    pub lock_account: AccountAddress,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub cis4_holder_key: PublicKeyEd25519,
    pub allowed_token_id: String,
    pub total_cap: u64,
    pub spent: u64,
    pub reserved_to_children: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub daily_spent: u64,
    pub daily_window_start: Timestamp,
    pub human_consent_threshold: u64,
    pub expiry: Timestamp,
    pub max_depth_remaining: u8,
    pub allowed_scope_mask: u64,
    pub recipients: P11LockRecipients,
    pub require_verified_merchant: bool,
    pub consent_anchor_hash: HashSha2256,
    pub vaa_anchor_hash: HashSha2256,
    pub status: MandateStatus,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct PendingConsent {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub merchant_token_id: Option<u64>,
    pub token_id: String,
    pub amount: u64,
    pub approved: bool,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub ttl_ms: u64,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct AuditRoot {
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
    pub anchored_at: Timestamp,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct InitParams {
    pub cis8004_registry: ContractAddress,
    pub cis4_registry: ContractAddress,
    pub guardian_account: AccountAddress,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct CreateMandateParams {
    pub lock_account: AccountAddress,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub cis4_holder_key: PublicKeyEd25519,
    pub allowed_token_id: String,
    pub total_cap: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub human_consent_threshold: u64,
    pub expiry: Timestamp,
    pub max_depth: u8,
    pub allowed_scope_mask: u64,
    pub recipients: P11LockRecipients,
    pub require_verified_merchant: bool,
    pub consent_anchor_hash: HashSha2256,
    pub vaa_anchor_hash: HashSha2256,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct SubDelegateParams {
    pub parent_id: u64,
    pub child_agent_account: AccountAddress,
    pub child_agent_token_id: u64,
    pub child_cis4_holder_key: PublicKeyEd25519,
    pub total_cap: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub human_consent_threshold: u64,
    pub expiry: Timestamp,
    pub allowed_scope_mask: u64,
    pub recipients: P11LockRecipients,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct CheckDrawParams {
    pub mandate_id: u64,
    pub caller_agent_account: AccountAddress,
    pub merchant_token_id: Option<u64>,
    pub pay_to: AccountAddress,
    pub token_id: String,
    pub amount: u64,
    pub scope_bit: u64,
    pub intent_hash: HashSha2256,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct CheckDrawOk {
    pub mandate_id: u64,
    pub lock_account: AccountAddress,
    pub root_principal: AccountAddress,
    pub available_after: u64,
    pub daily_remaining_after: u64,
    pub consent_used: bool,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct RequestConsentParams {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub merchant_token_id: Option<u64>,
    pub token_id: String,
    pub amount: u64,
    pub ttl_ms: u64,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct ApproveConsentParams {
    pub intent_hash: HashSha2256,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct RecordDrawParams {
    pub mandate_id: u64,
    pub decision_id: HashSha2256,
    pub amount: u64,
    pub tx_hash: HashSha2256,
    pub pay_to: AccountAddress,
    pub intent_hash: Option<HashSha2256>,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct RevokeBranchParams {
    pub mandate_id: u64,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct ReclaimParams {
    pub child_id: u64,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct AnchorAuditRootParams {
    pub epoch: u64,
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct GetMandateParams {
    pub mandate_id: u64,
}

#[derive(Serial, Deserial, Clone, Debug)]
pub struct ListMandatesParams {
    pub from: u64,
    pub limit: u32,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct MandateView {
    pub node: MandateNode,
    pub effective_revoked: bool,
    pub revoked_at: Option<Timestamp>,
    pub available: u64,
    pub children: Vec<u64>,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct ConfigView {
    pub cis8004_registry: ContractAddress,
    pub cis4_registry: ContractAddress,
    pub guardian_account: AccountAddress,
    pub next_mandate_id: u64,
}

#[derive(Serial, Deserial, Clone, Copy, PartialEq, Eq, Debug)]
pub enum P11LockCapability {
    Fund,
    Release,
    Send,
    Cancel,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct P11LockRole {
    pub account: AccountAddress,
    pub roles: Vec<P11LockCapability>,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct P11LockMetadata {
    pub mandate_id: u64,
    pub parent_id: Option<u64>,
    pub consent_anchor_hash: HashSha2256,
    pub vaa_anchor_hash: HashSha2256,
    pub enhanced_predicate_contract: ContractAddress,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub total_cap: u64,
    pub human_consent_threshold: u64,
    pub allowed_scope_mask: u64,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct P11LockConfigV0 {
    pub version: u8,
    pub variant: String,
    pub holders: Vec<AccountAddress>,
    pub roles: Vec<P11LockRole>,
    pub tokens: Vec<String>,
    pub recipients: P11LockRecipients,
    pub expiry: Timestamp,
    pub metadata: P11LockMetadata,
}

// --- events -----------------------------------------------------------------

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct MandateCreatedEvent {
    pub mandate_id: u64,
    pub root_principal: AccountAddress,
    pub lock_account: AccountAddress,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub total_cap: u64,
    pub expiry: Timestamp,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct SubMandateCreatedEvent {
    pub mandate_id: u64,
    pub parent_id: u64,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub total_cap: u64,
    pub depth: u8,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct ConsentRequestedEvent {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub amount: u64,
    pub expires_at: Timestamp,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct ConsentApprovedEvent {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub expires_at: Timestamp,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct DrawRecordedEvent {
    pub mandate_id: u64,
    pub decision_id: HashSha2256,
    pub amount: u64,
    pub tx_hash: HashSha2256,
    pub pay_to: AccountAddress,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct BranchRevokedEvent {
    pub mandate_id: u64,
    pub revoked_at: Timestamp,
    pub revoked_by: AccountAddress,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct BudgetReclaimedEvent {
    pub child_id: u64,
    pub parent_id: u64,
    pub amount: u64,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct AuditRootAnchoredEvent {
    pub epoch: u64,
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub enum CordonEvent {
    MandateCreated(MandateCreatedEvent),
    SubMandateCreated(SubMandateCreatedEvent),
    ConsentRequested(ConsentRequestedEvent),
    ConsentApproved(ConsentApprovedEvent),
    DrawRecorded(DrawRecordedEvent),
    BranchRevoked(BranchRevokedEvent),
    BudgetReclaimed(BudgetReclaimedEvent),
    AuditRootAnchored(AuditRootAnchoredEvent),
}

// --- helpers ----------------------------------------------------------------

/// Serialize a contract parameter.
pub fn to_param<T: Serial>(v: &T) -> Vec<u8> {
    concordium_std::to_bytes(v)
}

/// Deserialize a contract return value (must consume all bytes).
pub fn from_return<T: Deserial>(bytes: &[u8]) -> anyhow::Result<T> {
    concordium_std::from_bytes(bytes).map_err(|_| anyhow::anyhow!("cannot parse contract return value"))
}

pub fn hash(h: [u8; 32]) -> HashSha2256 {
    HashSha2256(h)
}

pub fn ts_ms(ms: u64) -> Timestamp {
    Timestamp::from_timestamp_millis(ms)
}

fn ts_iso(t: Timestamp) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(t.timestamp_millis() as i64)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

impl MandateStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            MandateStatus::Active => "Active",
            MandateStatus::Paused => "Paused",
            MandateStatus::Revoked => "Revoked",
        }
    }
}

impl P11LockRecipients {
    pub fn to_json(&self) -> Value {
        match self {
            P11LockRecipients::Any => json!("Any"),
            P11LockRecipients::Limited(v) => {
                json!(v.iter().map(|a| a.to_string()).collect::<Vec<_>>())
            }
        }
    }
}

/// Human-readable scope names of a scope mask.
pub fn scope_names(mask: u64) -> Vec<&'static str> {
    let mut v = vec![];
    if mask & SCOPE_DATA != 0 {
        v.push("data");
    }
    if mask & SCOPE_REGULATED_GOODS != 0 {
        v.push("regulatedGoods");
    }
    if mask & SCOPE_COMPUTE != 0 {
        v.push("compute");
    }
    v
}

/// Balances attached to a mandate view by the Guardian.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockBalances {
    pub plt_balance: Option<String>,
    pub ccd_balance: Option<String>,
}

impl MandateView {
    /// JSON `MandateView` of the Guardian API (TECH_SPEC §4.1).
    pub fn to_json(&self, balances: &LockBalances) -> Value {
        let n = &self.node;
        json!({
            "id": n.id,
            "mandateId": n.id,
            "parentId": n.parent_id,
            "ancestorIds": n.ancestor_ids,
            "depth": n.ancestor_ids.len(),
            "rootPrincipal": n.root_principal.to_string(),
            "lockAccount": n.lock_account.to_string(),
            "agentAccount": n.agent_account.to_string(),
            "agentTokenId": n.agent_token_id,
            "cis4HolderKey": hex::encode(n.cis4_holder_key.0),
            "allowedTokenId": n.allowed_token_id,
            "totalCap": n.total_cap.to_string(),
            "spent": n.spent.to_string(),
            "reservedToChildren": n.reserved_to_children.to_string(),
            "available": self.available.to_string(),
            "maxPerTx": n.max_per_tx.to_string(),
            "dailyLimit": n.daily_limit.to_string(),
            "dailySpent": n.daily_spent.to_string(),
            "dailyWindowStart": ts_iso(n.daily_window_start),
            "humanConsentThreshold": n.human_consent_threshold.to_string(),
            "expiry": ts_iso(n.expiry),
            "expiryMs": n.expiry.timestamp_millis(),
            "maxDepthRemaining": n.max_depth_remaining,
            "allowedScopeMask": n.allowed_scope_mask,
            "allowedScopes": scope_names(n.allowed_scope_mask),
            "recipients": n.recipients.to_json(),
            "requireVerifiedMerchant": n.require_verified_merchant,
            "consentAnchorHash": hex::encode(n.consent_anchor_hash.0),
            "vaaAnchorHash": hex::encode(n.vaa_anchor_hash.0),
            "status": n.status.as_str(),
            "effectiveRevoked": self.effective_revoked,
            "revokedAt": self.revoked_at.map(ts_iso),
            "children": self.children,
            "pltBalance": balances.plt_balance,
            "ccdBalance": balances.ccd_balance,
        })
    }
}

impl PendingConsent {
    pub fn to_json(&self, now_ms: u64) -> Value {
        json!({
            "intentHash": hex::encode(self.intent_hash.0),
            "mandateId": self.mandate_id,
            "payTo": self.pay_to.to_string(),
            "merchantTokenId": self.merchant_token_id,
            "tokenId": self.token_id,
            "amount": self.amount.to_string(),
            "approved": self.approved,
            "createdAt": ts_iso(self.created_at),
            "expiresAt": ts_iso(self.expires_at),
            "expiresAtMs": self.expires_at.timestamp_millis(),
            "expired": self.expires_at.timestamp_millis() < now_ms,
            "ttlMs": self.ttl_ms,
        })
    }
}

impl CordonEvent {
    pub fn name(&self) -> &'static str {
        match self {
            CordonEvent::MandateCreated(_) => "MandateCreated",
            CordonEvent::SubMandateCreated(_) => "SubMandateCreated",
            CordonEvent::ConsentRequested(_) => "ConsentRequested",
            CordonEvent::ConsentApproved(_) => "ConsentApproved",
            CordonEvent::DrawRecorded(_) => "DrawRecorded",
            CordonEvent::BranchRevoked(_) => "BranchRevoked",
            CordonEvent::BudgetReclaimed(_) => "BudgetReclaimed",
            CordonEvent::AuditRootAnchored(_) => "AuditRootAnchored",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_draw_params_layout() {
        let p = CheckDrawParams {
            mandate_id: 1,
            caller_agent_account: AccountAddress([1; 32]),
            merchant_token_id: Some(1822),
            pay_to: AccountAddress([2; 32]),
            token_id: "EUDemo".into(),
            amount: 2_000_000,
            scope_bit: 1,
            intent_hash: HashSha2256([3; 32]),
        };
        let b = to_param(&p);
        // u64 + 32 + (1 + 8) + 32 + (u32 len + 6) + u64 + u64 + 32
        assert_eq!(b.len(), 8 + 32 + 9 + 32 + 4 + 6 + 8 + 8 + 32);
        assert_eq!(&b[..8], &1u64.to_le_bytes());
        assert_eq!(b[40], 1); // Some tag
        assert_eq!(&b[81..85], &6u32.to_le_bytes()); // String length prefix
    }
}
