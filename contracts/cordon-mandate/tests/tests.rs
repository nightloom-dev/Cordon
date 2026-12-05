//! Integration tests for `cordon_mandate` on `concordium-smart-contract-testing`.
//!
//! Build the Wasm modules first (`contracts/build.sh` or):
//!   cargo concordium build --schema-embed -p cordon_mandate --out cordon-mandate/concordium-out/module.wasm.v1
//!   cargo concordium build -p mock_cis8004 --out mock-cis8004/concordium-out/module.wasm.v1
use concordium_smart_contract_testing::*;
use concordium_std::{HashSha2256, PublicKeyEd25519, Serial};
use cordon_mandate::*;

const SIGNER: Signer = Signer::with_one_key();
const DEPLOYER: AccountAddress = AccountAddress([0u8; 32]);
const PRINCIPAL: AccountAddress = AccountAddress([1u8; 32]);
const LOCK_ACCOUNT: AccountAddress = AccountAddress([2u8; 32]);
const ORCHESTRATOR: AccountAddress = AccountAddress([3u8; 32]);
const SUB_AGENT: AccountAddress = AccountAddress([4u8; 32]);
const GUARDIAN: AccountAddress = AccountAddress([5u8; 32]);
const MERCHANT_A_WALLET: AccountAddress = AccountAddress([6u8; 32]);
const MERCHANT_B_WALLET: AccountAddress = AccountAddress([7u8; 32]);
const ATTACKER: AccountAddress = AccountAddress([8u8; 32]);
const SYBIL_WALLET: AccountAddress = AccountAddress([9u8; 32]);

const MERCHANT_A_TOKEN: u64 = 1822;
const MERCHANT_B_TOKEN: u64 = 1823;
const REVOKED_MERCHANT_TOKEN: u64 = 1824;
const UNKNOWN_MERCHANT_TOKEN: u64 = 9999;

const EUDEMO: &str = "EUDemo";
const MICRO: u64 = 1_000_000;
const START_MS: u64 = 1_796_000_000_000;
const WEEK_MS: u64 = 7 * 86_400_000;

struct Env {
    chain: Chain,
    mandate: ContractAddress,
    registry: ContractAddress,
}

fn hash(b: u8) -> HashSha2256 { HashSha2256([b; 32]) }

fn setup() -> Env {
    let mut chain = Chain::builder()
        .block_time(Timestamp::from_timestamp_millis(START_MS))
        .build()
        .expect("chain");
    for a in [
        DEPLOYER, PRINCIPAL, LOCK_ACCOUNT, ORCHESTRATOR, SUB_AGENT, GUARDIAN, ATTACKER,
        MERCHANT_A_WALLET, MERCHANT_B_WALLET, SYBIL_WALLET,
    ] {
        chain.create_account(Account::new(a, Amount::from_ccd(10_000)));
    }

    // Mock CIS-8004 registry with Merchant A, Merchant B and a revoked merchant.
    let reg_mod = module_load_v1("../mock-cis8004/concordium-out/module.wasm.v1").expect("mock module");
    let reg_dep = chain.module_deploy_v1(SIGNER, DEPLOYER, reg_mod).expect("deploy mock");
    let registry = chain
        .contract_init(SIGNER, DEPLOYER, Energy::from(10_000), InitContractPayload {
            amount: Amount::zero(),
            mod_ref: reg_dep.module_reference,
            init_name: OwnedContractName::new_unchecked("init_CIS-8004".into()),
            param: OwnedParameter::empty(),
        })
        .expect("init mock")
        .contract_address;
    for (token, wallet, status) in [
        (MERCHANT_A_TOKEN, MERCHANT_A_WALLET, AgentStatus::Active),
        (MERCHANT_B_TOKEN, MERCHANT_B_WALLET, AgentStatus::Active),
        (REVOKED_MERCHANT_TOKEN, ATTACKER, AgentStatus::Revoked),
    ] {
        let view = AgentView {
            token_id: AgentTokenId(token),
            owner_account: wallet,
            agent_uri: Some("https://merchants.cordon.dev/.well-known/cards/merchant-a.json".into()),
            metadata_hash: Some(hash(0xAB)),
            external_reference: None,
            agent_wallet: Some(wallet),
            status,
            registered_at: Timestamp::from_timestamp_millis(START_MS - 1000),
            revoked_at: None,
            revocation_reason: None,
        };
        chain
            .contract_update(SIGNER, DEPLOYER, Address::Account(DEPLOYER), Energy::from(10_000), UpdateContractPayload {
                amount: Amount::zero(),
                address: registry,
                receive_name: OwnedReceiveName::new_unchecked("CIS-8004.upsert".into()),
                message: OwnedParameter::from_serial(&view).unwrap(),
            })
            .expect("upsert agent");
    }

    let module = module_load_v1("./concordium-out/module.wasm.v1").expect("cordon module");
    let dep = chain.module_deploy_v1(SIGNER, DEPLOYER, module).expect("deploy cordon");
    let mandate = chain
        .contract_init(SIGNER, DEPLOYER, Energy::from(10_000), InitContractPayload {
            amount: Amount::zero(),
            mod_ref: dep.module_reference,
            init_name: OwnedContractName::new_unchecked("init_cordon_mandate".into()),
            param: OwnedParameter::from_serial(&InitParams {
                cis8004_registry: registry,
                cis4_registry: ContractAddress::new(9000, 0),
                guardian_account: GUARDIAN,
            })
            .unwrap(),
        })
        .expect("init cordon")
        .contract_address;
    Env { chain, mandate, registry }
}

impl Env {
    fn update<P: Serial>(&mut self, sender: AccountAddress, entry: &str, p: &P) -> Result<ContractInvokeSuccess, ContractInvokeError> {
        self.chain.contract_update(SIGNER, sender, Address::Account(sender), Energy::from(100_000), UpdateContractPayload {
            amount: Amount::zero(),
            address: self.mandate,
            receive_name: OwnedReceiveName::new_unchecked(format!("cordon_mandate.{entry}")),
            message: OwnedParameter::from_serial(p).unwrap(),
        })
    }

    fn invoke<P: Serial>(&mut self, entry: &str, p: &P) -> Result<ContractInvokeSuccess, ContractInvokeError> {
        self.chain.contract_invoke(GUARDIAN, Address::Account(GUARDIAN), Energy::from(100_000), UpdateContractPayload {
            amount: Amount::zero(),
            address: self.mandate,
            receive_name: OwnedReceiveName::new_unchecked(format!("cordon_mandate.{entry}")),
            message: OwnedParameter::from_serial(p).unwrap(),
        })
    }

    fn create_root(&mut self) -> u64 {
        self.update(PRINCIPAL, "create_mandate", &root_params())
            .expect("create_mandate")
            .parse_return_value::<u64>()
            .unwrap()
    }

    fn mandate(&mut self, id: u64) -> MandateView {
        self.invoke("get_mandate", &GetMandateParams { mandate_id: id })
            .expect("get_mandate")
            .parse_return_value()
            .unwrap()
    }

    fn check(&mut self, p: &CheckDrawParams) -> Result<CheckDrawOk, CordonError> {
        match self.invoke("check_draw", p) {
            Ok(r) => Ok(r.parse_return_value().unwrap()),
            Err(e) => Err(code_to_error(e.reject_code().expect("logic reject"))),
        }
    }

    fn record(&mut self, mandate_id: u64, amount: u64, decision: u8, intent: Option<HashSha2256>) -> Result<ContractInvokeSuccess, ContractInvokeError> {
        self.update(GUARDIAN, "record_draw", &RecordDrawParams {
            mandate_id,
            decision_id: hash(decision),
            amount,
            tx_hash: hash(decision.wrapping_add(100)),
            pay_to: MERCHANT_A_WALLET,
            intent_hash: intent,
        })
    }
}

fn code_to_error(code: i32) -> CordonError {
    use CordonError::*;
    let all = [
        Unauthorized, MandateNotFound, LockSendNotAuthorized, LockTokenNotPermitted, LockReleaseNotAuthorized,
        LockCancelNotAuthorized, LockExpired, PerTxLimitExceeded, DailyLimitExceeded, TotalCapExceeded,
        RecipientNotEligible, RecipientCategoryDenied, MandateOrAncestorRevoked, AttenuationViolation,
        MaxDepthExceeded, HumanConsentRequired, ConsentNotFoundOrExpired, DuplicateDecisionId, Cis8004CallFailed,
        ParseParams, LogFull, LogMalformed, InvalidParams, NotRevoked, AlreadyReclaimed,
    ];
    all[(-code - 1) as usize]
}

fn reject<T: core::fmt::Debug>(r: Result<T, ContractInvokeError>) -> CordonError {
    code_to_error(r.expect_err("expected reject").reject_code().expect("logic reject"))
}

/// 50 EUDemo, max 20/tx, daily 50, consent above 15, Data + RegulatedGoods, 1 week, depth 2.
fn root_params() -> CreateMandateParams {
    CreateMandateParams {
        lock_account: LOCK_ACCOUNT,
        agent_account: ORCHESTRATOR,
        agent_token_id: 1821,
        cis4_holder_key: PublicKeyEd25519([0x22; 32]),
        allowed_token_id: EUDEMO.into(),
        total_cap: 50 * MICRO,
        max_per_tx: 20 * MICRO,
        daily_limit: 50 * MICRO,
        human_consent_threshold: 15 * MICRO,
        expiry: Timestamp::from_timestamp_millis(START_MS + WEEK_MS),
        max_depth: 2,
        allowed_scope_mask: SCOPE_DATA | SCOPE_REGULATED_GOODS,
        recipients: P11LockRecipients::Any,
        require_verified_merchant: true,
        consent_anchor_hash: hash(0xC0),
        vaa_anchor_hash: hash(0xAA),
    }
}

fn draw(mandate_id: u64, caller: AccountAddress, amount: u64) -> CheckDrawParams {
    CheckDrawParams {
        mandate_id,
        caller_agent_account: caller,
        merchant_token_id: Some(MERCHANT_A_TOKEN),
        pay_to: MERCHANT_A_WALLET,
        token_id: EUDEMO.into(),
        amount,
        scope_bit: SCOPE_DATA,
        intent_hash: hash(0x11),
    }
}

fn sub_params(parent_id: u64, cap: u64) -> SubDelegateParams {
    SubDelegateParams {
        parent_id,
        child_agent_account: SUB_AGENT,
        child_agent_token_id: 1830,
        child_cis4_holder_key: PublicKeyEd25519([0x33; 32]),
        total_cap: cap,
        max_per_tx: 5 * MICRO,
        daily_limit: 10 * MICRO,
        human_consent_threshold: 5 * MICRO,
        expiry: Timestamp::from_timestamp_millis(START_MS + WEEK_MS / 2),
        allowed_scope_mask: SCOPE_DATA,
        recipients: P11LockRecipients::Any,
    }
}

#[test]
fn create_mandate_and_view() {
    let mut env = setup();
    let id = env.create_root();
    assert_eq!(id, 1);
    let v = env.mandate(1);
    assert_eq!(v.node.root_principal, PRINCIPAL);
    assert_eq!(v.node.lock_account, LOCK_ACCOUNT);
    assert_eq!(v.available, 50 * MICRO);
    assert!(!v.effective_revoked);
    assert_eq!(v.node.status, MandateStatus::Active);
    assert_eq!(v.node.parent_id, None);
}

#[test]
fn create_mandate_rejects_bad_depth_and_expiry() {
    let mut env = setup();
    let mut p = root_params();
    p.max_depth = 8;
    assert_eq!(reject(env.update(PRINCIPAL, "create_mandate", &p)), CordonError::MaxDepthExceeded);
    let mut p = root_params();
    p.expiry = Timestamp::from_timestamp_millis(START_MS - 1);
    assert_eq!(reject(env.update(PRINCIPAL, "create_mandate", &p)), CordonError::LockExpired);
}

#[test]
fn check_draw_happy_path_merchant_a() {
    let mut env = setup();
    let id = env.create_root();
    let ok = env.check(&draw(id, ORCHESTRATOR, 2 * MICRO)).expect("allowed");
    assert_eq!(ok.available_after, 48 * MICRO);
    assert_eq!(ok.daily_remaining_after, 48 * MICRO);
    assert!(!ok.consent_used);
}

#[test]
fn check_draw_fail_closed_codes_in_order() {
    let mut env = setup();
    let id = env.create_root();

    // (2) Somebody else holding a key is not the mandate's agent.
    assert_eq!(env.check(&draw(id, ATTACKER, MICRO)), Err(CordonError::LockSendNotAuthorized));
    // (3) Wrong token.
    let mut p = draw(id, ORCHESTRATOR, MICRO);
    p.token_id = "EURR".into();
    assert_eq!(env.check(&p), Err(CordonError::LockTokenNotPermitted));
    // (5) Category not in mandate (Compute).
    let mut p = draw(id, ORCHESTRATOR, MICRO);
    p.scope_bit = SCOPE_COMPUTE;
    assert_eq!(env.check(&p), Err(CordonError::RecipientCategoryDenied));
    // (7) Prompt injection: unregistered attacker address.
    let mut p = draw(id, ORCHESTRATOR, 15 * MICRO);
    p.merchant_token_id = Some(UNKNOWN_MERCHANT_TOKEN);
    p.pay_to = ATTACKER;
    assert_eq!(env.check(&p), Err(CordonError::RecipientNotEligible));
    // (7) No badge at all.
    let mut p = draw(id, ORCHESTRATOR, MICRO);
    p.merchant_token_id = None;
    assert_eq!(env.check(&p), Err(CordonError::RecipientNotEligible));
    // (7) Sybil clone: Merchant A's badge but a different payTo.
    let mut p = draw(id, ORCHESTRATOR, 2 * MICRO);
    p.pay_to = SYBIL_WALLET;
    assert_eq!(env.check(&p), Err(CordonError::RecipientNotEligible));
    // (7) Revoked merchant.
    let mut p = draw(id, ORCHESTRATOR, MICRO);
    p.merchant_token_id = Some(REVOKED_MERCHANT_TOKEN);
    p.pay_to = ATTACKER;
    assert_eq!(env.check(&p), Err(CordonError::RecipientNotEligible));
    // (8) Per-tx limit.
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, 21 * MICRO)), Err(CordonError::PerTxLimitExceeded));
    // (9) Human consent above the 15 EUDemo threshold.
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, 18 * MICRO)), Err(CordonError::HumanConsentRequired));
    // (4) Expiry.
    env.chain.tick_block_time(Duration::from_millis(WEEK_MS + 1)).unwrap();
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, MICRO)), Err(CordonError::LockExpired));
}

#[test]
fn recipients_allowlist() {
    let mut env = setup();
    let mut p = root_params();
    p.recipients = P11LockRecipients::Limited(vec![MERCHANT_B_WALLET]);
    p.require_verified_merchant = false;
    let id: u64 = env.update(PRINCIPAL, "create_mandate", &p).unwrap().parse_return_value().unwrap();
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, MICRO)), Err(CordonError::RecipientNotEligible));
    let mut d = draw(id, ORCHESTRATOR, MICRO);
    d.pay_to = MERCHANT_B_WALLET;
    d.merchant_token_id = None;
    assert!(env.check(&d).is_ok());
}

#[test]
fn record_draw_updates_budget_and_daily_window() {
    let mut env = setup();
    let id = env.create_root();
    env.record(id, 12 * MICRO, 1, None).expect("record");
    env.record(id, 12 * MICRO, 2, None).expect("record");
    env.record(id, 12 * MICRO, 3, None).expect("record");
    // Replay of a decision id is refused.
    assert_eq!(reject(env.record(id, 12 * MICRO, 3, None)), CordonError::DuplicateDecisionId);
    // Only the guardian may record.
    let p = RecordDrawParams {
        mandate_id: id,
        decision_id: hash(77),
        amount: 1,
        tx_hash: hash(78),
        pay_to: MERCHANT_A_WALLET,
        intent_hash: None,
    };
    assert_eq!(reject(env.update(ORCHESTRATOR, "record_draw", &p)), CordonError::Unauthorized);

    let v = env.mandate(id);
    assert_eq!(v.node.spent, 36 * MICRO);
    assert_eq!(v.available, 14 * MICRO);
    // 36 spent today: a 15 draw exceeds the 50 daily limit.
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, 15 * MICRO)), Err(CordonError::DailyLimitExceeded));
    // After 24h the daily window resets, but the total cap still binds.
    env.chain.tick_block_time(Duration::from_millis(86_400_000)).unwrap();
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, 15 * MICRO)), Err(CordonError::TotalCapExceeded));
    assert!(env.check(&draw(id, ORCHESTRATOR, 14 * MICRO)).is_ok());
}

#[test]
fn human_consent_gate() {
    let mut env = setup();
    let id = env.create_root();
    let intent = hash(0x11);
    let mut d = draw(id, ORCHESTRATOR, 18 * MICRO);
    d.merchant_token_id = Some(MERCHANT_B_TOKEN);
    d.pay_to = MERCHANT_B_WALLET;
    d.scope_bit = SCOPE_REGULATED_GOODS;
    assert_eq!(env.check(&d), Err(CordonError::HumanConsentRequired));

    let req = RequestConsentParams {
        intent_hash: intent,
        mandate_id: id,
        pay_to: MERCHANT_B_WALLET,
        merchant_token_id: Some(MERCHANT_B_TOKEN),
        token_id: EUDEMO.into(),
        amount: 18 * MICRO,
        ttl_ms: 15 * 60_000,
    };
    // Attackers cannot park consents; the guardian can.
    assert_eq!(reject(env.update(ATTACKER, "request_consent", &req)), CordonError::Unauthorized);
    env.update(GUARDIAN, "request_consent", &req).expect("request");
    // Still pending.
    assert_eq!(env.check(&d), Err(CordonError::HumanConsentRequired));
    // Only the principal (k0) can approve.
    let approve = ApproveConsentParams { intent_hash: intent };
    assert_eq!(reject(env.update(ORCHESTRATOR, "approve_consent", &approve)), CordonError::Unauthorized);
    env.update(PRINCIPAL, "approve_consent", &approve).expect("approve");
    let ok = env.check(&d).expect("approved draw");
    assert!(ok.consent_used);
    // The approval is bound to the exact intent (amount/payee).
    let mut other = d.clone();
    other.amount = 19 * MICRO;
    assert_eq!(env.check(&other), Err(CordonError::ConsentNotFoundOrExpired));
    // Consumed by record_draw: single use.
    env.record(id, 18 * MICRO, 9, Some(intent)).unwrap();
    assert_eq!(env.check(&d), Err(CordonError::HumanConsentRequired));
}

#[test]
fn consent_expires() {
    let mut env = setup();
    let id = env.create_root();
    let req = RequestConsentParams {
        intent_hash: hash(0x11),
        mandate_id: id,
        pay_to: MERCHANT_A_WALLET,
        merchant_token_id: Some(MERCHANT_A_TOKEN),
        token_id: EUDEMO.into(),
        amount: 18 * MICRO,
        ttl_ms: 60_000,
    };
    env.update(ORCHESTRATOR, "request_consent", &req).unwrap();
    env.update(PRINCIPAL, "approve_consent", &ApproveConsentParams { intent_hash: hash(0x11) }).unwrap();
    env.chain.tick_block_time(Duration::from_millis(61_000)).unwrap();
    assert_eq!(env.check(&draw(id, ORCHESTRATOR, 18 * MICRO)), Err(CordonError::ConsentNotFoundOrExpired));
    let mut bad = req.clone();
    bad.ttl_ms = MAX_CONSENT_TTL_MS + 1;
    bad.intent_hash = hash(0x12);
    assert_eq!(reject(env.update(ORCHESTRATOR, "request_consent", &bad)), CordonError::InvalidParams);
}

#[test]
fn sub_delegation_attenuation_violation() {
    let mut env = setup();
    let root = env.create_root();
    // Orchestrator delegates 10 EUDemo (Data only) to the Solana/EVM sub-agent.
    let child: u64 = env
        .update(ORCHESTRATOR, "sub_delegate", &sub_params(root, 10 * MICRO))
        .expect("sub_delegate")
        .parse_return_value()
        .unwrap();
    assert_eq!(child, 2);
    let root_v = env.mandate(root);
    assert_eq!(root_v.node.reserved_to_children, 10 * MICRO);
    assert_eq!(root_v.available, 40 * MICRO);
    assert_eq!(root_v.children, vec![child]);
    let child_v = env.mandate(child);
    assert_eq!(child_v.node.ancestor_ids, vec![root]);
    assert_eq!(child_v.node.max_depth_remaining, 1);
    assert!(child_v.node.require_verified_merchant);

    // Attack #6: the sub-agent tries to re-delegate 20 > its own 10.
    let mut esc = sub_params(child, 20 * MICRO);
    esc.child_agent_account = ATTACKER;
    assert_eq!(reject(env.update(SUB_AGENT, "sub_delegate", &esc)), CordonError::AttenuationViolation);
    // Scope escalation (RegulatedGoods not granted to the child).
    let mut esc = sub_params(child, 2 * MICRO);
    esc.allowed_scope_mask = SCOPE_DATA | SCOPE_REGULATED_GOODS;
    esc.max_per_tx = MICRO;
    assert_eq!(reject(env.update(SUB_AGENT, "sub_delegate", &esc)), CordonError::AttenuationViolation);
    // Expiry escalation.
    let mut esc = sub_params(child, 2 * MICRO);
    esc.expiry = Timestamp::from_timestamp_millis(START_MS + WEEK_MS);
    assert_eq!(reject(env.update(SUB_AGENT, "sub_delegate", &esc)), CordonError::AttenuationViolation);
    // Strangers cannot delegate.
    assert_eq!(reject(env.update(ATTACKER, "sub_delegate", &sub_params(root, MICRO))), CordonError::Unauthorized);

    // Depth: root(2) → child(1) → grandchild(0) → no further.
    let mut g = sub_params(child, 2 * MICRO);
    g.child_agent_account = ATTACKER;
    g.max_per_tx = MICRO;
    let grandchild: u64 = env.update(SUB_AGENT, "sub_delegate", &g).unwrap().parse_return_value().unwrap();
    let mut gg = sub_params(grandchild, MICRO);
    gg.max_per_tx = MICRO;
    assert_eq!(reject(env.update(ATTACKER, "sub_delegate", &gg)), CordonError::MaxDepthExceeded);

    // The child can spend within its attenuated budget.
    assert!(env.check(&draw(child, SUB_AGENT, 5 * MICRO)).is_ok());
    assert_eq!(env.check(&draw(child, SUB_AGENT, 6 * MICRO)), Err(CordonError::PerTxLimitExceeded));
}

#[test]
fn emergency_kill_branch_is_cascading_and_o1() {
    let mut env = setup();
    let root = env.create_root();
    let child: u64 = env.update(ORCHESTRATOR, "sub_delegate", &sub_params(root, 10 * MICRO)).unwrap().parse_return_value().unwrap();
    assert!(env.check(&draw(root, ORCHESTRATOR, MICRO)).is_ok());
    assert!(env.check(&draw(child, SUB_AGENT, MICRO)).is_ok());

    // Only principal / parent agent may revoke.
    assert_eq!(reject(env.update(ATTACKER, "revoke_branch", &RevokeBranchParams { mandate_id: root })), CordonError::Unauthorized);
    env.update(PRINCIPAL, "revoke_branch", &RevokeBranchParams { mandate_id: root }).expect("revoke");
    // Idempotent.
    env.update(PRINCIPAL, "revoke_branch", &RevokeBranchParams { mandate_id: root }).expect("revoke twice");

    assert_eq!(env.check(&draw(root, ORCHESTRATOR, MICRO)), Err(CordonError::MandateOrAncestorRevoked));
    // The descendant is refused without touching its own record.
    assert_eq!(env.check(&draw(child, SUB_AGENT, MICRO)), Err(CordonError::MandateOrAncestorRevoked));
    let child_v = env.mandate(child);
    assert!(child_v.effective_revoked);
    assert_eq!(child_v.node.status, MandateStatus::Active);
    // No new delegation below a revoked branch.
    assert_eq!(reject(env.update(SUB_AGENT, "sub_delegate", &sub_params(child, MICRO))), CordonError::MandateOrAncestorRevoked);
}

#[test]
fn revoke_child_and_reclaim_budget() {
    let mut env = setup();
    let root = env.create_root();
    let child: u64 = env.update(ORCHESTRATOR, "sub_delegate", &sub_params(root, 10 * MICRO)).unwrap().parse_return_value().unwrap();
    env.record(child, 3 * MICRO, 1, None).unwrap();
    assert_eq!(reject(env.update(PRINCIPAL, "reclaim_revoked_child", &ReclaimParams { child_id: child })), CordonError::NotRevoked);
    // The parent agent revokes its sub-agent.
    env.update(ORCHESTRATOR, "revoke_branch", &RevokeBranchParams { mandate_id: child }).unwrap();
    assert!(env.check(&draw(root, ORCHESTRATOR, MICRO)).is_ok(), "parent unaffected");
    let amount: u64 = env
        .update(ORCHESTRATOR, "reclaim_revoked_child", &ReclaimParams { child_id: child })
        .unwrap()
        .parse_return_value()
        .unwrap();
    assert_eq!(amount, 7 * MICRO);
    let root_v = env.mandate(root);
    assert_eq!(root_v.node.reserved_to_children, 3 * MICRO);
    assert_eq!(root_v.available, 47 * MICRO);
    assert_eq!(reject(env.update(ORCHESTRATOR, "reclaim_revoked_child", &ReclaimParams { child_id: child })), CordonError::AlreadyReclaimed);
}

#[test]
fn audit_root_anchoring() {
    let mut env = setup();
    let p = AnchorAuditRootParams { epoch: 1, merkle_root: hash(0xEE), entry_count: 12 };
    assert_eq!(reject(env.update(ATTACKER, "anchor_audit_root", &p)), CordonError::Unauthorized);
    env.update(GUARDIAN, "anchor_audit_root", &p).unwrap();
    assert_eq!(reject(env.update(GUARDIAN, "anchor_audit_root", &p)), CordonError::InvalidParams);
    let root: Option<AuditRoot> = env.invoke("get_audit_root", &1u64).unwrap().parse_return_value().unwrap();
    assert_eq!(root.unwrap().merkle_root, hash(0xEE));
}

#[test]
fn export_p11_lock_config_matches_mandate() {
    let mut env = setup();
    let id = env.create_root();
    let cfg: P11LockConfigV0 = env
        .invoke("export_p11_lock_config", &GetMandateParams { mandate_id: id })
        .unwrap()
        .parse_return_value()
        .unwrap();
    assert_eq!(cfg.version, 0);
    assert_eq!(cfg.variant, "simpleV0");
    assert_eq!(cfg.holders, vec![LOCK_ACCOUNT]);
    assert_eq!(cfg.roles[0], P11LockRole { account: ORCHESTRATOR, roles: vec![P11LockCapability::Send] });
    assert_eq!(cfg.roles[1], P11LockRole {
        account: PRINCIPAL,
        roles: vec![P11LockCapability::Release, P11LockCapability::Cancel],
    });
    assert_eq!(cfg.tokens, vec![EUDEMO.to_string()]);
    assert_eq!(cfg.recipients, P11LockRecipients::Any);
    assert_eq!(cfg.metadata.mandate_id, id);
    assert_eq!(cfg.metadata.enhanced_predicate_contract, env.mandate);
}

#[test]
fn list_mandates_and_config() {
    let mut env = setup();
    let root = env.create_root();
    env.update(ORCHESTRATOR, "sub_delegate", &sub_params(root, 10 * MICRO)).unwrap();
    let all: Vec<MandateView> = env.invoke("list_mandates", &ListMandatesParams { from: 1, limit: 10 }).unwrap().parse_return_value().unwrap();
    assert_eq!(all.len(), 2);
    let cfg: ConfigView = env.invoke("view_config", &()).unwrap().parse_return_value().unwrap();
    assert_eq!(cfg.next_mandate_id, 3);
    assert_eq!(cfg.cis8004_registry, env.registry);
    assert_eq!(cfg.guardian_account, GUARDIAN);
}
