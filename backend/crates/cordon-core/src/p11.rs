//! P11 protocol-level lock export (`cordon migrate --pll`).
//!
//! Reproduces byte-exactly the CBOR of `concordium-base@release/p11`
//! (`protocol_level_locks`), which is not on crates.io yet:
//!
//! * **creation** config — `LockCreateConfig::SimpleV0(SimpleLockConfigV0)`,
//!   the payload of a `lockCreate` operation: `{"simpleV0": {recipients,
//!   holders, expiry, roles, tokens, metadata?}}`;
//! * **output** config — `LockConfig::V0`, what `GetLockInfo` returns:
//!   `{version: 0, variant: "simpleV0", recipients, holders, expiry, roles,
//!   tokens, metadata?}` with *effective* roles (holders implicitly `fund`).
//!
//! Both encodings are pinned by the fixtures from the p11 sources in the tests
//! below. A Cordon mandate maps to a SimpleV0 lock as follows: the Lock Account
//! is the holder, the agent gets `send`, the principal `release` + `cancel`;
//! everything SimpleV0 cannot express (per-tx / daily limits, consent gate,
//! scopes, verified-merchant rule) stays in the enhanced predicate contract
//! referenced from `metadata`.

use crate::base::contracts_common::{AccountAddress, ContractAddress};
use crate::cbor::Cbor;
use crate::mandate::{MandateView, P11LockRecipients};
use serde_json::{json, Value};

/// CBOR tag of a tagged-coininfo (`CoinInfo`).
pub const TAG_COIN_INFO: u64 = 40305;
/// CBOR tag of an account holder (`CborHolderAccount`).
pub const TAG_HOLDER_ACCOUNT: u64 = 40307;
/// SLIP-44 coin type of CCD.
pub const CCD_COIN_TYPE: u64 = 919;
/// CBOR tag 1: epoch-based date/time.
pub const TAG_EPOCH_TIME: u64 = 1;

/// Lock capabilities, in the protocol's canonical order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LockCapability {
    Fund,
    Release,
    Send,
    Cancel,
}

impl LockCapability {
    pub fn cbor_name(&self) -> &'static str {
        match self {
            LockCapability::Fund => "fund",
            LockCapability::Release => "release",
            LockCapability::Send => "send",
            LockCapability::Cancel => "cancel",
        }
    }

    pub fn json_name(&self) -> &'static str {
        match self {
            LockCapability::Fund => "Fund",
            LockCapability::Release => "Release",
            LockCapability::Send => "Send",
            LockCapability::Cancel => "Cancel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockRecipients {
    Any,
    Limited(Vec<AccountAddress>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockRole {
    pub account: AccountAddress,
    pub roles: Vec<LockCapability>,
}

/// A `simpleV0` lock configuration (shared by the create and output forms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleLockV0 {
    pub recipients: LockRecipients,
    pub holders: Vec<AccountAddress>,
    /// Seconds since the Unix epoch.
    pub expiry: u64,
    /// Explicit roles (creation form). `fund` is not grantable explicitly.
    pub roles: Vec<LockRole>,
    pub tokens: Vec<String>,
    /// Opaque metadata (already CBOR-encoded).
    pub metadata: Option<Vec<u8>>,
}

/// `CborHolderAccount`: `40307({1: 40305({1: 919}), 3: h'<32 bytes>'})`.
pub fn holder_cbor(a: &AccountAddress) -> Cbor {
    Cbor::tag(
        TAG_HOLDER_ACCOUNT,
        Cbor::int_map([
            (1, Cbor::tag(TAG_COIN_INFO, Cbor::int_map([(1, Cbor::Uint(CCD_COIN_TYPE))]))),
            (3, Cbor::Bytes(a.0.to_vec())),
        ]),
    )
}

fn recipients_cbor(r: &LockRecipients) -> Cbor {
    match r {
        LockRecipients::Any => Cbor::text("any"),
        LockRecipients::Limited(v) => Cbor::Array(v.iter().map(holder_cbor).collect()),
    }
}

fn roles_cbor(roles: &[LockRole]) -> Cbor {
    Cbor::Array(
        roles
            .iter()
            .map(|r| {
                Cbor::text_map([
                    ("account", holder_cbor(&r.account)),
                    (
                        "roles",
                        Cbor::Array(r.roles.iter().map(|c| Cbor::text(c.cbor_name())).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

/// Raw (already encoded) CBOR is spliced in by decoding it; it must be a
/// single well-formed item.
fn raw_item(bytes: &[u8]) -> anyhow::Result<Cbor> {
    Cbor::decode(bytes)
}

impl SimpleLockV0 {
    fn common_entries(&self, roles: &[LockRole]) -> anyhow::Result<Vec<(&'static str, Cbor)>> {
        let mut entries = vec![
            ("recipients", recipients_cbor(&self.recipients)),
            ("holders", Cbor::Array(self.holders.iter().map(holder_cbor).collect())),
            ("expiry", Cbor::tag(TAG_EPOCH_TIME, Cbor::Uint(self.expiry))),
            ("roles", roles_cbor(roles)),
            ("tokens", Cbor::Array(self.tokens.iter().map(|t| Cbor::text(t.clone())).collect())),
        ];
        if let Some(m) = &self.metadata {
            entries.push(("metadata", raw_item(m)?));
        }
        Ok(entries)
    }

    /// `LockCreateConfig::SimpleV0` CBOR (operation payload).
    pub fn create_cbor(&self) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(
            self.roles.iter().all(|r| !r.roles.contains(&LockCapability::Fund)),
            "`fund` cannot be granted explicitly in a SimpleV0 creation config"
        );
        let inner = Cbor::text_map(self.common_entries(&self.roles)?);
        Ok(Cbor::text_map([("simpleV0", inner)]).encode())
    }

    /// Effective roles as reported by `GetLockInfo`: explicit roles plus an
    /// implicit `fund` for every holder, capabilities in canonical order.
    pub fn effective_roles(&self) -> Vec<LockRole> {
        let mut out: Vec<LockRole> = self.roles.clone();
        for h in &self.holders {
            match out.iter_mut().find(|r| r.account == *h) {
                Some(r) => {
                    if !r.roles.contains(&LockCapability::Fund) {
                        r.roles.push(LockCapability::Fund);
                    }
                }
                None => out.push(LockRole {
                    account: *h,
                    roles: vec![LockCapability::Fund],
                }),
            }
        }
        for r in &mut out {
            r.roles.sort();
            r.roles.dedup();
        }
        out
    }

    /// `LockConfig::V0` output CBOR (query result).
    pub fn output_cbor(&self) -> anyhow::Result<Vec<u8>> {
        self.output_cbor_with_roles(&self.effective_roles())
    }

    /// Output CBOR with the given (already effective) roles.
    pub fn output_cbor_with_roles(&self, roles: &[LockRole]) -> anyhow::Result<Vec<u8>> {
        let mut entries = vec![
            ("version", Cbor::Uint(0)),
            ("variant", Cbor::text("simpleV0")),
        ];
        entries.extend(self.common_entries(roles)?);
        Ok(Cbor::text_map(entries).encode())
    }
}

/// Everything `cordon migrate --pll` / `GET /api/mandates/:id/pll-export` emits.
#[derive(Debug, Clone)]
pub struct P11Export {
    pub lock: SimpleLockV0,
    pub json: Value,
    pub create_cbor: Vec<u8>,
    pub output_cbor: Vec<u8>,
    pub metadata_cbor: Vec<u8>,
    pub devnet_eligible: bool,
    pub eligibility_notes: Vec<String>,
}

fn iso_secs(secs: u64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(secs as i64, 0)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

/// Map a mandate (as read from `cordon_mandate`) to a P11 SimpleV0 lock.
pub fn export_mandate(view: &MandateView, predicate: ContractAddress, now_ms: u64) -> anyhow::Result<P11Export> {
    let n = &view.node;
    let expiry_secs = n.expiry.timestamp_millis() / 1000;
    let recipients = match &n.recipients {
        P11LockRecipients::Any => LockRecipients::Any,
        P11LockRecipients::Limited(v) => LockRecipients::Limited(v.clone()),
    };
    let mut meta_entries = vec![
        ("schema", Cbor::text("cordon-mandate/v1")),
        ("mandateId", Cbor::Uint(n.id)),
        ("consentAnchorTx", Cbor::Bytes(n.consent_anchor_hash.0.to_vec())),
        ("vaaAnchorTx", Cbor::Bytes(n.vaa_anchor_hash.0.to_vec())),
        (
            "enhancedPredicateContract",
            Cbor::text(format!("<{},{}>", predicate.index, predicate.subindex)),
        ),
        ("maxPerTx", Cbor::Uint(n.max_per_tx)),
        ("dailyLimit", Cbor::Uint(n.daily_limit)),
        ("totalCap", Cbor::Uint(n.total_cap)),
        ("humanConsentThreshold", Cbor::Uint(n.human_consent_threshold)),
        ("allowedScopeMask", Cbor::Uint(n.allowed_scope_mask)),
        ("requireVerifiedMerchant", Cbor::Bool(n.require_verified_merchant)),
    ];
    if let Some(p) = n.parent_id {
        meta_entries.push(("parentId", Cbor::Uint(p)));
    }
    let metadata_cbor = Cbor::text_map(meta_entries).encode();

    let lock = SimpleLockV0 {
        recipients,
        holders: vec![n.lock_account],
        expiry: expiry_secs,
        roles: vec![
            LockRole {
                account: n.agent_account,
                roles: vec![LockCapability::Send],
            },
            LockRole {
                account: n.root_principal,
                roles: vec![LockCapability::Release, LockCapability::Cancel],
            },
        ],
        tokens: vec![n.allowed_token_id.clone()],
        metadata: Some(metadata_cbor.clone()),
    };

    let mut notes = vec![];
    if view.effective_revoked {
        notes.push("mandate (or an ancestor) is revoked: nothing to migrate".to_string());
    }
    if n.expiry.timestamp_millis() <= now_ms {
        notes.push("mandate expired: a P11 lock needs a future expiry".to_string());
    }
    if n.agent_account == n.root_principal {
        notes.push("agent and principal are the same account".to_string());
    }
    notes.push(
        "per-tx/daily limits, consent gate and scopes are enforced by the enhanced predicate contract referenced in metadata"
            .to_string(),
    );
    let devnet_eligible = !view.effective_revoked && n.expiry.timestamp_millis() > now_ms;

    let json = json!({
        "version": 0,
        "variant": "simpleV0",
        "holders": lock.holders.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
        "roles": lock.roles.iter().map(|r| json!({
            "account": r.account.to_string(),
            "roles": r.roles.iter().map(|c| c.json_name()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "tokens": lock.tokens,
        "recipients": match &lock.recipients {
            LockRecipients::Any => json!("Any"),
            LockRecipients::Limited(v) => json!(v.iter().map(|a| a.to_string()).collect::<Vec<_>>()),
        },
        "expiry": iso_secs(expiry_secs),
        "metadata": {
            "schema": "cordon-mandate/v1",
            "mandateId": n.id,
            "parentId": n.parent_id,
            "consentAnchorTx": hex::encode(n.consent_anchor_hash.0),
            "vaaAnchorTx": hex::encode(n.vaa_anchor_hash.0),
            "enhancedPredicateContract": format!("<{},{}>", predicate.index, predicate.subindex),
            "maxPerTx": n.max_per_tx.to_string(),
            "dailyLimit": n.daily_limit.to_string(),
            "totalCap": n.total_cap.to_string(),
            "humanConsentThreshold": n.human_consent_threshold.to_string(),
            "allowedScopeMask": n.allowed_scope_mask,
            "requireVerifiedMerchant": n.require_verified_merchant,
        },
    });

    Ok(P11Export {
        create_cbor: lock.create_cbor()?,
        output_cbor: lock.output_cbor()?,
        metadata_cbor,
        lock,
        json,
        devnet_eligible,
        eligibility_notes: notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: AccountAddress = AccountAddress([
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E,
        0x1F, 0x20,
    ]);

    /// Fixture of `LockCreateConfig::SimpleV0` from concordium-base@release/p11
    /// (`protocol_level_locks`): recipients any, holder = role account =
    /// ADDRESS, role send, expiry 1804806000, token "tT", no metadata.
    const CREATE_FIXTURE: &str = "a16873696d706c655630a565726f6c657381a265726f6c6573816473656e64676163636f756e74d99d73a201d99d71a1011903970358200102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f2066657870697279c11a6b93277066746f6b656e738162745467686f6c6465727381d99d73a201d99d71a1011903970358200102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f206a726563697069656e747363616e79";

    /// Fixture of the `LockConfig::V0` query output from the p11 node
    /// (`plt-scheduler/src/protocol_level_locks/queries.rs`): roles [fund, send].
    const OUTPUT_FIXTURE: &str = "a765726f6c657381a265726f6c6573826466756e646473656e64676163636f756e74d99d73a201d99d71a1011903970358200102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f2066657870697279c11a6b93277066746f6b656e738162745467686f6c6465727381d99d73a201d99d71a1011903970358200102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f206776617269616e746873696d706c6556306776657273696f6e006a726563697069656e747363616e79";

    fn fixture_lock() -> SimpleLockV0 {
        SimpleLockV0 {
            recipients: LockRecipients::Any,
            holders: vec![ADDRESS],
            expiry: 1804806000,
            roles: vec![LockRole {
                account: ADDRESS,
                roles: vec![LockCapability::Send],
            }],
            tokens: vec!["tT".into()],
            metadata: None,
        }
    }

    #[test]
    fn create_config_matches_release_p11_fixture() {
        assert_eq!(hex::encode(fixture_lock().create_cbor().unwrap()), CREATE_FIXTURE);
    }

    #[test]
    fn output_config_matches_release_p11_fixture() {
        // Holder ADDRESS is also the Send role: effective roles = [fund, send].
        let lock = fixture_lock();
        assert_eq!(
            lock.effective_roles(),
            vec![LockRole {
                account: ADDRESS,
                roles: vec![LockCapability::Fund, LockCapability::Send]
            }]
        );
        assert_eq!(hex::encode(lock.output_cbor().unwrap()), OUTPUT_FIXTURE);
    }

    #[test]
    fn fixtures_decode_with_strict_reader() {
        for f in [CREATE_FIXTURE, OUTPUT_FIXTURE] {
            let bytes = hex::decode(f).unwrap();
            let v = Cbor::decode(&bytes).unwrap();
            assert_eq!(v.encode(), bytes, "re-encoding must be byte-identical");
        }
    }

    #[test]
    fn limited_recipients_and_metadata() {
        let mut lock = fixture_lock();
        lock.recipients = LockRecipients::Limited(vec![ADDRESS, ADDRESS]);
        lock.metadata = Some(Cbor::text_map([("mandateId", Cbor::Uint(1))]).encode());
        let enc = lock.create_cbor().unwrap();
        let v = Cbor::decode(&enc).unwrap();
        let inner = v.get(&Cbor::text("simpleV0")).unwrap();
        assert!(matches!(inner.get(&Cbor::text("recipients")), Some(Cbor::Array(a)) if a.len() == 2));
        assert!(inner.get(&Cbor::text("metadata")).is_some());
        // fund may not be granted explicitly
        lock.roles[0].roles.push(LockCapability::Fund);
        assert!(lock.create_cbor().is_err());
    }
}
