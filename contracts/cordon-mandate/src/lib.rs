//! # `cordon_mandate` — PLL-native spending mandates for AI agents
//!
//! On-chain policy & delegation layer of Cordon (TECH_SPEC §3.2).
//!
//! * A **mandate** is a node of a delegation tree (*MandateMesh*). Depth 0 is
//!   the root mandate created by the principal; depths 1..=7 are attenuated
//!   sub-mandates handed to orchestrators and (cross-chain, CIS-8 bound)
//!   sub-agents.
//! * Money never sits in this contract: PLT tokens (`EUDemo`/`EURR`) stay on
//!   the principal's 4-key / threshold-2 *Lock Account*. The contract is the
//!   predicate that the Guardian co-signer (`k3`) simulates before adding the
//!   second signature — and, after Protocol 11, the Enhanced PLL predicate.
//! * `check_draw` is the predicate. It rejects with the exact
//!   [`CordonError`] code (P11 names `LockSendNotAuthorized`,
//!   `LockTokenNotPermitted`, ...).
//! * `revoke_branch` is an O(1) kill-switch: every node stores its
//!   `ancestor_ids` (≤ 8) so a draw is refused as soon as the node *or any
//!   ancestor* appears in `revoked_nodes` — no loop over descendants.
//! * Merchants are verified with a synchronous read-only cross-contract call
//!   to the CIS-8004 Agent Registry (`<12802,0>` on testnet) entrypoint
//!   `agentOf`: the agent must be `Active` and its `agentWallet` must equal the
//!   `pay_to` address.
#![no_std]

extern crate alloc;
use alloc::vec;

use concordium_std::*;

/// Contract name as deployed on chain.
pub const CONTRACT_NAME: &str = "cordon_mandate";
/// Maximum number of levels below a root mandate (depth 0..=7).
pub const MAX_DEPTH: u8 = 7;
/// Upper bound on the number of ancestors stored in a node.
pub const MAX_ANCESTORS: usize = 8;
/// Length of the rolling daily window in milliseconds.
pub const DAY_MS: u64 = 86_400_000;
/// Longest accepted time-to-live of a pending human consent (1 hour).
pub const MAX_CONSENT_TTL_MS: u64 = 3_600_000;

/// Spending scope bits (`allowed_scope_mask`).
pub const SCOPE_DATA: u64 = 1;
pub const SCOPE_REGULATED_GOODS: u64 = 2;
pub const SCOPE_COMPUTE: u64 = 4;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Lifecycle status of a mandate node.
#[derive(Serialize, SchemaType, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MandateStatus {
    Active,
    Paused,
    Revoked,
}

/// Recipient policy, identical in meaning to `LockRecipients` of
/// `concordium-node@release/p11` (`Any` | `Limited([...])`).
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub enum P11LockRecipients {
    Any,
    Limited(Vec<AccountAddress>),
}

/// Rejection codes. The first block is frozen by TECH_SPEC §3.2 and aligned
/// with `concordium-node@release/p11` reject reasons; codes are assigned by
/// position (`Unauthorized = -1`, `MandateNotFound = -2`, ...). New variants
/// are only ever appended.
#[derive(Serialize, SchemaType, Reject, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CordonError {
    /// -1
    Unauthorized,
    /// -2
    MandateNotFound,
    /// -3 — P11 exact name.
    LockSendNotAuthorized,
    /// -4 — P11 exact name.
    LockTokenNotPermitted,
    /// -5 — P11 exact name.
    LockReleaseNotAuthorized,
    /// -6 — P11 exact name.
    LockCancelNotAuthorized,
    /// -7
    LockExpired,
    /// -8
    PerTxLimitExceeded,
    /// -9
    DailyLimitExceeded,
    /// -10
    TotalCapExceeded,
    /// -11
    RecipientNotEligible,
    /// -12
    RecipientCategoryDenied,
    /// -13
    MandateOrAncestorRevoked,
    /// -14
    AttenuationViolation,
    /// -15
    MaxDepthExceeded,
    /// -16
    HumanConsentRequired,
    /// -17
    ConsentNotFoundOrExpired,
    /// -18
    DuplicateDecisionId,
    /// -19
    Cis8004CallFailed,
    /// -20 — failed to parse the parameter.
    #[from(ParseError)]
    ParseParams,
    /// -21
    LogFull,
    /// -22
    LogMalformed,
    /// -23 — structurally invalid parameter (zero amount, bad TTL, ...).
    InvalidParams,
    /// -24 — `reclaim_revoked_child` on a child that is not revoked.
    NotRevoked,
    /// -25 — `reclaim_revoked_child` called twice for the same child.
    AlreadyReclaimed,
}

impl From<LogError> for CordonError {
    fn from(le: LogError) -> Self {
        match le {
            LogError::Full => Self::LogFull,
            LogError::Malformed => Self::LogMalformed,
        }
    }
}

pub type CordonResult<A> = Result<A, CordonError>;

/// A node of the MandateMesh tree.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct MandateNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    /// Root-first list of ancestor ids (len ≤ 8). Enables O(depth) cascading
    /// revocation checks without iterating over descendants.
    pub ancestor_ids: Vec<u64>,
    pub root_principal: AccountAddress,
    pub lock_account: AccountAddress,
    /// Concordium account of the agent (or the owner of its CIS-8 binding).
    pub agent_account: AccountAddress,
    /// Token id of the agent in the CIS-8004 registry.
    pub agent_token_id: u64,
    /// Ed25519 public key of the agent registered as `holderId` in CIS-4.
    pub cis4_holder_key: PublicKeyEd25519,
    /// PLT token id, e.g. `EUDemo` or `EURR`.
    pub allowed_token_id: String,
    /// All amounts are in atomic PLT units (decimals = 6).
    pub total_cap: u64,
    pub spent: u64,
    pub reserved_to_children: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub daily_spent: u64,
    pub daily_window_start: Timestamp,
    /// Draws strictly above this amount require an approved consent.
    pub human_consent_threshold: u64,
    pub expiry: Timestamp,
    pub max_depth_remaining: u8,
    /// bit0 = Data(1), bit1 = RegulatedGoods(2), bit2 = Compute(4).
    pub allowed_scope_mask: u64,
    pub recipients: P11LockRecipients,
    pub require_verified_merchant: bool,
    /// SHA-256 / `register_data` tx hash of the human consent text.
    pub consent_anchor_hash: HashSha2256,
    /// Tx hash of the Verify & Access audit anchor (VAA).
    pub vaa_anchor_hash: HashSha2256,
    pub status: MandateStatus,
}

impl MandateNode {
    /// Budget that is neither spent nor reserved for children.
    pub fn available(&self) -> u64 {
        self.total_cap
            .saturating_sub(self.spent)
            .saturating_sub(self.reserved_to_children)
    }

    /// Daily spending taking the rolling window into account.
    pub fn effective_daily_spent(&self, now: Timestamp) -> u64 {
        if window_expired(self.daily_window_start, now) {
            0
        } else {
            self.daily_spent
        }
    }

    /// Depth of the node in its tree (0 = root).
    pub fn depth(&self) -> usize { self.ancestor_ids.len() }
}

fn window_expired(start: Timestamp, now: Timestamp) -> bool {
    now.timestamp_millis().saturating_sub(start.timestamp_millis()) >= DAY_MS
}

/// A parked purchase above the human-consent threshold.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct PendingConsent {
    /// SHA-256(mandate_id ‖ pay_to ‖ token_id ‖ amount ‖ req_hash), computed
    /// off-chain by the Guardian.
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

/// Merkle root of the Guardian's EU AI Act Art. 12 audit log for an epoch.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct AuditRoot {
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
    pub anchored_at: Timestamp,
}

/// Contract state.
#[derive(Serial, DeserialWithState)]
#[concordium(state_parameter = "S")]
pub struct State<S = StateApi> {
    pub cis8004_registry: ContractAddress,
    pub cis4_registry: ContractAddress,
    pub guardian_account: AccountAddress,
    pub next_mandate_id: u64,
    pub mandates: StateMap<u64, MandateNode, S>,
    /// O(1) cascading revocation table: mandate id → revocation time.
    pub revoked_nodes: StateMap<u64, Timestamp, S>,
    /// Revoked children whose budget was already returned to the parent.
    pub reclaimed_nodes: StateSet<u64, S>,
    /// Direct children of every node (for tree views).
    pub children: StateMap<u64, Vec<u64>, S>,
    pub pending_consents: StateMap<HashSha2256, PendingConsent, S>,
    /// Replay protection: Guardian decision id → record time.
    pub processed_draws: StateMap<HashSha2256, Timestamp, S>,
    /// epoch → Merkle root of the Art. 12 audit log.
    pub audit_roots: StateMap<u64, AuditRoot, S>,
}

impl State {
    fn is_effectively_revoked(&self, node: &MandateNode) -> bool {
        node.status == MandateStatus::Revoked
            || self.revoked_nodes.get(&node.id).is_some()
            || node.ancestor_ids.iter().any(|id| self.revoked_nodes.get(id).is_some())
    }

    fn node(&self, id: u64) -> CordonResult<MandateNode> {
        self.mandates.get(&id).map(|n| n.clone()).ok_or(CordonError::MandateNotFound)
    }

    fn view(&self, node: MandateNode) -> MandateView {
        let effective_revoked = self.is_effectively_revoked(&node);
        let children = self.children.get(&node.id).map(|c| c.clone()).unwrap_or_default();
        MandateView {
            available: node.available(),
            effective_revoked,
            revoked_at: self.revoked_nodes.get(&node.id).map(|t| *t),
            children,
            node,
        }
    }
}

// ---------------------------------------------------------------------------
// CIS-8004 Agent Registry wire types (CIS-8004 v1.1, `agentOf`)
// ---------------------------------------------------------------------------

/// `AgentTokenId ::= (8: Byte) (id: Byte⁸)` — CIS-2 `TokenIdU64` wire form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgentTokenId(pub u64);

impl Serial for AgentTokenId {
    fn serial<W: Write>(&self, out: &mut W) -> Result<(), W::Err> {
        8u8.serial(out)?;
        self.0.serial(out)
    }
}

impl Deserial for AgentTokenId {
    fn deserial<R: Read>(source: &mut R) -> ParseResult<Self> {
        let len = u8::deserial(source)?;
        if len != 8 {
            return Err(ParseError::default());
        }
        Ok(AgentTokenId(u64::deserial(source)?))
    }
}

impl schema::SchemaType for AgentTokenId {
    fn get_type() -> schema::Type { schema::Type::ByteList(schema::SizeLength::U8) }
}

/// CIS-8 `ExternalKeyId ::= (namespace: String) (key_type: String) (public_key: Bytestring)`.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ExternalKeyId {
    pub namespace: String,
    pub key_type: String,
    pub public_key: Vec<u8>,
}

/// `ExternalRefKind ::= (0: Byte) (key: ExternalKeyId) // Cis8`.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub enum ExternalRefKind {
    Cis8(ExternalKeyId),
}

/// `ExternalReference ::= (contract_address: ContractAddress) (kind: ExternalRefKind)`.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ExternalReference {
    pub contract_address: ContractAddress,
    pub kind: ExternalRefKind,
}

/// `AgentStatus ::= (0: Byte) // Active | (1: Byte) // Revoked`.
#[derive(Serialize, SchemaType, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentStatus {
    Active,
    Revoked,
}

/// `AgentView` as returned by CIS-8004 `agentOf`.
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct AgentView {
    pub token_id: AgentTokenId,
    pub owner_account: AccountAddress,
    pub agent_uri: Option<String>,
    pub metadata_hash: Option<HashSha2256>,
    pub external_reference: Option<ExternalReference>,
    pub agent_wallet: Option<AccountAddress>,
    pub status: AgentStatus,
    pub registered_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub revocation_reason: Option<String>,
}

/// Entry point of the CIS-8004 registry used for merchant verification.
pub const CIS8004_AGENT_OF: EntrypointName<'static> = EntrypointName::new_unchecked("agentOf");

/// Check that `merchant_token_id` is an `Active` CIS-8004 agent whose
/// `agentWallet` equals `pay_to`.
fn verify_merchant(
    host: &Host<State>,
    registry: &ContractAddress,
    merchant_token_id: u64,
    pay_to: &AccountAddress,
) -> CordonResult<()> {
    let result = host.invoke_contract_read_only(
        registry,
        &AgentTokenId(merchant_token_id),
        CIS8004_AGENT_OF,
        Amount::zero(),
    );
    let view: AgentView = match result {
        Ok(Some(mut rv)) => rv.get().map_err(|_| CordonError::Cis8004CallFailed)?,
        Ok(None) => return Err(CordonError::Cis8004CallFailed),
        // `AgentNotFound` (or any other logic rejection) ⇒ not an eligible merchant.
        Err(CallContractError::LogicReject { .. }) => return Err(CordonError::RecipientNotEligible),
        Err(_) => return Err(CordonError::Cis8004CallFailed),
    };
    if view.status != AgentStatus::Active || view.agent_wallet.as_ref() != Some(pay_to) {
        return Err(CordonError::RecipientNotEligible);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Parameters, return values and events
// ---------------------------------------------------------------------------

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct InitParams {
    pub cis8004_registry: ContractAddress,
    pub cis4_registry: ContractAddress,
    pub guardian_account: AccountAddress,
}

/// All fields of a root `MandateNode` that the principal chooses.
#[derive(Serialize, SchemaType, Clone, Debug)]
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
    /// How many levels of sub-delegation are allowed below the root (0..=7).
    pub max_depth: u8,
    pub allowed_scope_mask: u64,
    pub recipients: P11LockRecipients,
    pub require_verified_merchant: bool,
    pub consent_anchor_hash: HashSha2256,
    pub vaa_anchor_hash: HashSha2256,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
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

#[derive(Serialize, SchemaType, Clone, Debug)]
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

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct CheckDrawOk {
    pub mandate_id: u64,
    pub lock_account: AccountAddress,
    pub root_principal: AccountAddress,
    /// Budget left on the node after this draw.
    pub available_after: u64,
    /// Daily allowance left after this draw.
    pub daily_remaining_after: u64,
    /// `true` if the draw is above the threshold and an approved consent was
    /// found for `intent_hash`.
    pub consent_used: bool,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct RequestConsentParams {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub merchant_token_id: Option<u64>,
    pub token_id: String,
    pub amount: u64,
    pub ttl_ms: u64,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct ApproveConsentParams {
    pub intent_hash: HashSha2256,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct RecordDrawParams {
    pub mandate_id: u64,
    pub decision_id: HashSha2256,
    pub amount: u64,
    pub tx_hash: HashSha2256,
    pub pay_to: AccountAddress,
    /// Consent consumed by this draw (single-use), if any.
    pub intent_hash: Option<HashSha2256>,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct RevokeBranchParams {
    pub mandate_id: u64,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct ReclaimParams {
    pub child_id: u64,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct AnchorAuditRootParams {
    pub epoch: u64,
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct GetMandateParams {
    pub mandate_id: u64,
}

#[derive(Serialize, SchemaType, Clone, Debug)]
pub struct ListMandatesParams {
    /// First mandate id to return (inclusive).
    pub from: u64,
    /// Maximum number of mandates (capped at 50).
    pub limit: u32,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct MandateView {
    pub node: MandateNode,
    pub effective_revoked: bool,
    pub revoked_at: Option<Timestamp>,
    pub available: u64,
    pub children: Vec<u64>,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ConfigView {
    pub cis8004_registry: ContractAddress,
    pub cis4_registry: ContractAddress,
    pub guardian_account: AccountAddress,
    pub next_mandate_id: u64,
}

/// `LockCapability` of `concordium-node@release/p11`.
#[derive(Serialize, SchemaType, Clone, Copy, PartialEq, Eq, Debug)]
pub enum P11LockCapability {
    Fund,
    Release,
    Send,
    Cancel,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct P11LockRole {
    pub account: AccountAddress,
    pub roles: Vec<P11LockCapability>,
}

/// Cordon-specific `metadata` of the exported lock (stored as opaque CBOR in
/// P11 `LockConfigV0.metadata`).
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct P11LockMetadata {
    pub mandate_id: u64,
    pub parent_id: Option<u64>,
    pub consent_anchor_hash: HashSha2256,
    pub vaa_anchor_hash: HashSha2256,
    /// This contract — becomes the Enhanced PLL predicate after P11.
    pub enhanced_predicate_contract: ContractAddress,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub total_cap: u64,
    pub human_consent_threshold: u64,
    pub allowed_scope_mask: u64,
}

/// 1-to-1 image of P11 `LockConfigV0` (`variant = simpleV0`).
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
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

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct MandateCreatedEvent {
    pub mandate_id: u64,
    pub root_principal: AccountAddress,
    pub lock_account: AccountAddress,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub total_cap: u64,
    pub expiry: Timestamp,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct SubMandateCreatedEvent {
    pub mandate_id: u64,
    pub parent_id: u64,
    pub agent_account: AccountAddress,
    pub agent_token_id: u64,
    pub total_cap: u64,
    pub depth: u8,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ConsentRequestedEvent {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub amount: u64,
    pub expires_at: Timestamp,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ConsentApprovedEvent {
    pub intent_hash: HashSha2256,
    pub mandate_id: u64,
    pub expires_at: Timestamp,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct DrawRecordedEvent {
    pub mandate_id: u64,
    pub decision_id: HashSha2256,
    pub amount: u64,
    pub tx_hash: HashSha2256,
    pub pay_to: AccountAddress,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct BranchRevokedEvent {
    pub mandate_id: u64,
    pub revoked_at: Timestamp,
    pub revoked_by: AccountAddress,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct BudgetReclaimedEvent {
    pub child_id: u64,
    pub parent_id: u64,
    pub amount: u64,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct AuditRootAnchoredEvent {
    pub epoch: u64,
    pub merkle_root: HashSha2256,
    pub entry_count: u64,
}

/// Events logged by the contract (tag = variant index).
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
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

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn sender_account(ctx: &ReceiveContext) -> CordonResult<AccountAddress> {
    match ctx.sender() {
        Address::Account(a) => Ok(a),
        Address::Contract(_) => Err(CordonError::Unauthorized),
    }
}

/// Is `child` an attenuation of `parent` (subset of recipients)?
fn recipients_attenuated(parent: &P11LockRecipients, child: &P11LockRecipients) -> bool {
    match (parent, child) {
        (P11LockRecipients::Any, _) => true,
        (P11LockRecipients::Limited(_), P11LockRecipients::Any) => false,
        (P11LockRecipients::Limited(p), P11LockRecipients::Limited(c)) => {
            c.iter().all(|a| p.contains(a))
        }
    }
}

/// The predicate (TECH_SPEC §3.2, steps 1–9, in this exact order).
fn check_draw_impl(
    host: &Host<State>,
    params: &CheckDrawParams,
    now: Timestamp,
) -> CordonResult<CheckDrawOk> {
    let state = host.state();
    let node = state.node(params.mandate_id)?;

    // (1) O(depth) cascading revocation.
    if state.is_effectively_revoked(&node) {
        return Err(CordonError::MandateOrAncestorRevoked);
    }
    // (2) Only the mandate's agent may draw.
    if node.status == MandateStatus::Paused || params.caller_agent_account != node.agent_account {
        return Err(CordonError::LockSendNotAuthorized);
    }
    // (3) Token.
    if params.token_id != node.allowed_token_id {
        return Err(CordonError::LockTokenNotPermitted);
    }
    // (4) Expiry.
    if now > node.expiry {
        return Err(CordonError::LockExpired);
    }
    // (5) Spending category.
    if params.scope_bit == 0 || (params.scope_bit & node.allowed_scope_mask) != params.scope_bit {
        return Err(CordonError::RecipientCategoryDenied);
    }
    // (6) Recipients allowlist.
    if let P11LockRecipients::Limited(list) = &node.recipients {
        if !list.contains(&params.pay_to) {
            return Err(CordonError::RecipientNotEligible);
        }
    }
    // (7) Verified merchant: CIS-8004 `agentOf` (Active + agentWallet == pay_to).
    if node.require_verified_merchant {
        let merchant = params.merchant_token_id.ok_or(CordonError::RecipientNotEligible)?;
        verify_merchant(host, &state.cis8004_registry, merchant, &params.pay_to)?;
    }
    // (8) Limits.
    if params.amount == 0 {
        return Err(CordonError::InvalidParams);
    }
    if params.amount > node.max_per_tx {
        return Err(CordonError::PerTxLimitExceeded);
    }
    let daily_spent = node.effective_daily_spent(now);
    let daily_after = daily_spent.checked_add(params.amount).ok_or(CordonError::DailyLimitExceeded)?;
    if daily_after > node.daily_limit {
        return Err(CordonError::DailyLimitExceeded);
    }
    let available = node.available();
    if params.amount > available {
        return Err(CordonError::TotalCapExceeded);
    }
    // (9) Human consent gate.
    let mut consent_used = false;
    if params.amount > node.human_consent_threshold {
        let consent = state
            .pending_consents
            .get(&params.intent_hash)
            .map(|c| c.clone())
            .ok_or(CordonError::HumanConsentRequired)?;
        if !consent.approved {
            return Err(CordonError::HumanConsentRequired);
        }
        if now > consent.expires_at
            || consent.mandate_id != params.mandate_id
            || consent.pay_to != params.pay_to
            || consent.token_id != params.token_id
            || consent.amount != params.amount
        {
            return Err(CordonError::ConsentNotFoundOrExpired);
        }
        consent_used = true;
    }
    Ok(CheckDrawOk {
        mandate_id: node.id,
        lock_account: node.lock_account,
        root_principal: node.root_principal,
        available_after: available - params.amount,
        daily_remaining_after: node.daily_limit - daily_after,
        consent_used,
    })
}

// ---------------------------------------------------------------------------
// Entrypoints
// ---------------------------------------------------------------------------

/// Initialise the contract with the CIS-8004 registry, the CIS-4 registry and
/// the Guardian account (the only account allowed to `record_draw` and
/// `anchor_audit_root`).
#[init(contract = "cordon_mandate", parameter = "InitParams", event = "CordonEvent")]
fn init(ctx: &InitContext, state_builder: &mut StateBuilder) -> InitResult<State> {
    let params: InitParams = ctx.parameter_cursor().get()?;
    Ok(State {
        cis8004_registry: params.cis8004_registry,
        cis4_registry: params.cis4_registry,
        guardian_account: params.guardian_account,
        next_mandate_id: 1,
        mandates: state_builder.new_map(),
        revoked_nodes: state_builder.new_map(),
        reclaimed_nodes: state_builder.new_set(),
        children: state_builder.new_map(),
        pending_consents: state_builder.new_map(),
        processed_draws: state_builder.new_map(),
        audit_roots: state_builder.new_map(),
    })
}

/// Create a root mandate. The sender becomes `root_principal`.
/// Returns the new mandate id. Logs `MandateCreated`.
#[receive(
    contract = "cordon_mandate",
    name = "create_mandate",
    parameter = "CreateMandateParams",
    return_value = "u64",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn create_mandate(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<u64> {
    let p: CreateMandateParams = ctx.parameter_cursor().get()?;
    let principal = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    if p.max_depth > MAX_DEPTH {
        return Err(CordonError::MaxDepthExceeded);
    }
    if p.expiry <= now {
        return Err(CordonError::LockExpired);
    }
    if p.total_cap == 0
        || p.max_per_tx == 0
        || p.max_per_tx > p.total_cap
        || p.daily_limit == 0
        || p.allowed_scope_mask == 0
        || p.allowed_token_id.is_empty()
        || p.allowed_token_id.len() > 255
    {
        return Err(CordonError::InvalidParams);
    }
    let state = host.state_mut();
    let id = state.next_mandate_id;
    state.next_mandate_id += 1;
    let node = MandateNode {
        id,
        parent_id: None,
        ancestor_ids: Vec::new(),
        root_principal: principal,
        lock_account: p.lock_account,
        agent_account: p.agent_account,
        agent_token_id: p.agent_token_id,
        cis4_holder_key: p.cis4_holder_key,
        allowed_token_id: p.allowed_token_id,
        total_cap: p.total_cap,
        spent: 0,
        reserved_to_children: 0,
        max_per_tx: p.max_per_tx,
        daily_limit: p.daily_limit,
        daily_spent: 0,
        daily_window_start: now,
        human_consent_threshold: p.human_consent_threshold,
        expiry: p.expiry,
        max_depth_remaining: p.max_depth,
        allowed_scope_mask: p.allowed_scope_mask,
        recipients: p.recipients,
        require_verified_merchant: p.require_verified_merchant,
        consent_anchor_hash: p.consent_anchor_hash,
        vaa_anchor_hash: p.vaa_anchor_hash,
        status: MandateStatus::Active,
    };
    logger.log(&CordonEvent::MandateCreated(MandateCreatedEvent {
        mandate_id: id,
        root_principal: principal,
        lock_account: node.lock_account,
        agent_account: node.agent_account,
        agent_token_id: node.agent_token_id,
        total_cap: node.total_cap,
        expiry: node.expiry,
    }))?;
    let _ = state.mandates.insert(id, node);
    Ok(id)
}

/// Delegate an attenuated sub-mandate (MandateMesh).
///
/// Caller: `parent.agent_account` or `root_principal`. Rejects with
/// `AttenuationViolation` if any limit, the expiry, the scope or the
/// recipients of the child exceed those of the parent, `MaxDepthExceeded` if
/// the parent may not delegate further and `MandateOrAncestorRevoked` if the
/// branch is revoked. Returns the child id. Logs `SubMandateCreated`.
#[receive(
    contract = "cordon_mandate",
    name = "sub_delegate",
    parameter = "SubDelegateParams",
    return_value = "u64",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn sub_delegate(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<u64> {
    let p: SubDelegateParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    let parent = state.node(p.parent_id)?;

    if sender != parent.agent_account && sender != parent.root_principal {
        return Err(CordonError::Unauthorized);
    }
    if state.is_effectively_revoked(&parent) {
        return Err(CordonError::MandateOrAncestorRevoked);
    }
    if now > parent.expiry {
        return Err(CordonError::LockExpired);
    }
    if parent.max_depth_remaining == 0 || parent.ancestor_ids.len() + 1 > MAX_ANCESTORS {
        return Err(CordonError::MaxDepthExceeded);
    }
    if p.total_cap == 0 || p.max_per_tx == 0 || p.daily_limit == 0 || p.allowed_scope_mask == 0 {
        return Err(CordonError::InvalidParams);
    }
    let attenuated = p.total_cap <= parent.available()
        && p.max_per_tx <= parent.max_per_tx
        && p.max_per_tx <= p.total_cap
        && p.daily_limit <= parent.daily_limit
        && p.human_consent_threshold <= parent.human_consent_threshold
        && p.expiry <= parent.expiry
        && (p.allowed_scope_mask & !parent.allowed_scope_mask) == 0
        && recipients_attenuated(&parent.recipients, &p.recipients);
    if !attenuated {
        return Err(CordonError::AttenuationViolation);
    }

    let id = state.next_mandate_id;
    state.next_mandate_id += 1;
    let mut ancestor_ids = parent.ancestor_ids.clone();
    ancestor_ids.push(parent.id);
    let child = MandateNode {
        id,
        parent_id: Some(parent.id),
        ancestor_ids,
        root_principal: parent.root_principal,
        lock_account: parent.lock_account,
        agent_account: p.child_agent_account,
        agent_token_id: p.child_agent_token_id,
        cis4_holder_key: p.child_cis4_holder_key,
        allowed_token_id: parent.allowed_token_id.clone(),
        total_cap: p.total_cap,
        spent: 0,
        reserved_to_children: 0,
        max_per_tx: p.max_per_tx,
        daily_limit: p.daily_limit,
        daily_spent: 0,
        daily_window_start: now,
        human_consent_threshold: p.human_consent_threshold,
        expiry: p.expiry,
        max_depth_remaining: parent.max_depth_remaining - 1,
        allowed_scope_mask: p.allowed_scope_mask,
        recipients: p.recipients,
        // A child can never relax merchant verification.
        require_verified_merchant: parent.require_verified_merchant,
        consent_anchor_hash: parent.consent_anchor_hash,
        vaa_anchor_hash: parent.vaa_anchor_hash,
        status: MandateStatus::Active,
    };
    let depth = child.depth() as u8;
    logger.log(&CordonEvent::SubMandateCreated(SubMandateCreatedEvent {
        mandate_id: id,
        parent_id: parent.id,
        agent_account: child.agent_account,
        agent_token_id: child.agent_token_id,
        total_cap: child.total_cap,
        depth,
    }))?;

    if let Some(mut parent_mut) = state.mandates.get_mut(&parent.id) {
        parent_mut.reserved_to_children += p.total_cap;
    }
    let mut siblings = state.children.get(&parent.id).map(|c| c.clone()).unwrap_or_default();
    siblings.push(id);
    let _ = state.children.insert(parent.id, siblings);
    let _ = state.mandates.insert(id, child);
    Ok(id)
}

/// The spending predicate (view). Returns `CheckDrawOk` or rejects with the
/// precise `CordonError`. Simulated by the Guardian on a live node before the
/// `k3` co-signature; future P11 Enhanced Lock predicate.
#[receive(
    contract = "cordon_mandate",
    name = "check_draw",
    parameter = "CheckDrawParams",
    return_value = "CheckDrawOk",
    error = "CordonError"
)]
fn check_draw(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<CheckDrawOk> {
    let params: CheckDrawParams = ctx.parameter_cursor().get()?;
    check_draw_impl(host, &params, ctx.metadata().slot_time())
}

/// Park a purchase above the human-consent threshold.
/// Caller: the mandate's agent or the Guardian. Idempotent while pending.
#[receive(
    contract = "cordon_mandate",
    name = "request_consent",
    parameter = "RequestConsentParams",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn request_consent(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<()> {
    let p: RequestConsentParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    let node = state.node(p.mandate_id)?;
    if sender != node.agent_account && sender != state.guardian_account {
        return Err(CordonError::Unauthorized);
    }
    if state.is_effectively_revoked(&node) {
        return Err(CordonError::MandateOrAncestorRevoked);
    }
    if p.ttl_ms == 0 || p.ttl_ms > MAX_CONSENT_TTL_MS || p.amount == 0 {
        return Err(CordonError::InvalidParams);
    }
    if p.token_id != node.allowed_token_id {
        return Err(CordonError::LockTokenNotPermitted);
    }
    if let Some(existing) = state.pending_consents.get(&p.intent_hash) {
        if now <= existing.expires_at {
            // Already pending (or approved) and still valid: nothing to do.
            return Ok(());
        }
    }
    let expires_at = now.checked_add(Duration::from_millis(p.ttl_ms)).ok_or(CordonError::InvalidParams)?;
    logger.log(&CordonEvent::ConsentRequested(ConsentRequestedEvent {
        intent_hash: p.intent_hash,
        mandate_id: p.mandate_id,
        pay_to: p.pay_to,
        amount: p.amount,
        expires_at,
    }))?;
    let _ = state.pending_consents.insert(p.intent_hash, PendingConsent {
        intent_hash: p.intent_hash,
        mandate_id: p.mandate_id,
        pay_to: p.pay_to,
        merchant_token_id: p.merchant_token_id,
        token_id: p.token_id,
        amount: p.amount,
        approved: false,
        created_at: now,
        expires_at,
        ttl_ms: p.ttl_ms,
    });
    Ok(())
}

/// Human Consent: the root principal (`k0`) approves a parked purchase.
/// The approval refreshes the consent TTL. Logs `ConsentApproved`.
#[receive(
    contract = "cordon_mandate",
    name = "approve_consent",
    parameter = "ApproveConsentParams",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn approve_consent(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<()> {
    let p: ApproveConsentParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    let consent = state
        .pending_consents
        .get(&p.intent_hash)
        .map(|c| c.clone())
        .ok_or(CordonError::ConsentNotFoundOrExpired)?;
    if now > consent.expires_at {
        return Err(CordonError::ConsentNotFoundOrExpired);
    }
    let node = state.node(consent.mandate_id)?;
    if sender != node.root_principal {
        return Err(CordonError::Unauthorized);
    }
    if state.is_effectively_revoked(&node) {
        return Err(CordonError::MandateOrAncestorRevoked);
    }
    let expires_at =
        now.checked_add(Duration::from_millis(consent.ttl_ms)).ok_or(CordonError::InvalidParams)?;
    if let Some(mut c) = state.pending_consents.get_mut(&p.intent_hash) {
        c.approved = true;
        c.expires_at = expires_at;
    }
    logger.log(&CordonEvent::ConsentApproved(ConsentApprovedEvent {
        intent_hash: p.intent_hash,
        mandate_id: consent.mandate_id,
        expires_at,
    }))?;
    Ok(())
}

/// Record a finalized draw (Guardian only). Updates `spent` and the rolling
/// daily window, rejects replayed `decision_id`s and consumes the consent.
#[receive(
    contract = "cordon_mandate",
    name = "record_draw",
    parameter = "RecordDrawParams",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn record_draw(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<()> {
    let p: RecordDrawParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    if sender != state.guardian_account {
        return Err(CordonError::Unauthorized);
    }
    if state.processed_draws.get(&p.decision_id).is_some() {
        return Err(CordonError::DuplicateDecisionId);
    }
    if p.amount == 0 {
        return Err(CordonError::InvalidParams);
    }
    {
        let mut node = state.mandates.get_mut(&p.mandate_id).ok_or(CordonError::MandateNotFound)?;
        if window_expired(node.daily_window_start, now) {
            node.daily_window_start = now;
            node.daily_spent = 0;
        }
        // The transfer is already final on L1: book it even if it brings the
        // node to its cap (saturating arithmetic keeps `available()` sound).
        node.daily_spent = node.daily_spent.saturating_add(p.amount);
        node.spent = node.spent.saturating_add(p.amount);
    }
    let _ = state.processed_draws.insert(p.decision_id, now);
    if let Some(intent) = p.intent_hash {
        state.pending_consents.remove(&intent);
    }
    logger.log(&CordonEvent::DrawRecorded(DrawRecordedEvent {
        mandate_id: p.mandate_id,
        decision_id: p.decision_id,
        amount: p.amount,
        tx_hash: p.tx_hash,
        pay_to: p.pay_to,
    }))?;
    Ok(())
}

/// O(1) Emergency Kill Branch. Caller: `root_principal` or the agent of the
/// node's parent. Every descendant is refused by `check_draw` immediately
/// through its `ancestor_ids`. Idempotent. Logs `BranchRevoked`.
#[receive(
    contract = "cordon_mandate",
    name = "revoke_branch",
    parameter = "RevokeBranchParams",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn revoke_branch(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<()> {
    let p: RevokeBranchParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    let node = state.node(p.mandate_id)?;
    let parent_agent = match node.parent_id {
        Some(pid) => Some(state.node(pid)?.agent_account),
        None => None,
    };
    if sender != node.root_principal && Some(sender) != parent_agent {
        return Err(CordonError::Unauthorized);
    }
    if state.revoked_nodes.get(&p.mandate_id).is_some() {
        return Ok(());
    }
    let _ = state.revoked_nodes.insert(p.mandate_id, now);
    if let Some(mut n) = state.mandates.get_mut(&p.mandate_id) {
        n.status = MandateStatus::Revoked;
    }
    logger.log(&CordonEvent::BranchRevoked(BranchRevokedEvent {
        mandate_id: p.mandate_id,
        revoked_at: now,
        revoked_by: sender,
    }))?;
    Ok(())
}

/// Return the unused budget of a revoked child to its parent (lazy,
/// one-shot). Caller: `root_principal` or the parent's agent.
/// Returns the reclaimed amount. Logs `BudgetReclaimed`.
#[receive(
    contract = "cordon_mandate",
    name = "reclaim_revoked_child",
    parameter = "ReclaimParams",
    return_value = "u64",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn reclaim_revoked_child(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<u64> {
    let p: ReclaimParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let state = host.state_mut();
    let child = state.node(p.child_id)?;
    let parent_id = child.parent_id.ok_or(CordonError::InvalidParams)?;
    let parent = state.node(parent_id)?;
    if sender != child.root_principal && sender != parent.agent_account {
        return Err(CordonError::Unauthorized);
    }
    if state.revoked_nodes.get(&p.child_id).is_none() {
        return Err(CordonError::NotRevoked);
    }
    if state.reclaimed_nodes.contains(&p.child_id) {
        return Err(CordonError::AlreadyReclaimed);
    }
    let amount = child.available();
    if let Some(mut parent_mut) = state.mandates.get_mut(&parent_id) {
        parent_mut.reserved_to_children = parent_mut.reserved_to_children.saturating_sub(amount);
    }
    state.reclaimed_nodes.insert(p.child_id);
    logger.log(&CordonEvent::BudgetReclaimed(BudgetReclaimedEvent {
        child_id: p.child_id,
        parent_id,
        amount,
    }))?;
    Ok(amount)
}

/// Anchor the Merkle root of an Art. 12 audit epoch (Guardian only). The same
/// root is anchored on L1 with `register_data`.
#[receive(
    contract = "cordon_mandate",
    name = "anchor_audit_root",
    parameter = "AnchorAuditRootParams",
    error = "CordonError",
    mutable,
    enable_logger
)]
fn anchor_audit_root(
    ctx: &ReceiveContext,
    host: &mut Host<State>,
    logger: &mut Logger,
) -> CordonResult<()> {
    let p: AnchorAuditRootParams = ctx.parameter_cursor().get()?;
    let sender = sender_account(ctx)?;
    let now = ctx.metadata().slot_time();
    let state = host.state_mut();
    if sender != state.guardian_account {
        return Err(CordonError::Unauthorized);
    }
    if state.audit_roots.get(&p.epoch).is_some() || p.entry_count == 0 {
        return Err(CordonError::InvalidParams);
    }
    let _ = state.audit_roots.insert(p.epoch, AuditRoot {
        merkle_root: p.merkle_root,
        entry_count: p.entry_count,
        anchored_at: now,
    });
    logger.log(&CordonEvent::AuditRootAnchored(AuditRootAnchoredEvent {
        epoch: p.epoch,
        merkle_root: p.merkle_root,
        entry_count: p.entry_count,
    }))?;
    Ok(())
}

/// View a mandate with its effective revocation status, available budget and
/// direct children.
#[receive(
    contract = "cordon_mandate",
    name = "get_mandate",
    parameter = "GetMandateParams",
    return_value = "MandateView",
    error = "CordonError"
)]
fn get_mandate(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<MandateView> {
    let p: GetMandateParams = ctx.parameter_cursor().get()?;
    let state = host.state();
    let node = state.node(p.mandate_id)?;
    Ok(state.view(node))
}

/// Page through mandates by id (used by the Guardian indexer).
#[receive(
    contract = "cordon_mandate",
    name = "list_mandates",
    parameter = "ListMandatesParams",
    return_value = "Vec<MandateView>",
    error = "CordonError"
)]
fn list_mandates(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<Vec<MandateView>> {
    let p: ListMandatesParams = ctx.parameter_cursor().get()?;
    let state = host.state();
    let limit = u64::from(p.limit.min(50));
    let mut out = Vec::new();
    let mut id = p.from.max(1);
    while id < state.next_mandate_id && (out.len() as u64) < limit {
        if let Some(node) = state.mandates.get(&id) {
            out.push(state.view(node.clone()));
        }
        id += 1;
    }
    Ok(out)
}

/// View a pending consent.
#[receive(
    contract = "cordon_mandate",
    name = "get_consent",
    parameter = "ApproveConsentParams",
    return_value = "Option<PendingConsent>",
    error = "CordonError"
)]
fn get_consent(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<Option<PendingConsent>> {
    let p: ApproveConsentParams = ctx.parameter_cursor().get()?;
    Ok(host.state().pending_consents.get(&p.intent_hash).map(|c| c.clone()))
}

/// View an anchored audit root.
#[receive(
    contract = "cordon_mandate",
    name = "get_audit_root",
    parameter = "u64",
    return_value = "Option<AuditRoot>",
    error = "CordonError"
)]
fn get_audit_root(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<Option<AuditRoot>> {
    let epoch: u64 = ctx.parameter_cursor().get()?;
    Ok(host.state().audit_roots.get(&epoch).map(|r| r.clone()))
}

/// View the contract configuration.
#[receive(contract = "cordon_mandate", name = "view_config", return_value = "ConfigView", error = "CordonError")]
fn view_config(_ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<ConfigView> {
    let s = host.state();
    Ok(ConfigView {
        cis8004_registry: s.cis8004_registry,
        cis4_registry: s.cis4_registry,
        guardian_account: s.guardian_account,
        next_mandate_id: s.next_mandate_id,
    })
}

/// Export a mandate as the P11 `LockConfigV0` (`simpleV0`) it maps to 1-to-1:
/// `holders = [lock_account]`, `roles = [(agent, [Send]), (principal,
/// [Release, Cancel])]`, `tokens = [allowed_token_id]`, same recipients and
/// expiry; Cordon limits travel in `metadata` and this contract becomes the
/// Enhanced Lock predicate.
#[receive(
    contract = "cordon_mandate",
    name = "export_p11_lock_config",
    parameter = "GetMandateParams",
    return_value = "P11LockConfigV0",
    error = "CordonError"
)]
fn export_p11_lock_config(ctx: &ReceiveContext, host: &Host<State>) -> CordonResult<P11LockConfigV0> {
    let p: GetMandateParams = ctx.parameter_cursor().get()?;
    let node = host.state().node(p.mandate_id)?;
    Ok(to_p11_lock_config(&node, ctx.self_address()))
}

/// Pure mapping `MandateNode` → P11 `LockConfigV0`.
pub fn to_p11_lock_config(node: &MandateNode, this: ContractAddress) -> P11LockConfigV0 {
    let mut roles = Vec::new();
    roles.push(P11LockRole {
        account: node.agent_account,
        roles: vec![P11LockCapability::Send],
    });
    roles.push(P11LockRole {
        account: node.root_principal,
        roles: vec![P11LockCapability::Release, P11LockCapability::Cancel],
    });
    P11LockConfigV0 {
        version: 0,
        variant: String::from("simpleV0"),
        holders: vec![node.lock_account],
        roles,
        tokens: vec![node.allowed_token_id.clone()],
        recipients: node.recipients.clone(),
        expiry: node.expiry,
        metadata: P11LockMetadata {
            mandate_id: node.id,
            parent_id: node.parent_id,
            consent_anchor_hash: node.consent_anchor_hash,
            vaa_anchor_hash: node.vaa_anchor_hash,
            enhanced_predicate_contract: this,
            max_per_tx: node.max_per_tx,
            daily_limit: node.daily_limit,
            total_cap: node.total_cap,
            human_consent_threshold: node.human_consent_threshold,
            allowed_scope_mask: node.allowed_scope_mask,
        },
    }
}
