//! SQLite persistence (TECH_SPEC §4.5, plus Guardian-internal tables).
//!
//! The connection lives behind a `std::sync::Mutex`; every method holds it
//! only for the duration of one short statement batch. The Art. 12 journal
//! append (`append_audit`) reads the chain head and inserts the new entry
//! under the same lock, so the hash chain cannot fork.

use anyhow::{Context, Result};
use cordon_core::audit::{AuditEntry, Decision, NewAuditEntry, GENESIS_PREV_HASH};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS va_sessions (
    id TEXT PRIMARY KEY,
    principal_account TEXT,
    status TEXT NOT NULL,
    vra_tx_hash TEXT,
    vaa_tx_hash TEXT,
    attributes_json TEXT,
    created_at INTEGER NOT NULL,
    statements_json TEXT,
    request_json TEXT,
    var_json TEXT,
    mode TEXT,
    failure_reason TEXT
);
CREATE TABLE IF NOT EXISTS mandates_meta (
    mandate_id INTEGER PRIMARY KEY,
    lock_account TEXT NOT NULL,
    agent_pubkey TEXT NOT NULL,
    cis4_holder_key TEXT NOT NULL,
    cis4_tx_hash TEXT,
    consent_tx_hash TEXT,
    demo_privkey_k2 TEXT,
    create_tx_hash TEXT,
    root_principal TEXT,
    created_at INTEGER
);
CREATE TABLE IF NOT EXISTS spend_reservations (
    decision_id TEXT PRIMARY KEY,
    mandate_id INTEGER NOT NULL,
    lock_account TEXT NOT NULL,
    amount INTEGER NOT NULL,
    nonce INTEGER NOT NULL,
    status TEXT NOT NULL,
    tx_hash TEXT,
    created_at INTEGER NOT NULL,
    tx_digest TEXT,
    pay_to TEXT,
    intent_hash TEXT,
    expires_at INTEGER,
    audit_seq INTEGER
);
CREATE TABLE IF NOT EXISTS audit_entries (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    decision_id TEXT UNIQUE NOT NULL,
    mandate_id INTEGER,
    lock_account TEXT,
    merchant_token_id INTEGER,
    pay_to TEXT,
    asset TEXT,
    amount INTEGER,
    decision TEXT NOT NULL,
    reason TEXT NOT NULL,
    tx_digest TEXT,
    prev_hash TEXT NOT NULL,
    entry_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS mandate_labels (
    mandate_id INTEGER PRIMARY KEY,
    label TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS audit_anchors (
    epoch INTEGER PRIMARY KEY,
    merkle_root TEXT NOT NULL,
    from_seq INTEGER NOT NULL,
    to_seq INTEGER NOT NULL,
    register_data_tx_hash TEXT,
    contract_tx_hash TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS cis4_credentials (
    holder_key TEXT PRIMARY KEY,
    mandate_id INTEGER NOT NULL,
    credential_json TEXT NOT NULL,
    register_tx_hash TEXT,
    revoke_tx_hash TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS used_challenges (
    challenge TEXT PRIMARY KEY,
    decision_id TEXT NOT NULL,
    mandate_id INTEGER,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS consents (
    intent_hash TEXT PRIMARY KEY,
    mandate_id INTEGER NOT NULL,
    request_tx_hash TEXT,
    approve_tx_hash TEXT,
    status TEXT NOT NULL,
    amount INTEGER,
    pay_to TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS demo_sessions (
    mandate_id INTEGER PRIMARY KEY,
    token_hash TEXT NOT NULL,
    holder_key TEXT NOT NULL,
    holder_secret TEXT NOT NULL,
    ip TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    closed INTEGER NOT NULL DEFAULT 0
);
"#;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaSessionRow {
    pub id: String,
    pub principal_account: Option<String>,
    pub status: String,
    pub vra_tx_hash: Option<String>,
    pub vaa_tx_hash: Option<String>,
    pub attributes: Option<Value>,
    pub created_at: u64,
    pub statements: Vec<String>,
    pub request: Option<Value>,
    pub mode: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MandateMeta {
    pub mandate_id: u64,
    pub lock_account: String,
    pub agent_pubkey: String,
    pub cis4_holder_key: String,
    pub cis4_tx_hash: Option<String>,
    pub consent_tx_hash: Option<String>,
    #[serde(skip)]
    pub demo_privkey_k2: Option<String>,
    pub create_tx_hash: Option<String>,
    pub root_principal: Option<String>,
}

/// A visitor's demo session: the sub-mandate it was given (`session.rs`).
#[derive(Debug, Clone)]
pub struct DemoSession {
    pub mandate_id: u64,
    /// Who asked for it, as the proxy in front reports them.
    pub ip: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reservation {
    pub decision_id: String,
    pub mandate_id: u64,
    pub lock_account: String,
    pub amount: u64,
    pub nonce: u64,
    pub status: String,
    pub tx_hash: Option<String>,
    pub created_at: u64,
    pub tx_digest: Option<String>,
    pub pay_to: Option<String>,
    pub intent_hash: Option<String>,
    pub expires_at: Option<u64>,
    pub audit_seq: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorRow {
    pub epoch: u64,
    pub merkle_root: String,
    pub from_seq: u64,
    pub to_seq: u64,
    pub register_data_tx_hash: Option<String>,
    pub contract_tx_hash: Option<String>,
    pub created_at: u64,
}

impl AnchorRow {
    pub fn entry_count(&self) -> u64 {
        self.to_seq + 1 - self.from_seq
    }
}

#[derive(Debug, Clone)]
pub struct CredentialRow {
    pub holder_key: String,
    pub mandate_id: u64,
    pub credential_json: Value,
    pub register_tx_hash: Option<String>,
    pub revoke_tx_hash: Option<String>,
}

fn u(v: i64) -> u64 {
    v.max(0) as u64
}

fn json_opt(s: Option<String>) -> Option<Value> {
    s.and_then(|s| serde_json::from_str(&s).ok())
}

fn audit_from_row(r: &Row) -> rusqlite::Result<AuditEntry> {
    let decision: String = r.get("decision")?;
    Ok(AuditEntry {
        seq: u(r.get("seq")?),
        decision_id: r.get("decision_id")?,
        mandate_id: r.get::<_, Option<i64>>("mandate_id")?.map(u),
        lock_account: r.get("lock_account")?,
        merchant_token_id: r.get::<_, Option<i64>>("merchant_token_id")?.map(u),
        pay_to: r.get("pay_to")?,
        asset: r.get("asset")?,
        amount: r.get::<_, Option<i64>>("amount")?.map(|a| u(a).to_string()),
        decision: Decision::parse(&decision).unwrap_or(Decision::Deny),
        reason: r.get("reason")?,
        tx_digest: r.get("tx_digest")?,
        prev_hash: r.get("prev_hash")?,
        entry_hash: r.get("entry_hash")?,
        created_at: u(r.get("created_at")?),
    })
}

fn reservation_from_row(r: &Row) -> rusqlite::Result<Reservation> {
    Ok(Reservation {
        decision_id: r.get("decision_id")?,
        mandate_id: u(r.get("mandate_id")?),
        lock_account: r.get("lock_account")?,
        amount: u(r.get("amount")?),
        nonce: u(r.get("nonce")?),
        status: r.get("status")?,
        tx_hash: r.get("tx_hash")?,
        created_at: u(r.get("created_at")?),
        tx_digest: r.get("tx_digest")?,
        pay_to: r.get("pay_to")?,
        intent_hash: r.get("intent_hash")?,
        expires_at: r.get::<_, Option<i64>>("expires_at")?.map(u),
        audit_seq: r.get::<_, Option<i64>>("audit_seq")?.map(u),
    })
}

fn anchor_from_row(r: &Row) -> rusqlite::Result<AnchorRow> {
    Ok(AnchorRow {
        epoch: u(r.get("epoch")?),
        merkle_root: r.get("merkle_root")?,
        from_seq: u(r.get("from_seq")?),
        to_seq: u(r.get("to_seq")?),
        register_data_tx_hash: r.get("register_data_tx_hash")?,
        contract_tx_hash: r.get("contract_tx_hash")?,
        created_at: u(r.get("created_at")?),
    })
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            }
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::init(conn)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        Ok(f(&c)?)
    }

    // --- V&A sessions -------------------------------------------------------

    pub fn insert_va_session(&self, s: &VaSessionRow) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO va_sessions (id, principal_account, status, vra_tx_hash, created_at, statements_json, request_json, mode)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    s.id,
                    s.principal_account,
                    s.status,
                    s.vra_tx_hash,
                    s.created_at as i64,
                    serde_json::to_string(&s.statements).unwrap(),
                    s.request.as_ref().map(|v| v.to_string()),
                    s.mode,
                ],
            )
        })?;
        Ok(())
    }

    pub fn va_session(&self, id: &str) -> Result<Option<VaSessionRow>> {
        self.with(|c| {
            c.query_row("SELECT * FROM va_sessions WHERE id = ?1", [id], |r| {
                let statements: Option<String> = r.get("statements_json")?;
                Ok(VaSessionRow {
                    id: r.get("id")?,
                    principal_account: r.get("principal_account")?,
                    status: r.get("status")?,
                    vra_tx_hash: r.get("vra_tx_hash")?,
                    vaa_tx_hash: r.get("vaa_tx_hash")?,
                    attributes: json_opt(r.get("attributes_json")?),
                    created_at: u(r.get("created_at")?),
                    statements: statements.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
                    request: json_opt(r.get("request_json")?),
                    mode: r.get("mode")?,
                    failure_reason: r.get("failure_reason")?,
                })
            })
            .optional()
        })
    }

    pub fn complete_va_session(
        &self,
        id: &str,
        status: &str,
        vaa_tx_hash: Option<&str>,
        attributes: Option<&Value>,
        var: Option<&Value>,
        mode: &str,
        failure_reason: Option<&str>,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE va_sessions SET status = ?2, vaa_tx_hash = ?3, attributes_json = ?4, var_json = ?5, mode = ?6, failure_reason = ?7 WHERE id = ?1",
                params![
                    id,
                    status,
                    vaa_tx_hash,
                    attributes.map(|v| v.to_string()),
                    var.map(|v| v.to_string()),
                    mode,
                    failure_reason
                ],
            )
        })?;
        Ok(())
    }

    /// Latest verified V&A session of a principal.
    pub fn latest_verified_va(&self, principal: &str) -> Result<Option<VaSessionRow>> {
        let id: Option<String> = self.with(|c| {
            c.query_row(
                "SELECT id FROM va_sessions WHERE principal_account = ?1 AND status = 'verified' ORDER BY created_at DESC LIMIT 1",
                [principal],
                |r| r.get(0),
            )
            .optional()
        })?;
        match id {
            Some(id) => self.va_session(&id),
            None => Ok(None),
        }
    }

    // --- mandates -----------------------------------------------------------

    pub fn upsert_mandate_meta(&self, m: &MandateMeta) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mandates_meta (mandate_id, lock_account, agent_pubkey, cis4_holder_key, cis4_tx_hash, consent_tx_hash, demo_privkey_k2, create_tx_hash, root_principal, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(mandate_id) DO UPDATE SET lock_account = excluded.lock_account, agent_pubkey = excluded.agent_pubkey,
                   cis4_holder_key = excluded.cis4_holder_key, cis4_tx_hash = COALESCE(excluded.cis4_tx_hash, mandates_meta.cis4_tx_hash),
                   consent_tx_hash = COALESCE(excluded.consent_tx_hash, mandates_meta.consent_tx_hash),
                   demo_privkey_k2 = COALESCE(excluded.demo_privkey_k2, mandates_meta.demo_privkey_k2),
                   create_tx_hash = COALESCE(excluded.create_tx_hash, mandates_meta.create_tx_hash),
                   root_principal = COALESCE(excluded.root_principal, mandates_meta.root_principal)",
                params![
                    m.mandate_id as i64,
                    m.lock_account,
                    m.agent_pubkey,
                    m.cis4_holder_key,
                    m.cis4_tx_hash,
                    m.consent_tx_hash,
                    m.demo_privkey_k2,
                    m.create_tx_hash,
                    m.root_principal,
                    cordon_core::now_ms() as i64
                ],
            )
        })?;
        Ok(())
    }

    /// A name for people (the dashboard's), set when the mandate is created.
    pub fn set_mandate_label(&self, id: u64, label: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mandate_labels (mandate_id, label) VALUES (?1, ?2)
                 ON CONFLICT(mandate_id) DO UPDATE SET label = excluded.label",
                params![id as i64, label],
            )
        })?;
        Ok(())
    }

    pub fn mandate_label(&self, id: u64) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT label FROM mandate_labels WHERE mandate_id = ?1", [id as i64], |r| r.get(0))
                .optional()
        })
    }

    pub fn mandate_meta(&self, id: u64) -> Result<Option<MandateMeta>> {
        self.with(|c| {
            c.query_row("SELECT * FROM mandates_meta WHERE mandate_id = ?1", [id as i64], |r| {
                Ok(MandateMeta {
                    mandate_id: u(r.get("mandate_id")?),
                    lock_account: r.get("lock_account")?,
                    agent_pubkey: r.get("agent_pubkey")?,
                    cis4_holder_key: r.get("cis4_holder_key")?,
                    cis4_tx_hash: r.get("cis4_tx_hash")?,
                    consent_tx_hash: r.get("consent_tx_hash")?,
                    demo_privkey_k2: r.get("demo_privkey_k2")?,
                    create_tx_hash: r.get("create_tx_hash")?,
                    root_principal: r.get("root_principal")?,
                })
            })
            .optional()
        })
    }

    /// Demo private key registered for a holder key: the `k2` of any mandate,
    /// or the key a demo session's credential was issued to.
    pub fn demo_privkey_for_holder(&self, holder_hex: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row(
                "SELECT demo_privkey_k2 FROM mandates_meta WHERE (agent_pubkey = ?1 OR cis4_holder_key = ?1) AND demo_privkey_k2 IS NOT NULL
                 UNION ALL SELECT holder_secret FROM demo_sessions WHERE holder_key = ?1 LIMIT 1",
                [holder_hex],
                |r| r.get(0),
            )
            .optional()
        })
        .map(|o| o.flatten())
    }

    // --- demo sessions ------------------------------------------------------

    pub fn insert_demo_session(&self, s: &DemoSession, token_hash: &str, holder_key: &str, holder_secret: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO demo_sessions (mandate_id, token_hash, holder_key, holder_secret, ip, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![s.mandate_id as i64, token_hash, holder_key, holder_secret, s.ip, s.expires_at as i64],
            )
        })?;
        Ok(())
    }

    /// SHA-256 (hex) of the token that speaks for a session's mandate.
    pub fn demo_session_token_hash(&self, mandate_id: u64) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT token_hash FROM demo_sessions WHERE mandate_id = ?1", [mandate_id as i64], |r| r.get(0))
                .optional()
        })
    }

    /// Sessions whose mandate still holds its share of the parent's budget.
    pub fn open_demo_sessions(&self) -> Result<Vec<DemoSession>> {
        self.with(|c| {
            c.prepare("SELECT mandate_id, ip, expires_at FROM demo_sessions WHERE closed = 0")?
                .query_map([], |r| Ok(DemoSession { mandate_id: u(r.get(0)?), ip: r.get(1)?, expires_at: u(r.get(2)?) }))?
                .collect()
        })
    }

    pub fn close_demo_session(&self, mandate_id: u64) -> Result<()> {
        self.with(|c| c.execute("UPDATE demo_sessions SET closed = 1 WHERE mandate_id = ?1", [mandate_id as i64]))?;
        Ok(())
    }

    /// Every mandate that is or was a demo session: left out of its parent's tree.
    pub fn demo_session_ids(&self) -> Result<std::collections::HashSet<u64>> {
        self.with(|c| {
            c.prepare("SELECT mandate_id FROM demo_sessions")?
                .query_map([], |r| Ok(u(r.get(0)?)))?
                .collect()
        })
    }

    // --- reservations -------------------------------------------------------

    pub fn reservation(&self, decision_id: &str) -> Result<Option<Reservation>> {
        self.with(|c| {
            c.query_row(
                "SELECT * FROM spend_reservations WHERE decision_id = ?1",
                [decision_id],
                reservation_from_row,
            )
            .optional()
        })
    }

    /// Active (`reserved`, unexpired) reservations of a lock account.
    pub fn active_reservations(&self, lock: &str, now_ms: u64) -> Result<Vec<Reservation>> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT * FROM spend_reservations WHERE lock_account = ?1 AND status = 'reserved' AND (expires_at IS NULL OR expires_at > ?2)",
            )?;
            let rows = st.query_map(params![lock, now_ms as i64], reservation_from_row)?;
            rows.collect()
        })
    }

    pub fn insert_reservation(&self, r: &Reservation) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO spend_reservations (decision_id, mandate_id, lock_account, amount, nonce, status, tx_hash, created_at, tx_digest, pay_to, intent_hash, expires_at, audit_seq)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    r.decision_id,
                    r.mandate_id as i64,
                    r.lock_account,
                    r.amount as i64,
                    r.nonce as i64,
                    r.status,
                    r.tx_hash,
                    r.created_at as i64,
                    r.tx_digest,
                    r.pay_to,
                    r.intent_hash,
                    r.expires_at.map(|v| v as i64),
                    r.audit_seq.map(|v| v as i64)
                ],
            )
        })?;
        Ok(())
    }

    pub fn set_reservation_status(&self, decision_id: &str, status: &str, tx_hash: Option<&str>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE spend_reservations SET status = ?2, tx_hash = COALESCE(?3, tx_hash) WHERE decision_id = ?1",
                params![decision_id, status, tx_hash],
            )
        })?;
        Ok(())
    }

    pub fn set_reservation_audit_seq(&self, decision_id: &str, seq: u64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE spend_reservations SET audit_seq = ?2 WHERE decision_id = ?1",
                params![decision_id, seq as i64],
            )
        })?;
        Ok(())
    }

    /// Expire stale reservations; returns how many were released.
    pub fn expire_reservations(&self, now_ms: u64) -> Result<usize> {
        self.with(|c| {
            c.execute(
                "UPDATE spend_reservations SET status = 'expired' WHERE status = 'reserved' AND expires_at IS NOT NULL AND expires_at <= ?1",
                [now_ms as i64],
            )
        })
    }

    // --- audit journal ------------------------------------------------------

    /// Append an entry to the hash chain. Fails if `decision_id` exists.
    pub fn append_audit(&self, new: NewAuditEntry, decision: Decision, created_at: u64) -> Result<AuditEntry> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let tx = c.unchecked_transaction()?;
        let head: Option<(i64, String)> = tx
            .query_row("SELECT seq, entry_hash FROM audit_entries ORDER BY seq DESC LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let (seq, prev) = match head {
            Some((s, h)) => (u(s) + 1, h),
            None => (1, GENESIS_PREV_HASH.to_string()),
        };
        let amount = new.amount;
        let entry = AuditEntry::chain(seq, new, decision, &prev, created_at);
        tx.execute(
            "INSERT INTO audit_entries (seq, decision_id, mandate_id, lock_account, merchant_token_id, pay_to, asset, amount, decision, reason, tx_digest, prev_hash, entry_hash, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                entry.seq as i64,
                entry.decision_id,
                entry.mandate_id.map(|v| v as i64),
                entry.lock_account,
                entry.merchant_token_id.map(|v| v as i64),
                entry.pay_to,
                entry.asset,
                amount.map(|v| v as i64),
                entry.decision.as_str(),
                entry.reason,
                entry.tx_digest,
                entry.prev_hash,
                entry.entry_hash,
                entry.created_at as i64
            ],
        )?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn audit_by_decision(&self, decision_id: &str) -> Result<Option<AuditEntry>> {
        self.with(|c| {
            c.query_row("SELECT * FROM audit_entries WHERE decision_id = ?1", [decision_id], audit_from_row)
                .optional()
        })
    }

    pub fn audit_entry(&self, seq: u64) -> Result<Option<AuditEntry>> {
        self.with(|c| {
            c.query_row("SELECT * FROM audit_entries WHERE seq = ?1", [seq as i64], audit_from_row)
                .optional()
        })
    }

    /// Latest entries (newest first), optionally for one mandate.
    pub fn audit_entries(&self, mandate_id: Option<u64>, limit: u64) -> Result<Vec<AuditEntry>> {
        self.with(|c| match mandate_id {
            Some(m) => {
                let mut st = c.prepare("SELECT * FROM audit_entries WHERE mandate_id = ?1 ORDER BY seq DESC LIMIT ?2")?;
                let rows = st.query_map(params![m as i64, limit as i64], audit_from_row)?;
                rows.collect()
            }
            None => {
                let mut st = c.prepare("SELECT * FROM audit_entries ORDER BY seq DESC LIMIT ?1")?;
                let rows = st.query_map(params![limit as i64], audit_from_row)?;
                rows.collect()
            }
        })
    }

    /// Entries `from..=to` in order.
    pub fn audit_range(&self, from: u64, to: u64) -> Result<Vec<AuditEntry>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT * FROM audit_entries WHERE seq >= ?1 AND seq <= ?2 ORDER BY seq ASC")?;
            let rows = st.query_map(params![from as i64, to as i64], audit_from_row)?;
            rows.collect()
        })
    }

    pub fn audit_head_seq(&self) -> Result<u64> {
        self.with(|c| c.query_row("SELECT COALESCE(MAX(seq), 0) FROM audit_entries", [], |r| r.get::<_, i64>(0)))
            .map(u)
    }

    // --- anchors ------------------------------------------------------------

    pub fn latest_anchor(&self) -> Result<Option<AnchorRow>> {
        self.with(|c| {
            c.query_row("SELECT * FROM audit_anchors ORDER BY epoch DESC LIMIT 1", [], anchor_from_row)
                .optional()
        })
    }

    pub fn anchor_for_seq(&self, seq: u64) -> Result<Option<AnchorRow>> {
        self.with(|c| {
            c.query_row(
                "SELECT * FROM audit_anchors WHERE from_seq <= ?1 AND to_seq >= ?1",
                [seq as i64],
                anchor_from_row,
            )
            .optional()
        })
    }

    pub fn insert_anchor(&self, a: &AnchorRow) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO audit_anchors (epoch, merkle_root, from_seq, to_seq, register_data_tx_hash, contract_tx_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    a.epoch as i64,
                    a.merkle_root,
                    a.from_seq as i64,
                    a.to_seq as i64,
                    a.register_data_tx_hash,
                    a.contract_tx_hash,
                    a.created_at as i64
                ],
            )
        })?;
        Ok(())
    }

    // --- CIS-4 credentials ----------------------------------------------------

    pub fn insert_credential(&self, holder: &str, mandate_id: u64, cred: &Value, tx: Option<&str>) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO cis4_credentials (holder_key, mandate_id, credential_json, register_tx_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(holder_key) DO UPDATE SET mandate_id = excluded.mandate_id, credential_json = excluded.credential_json,
                   register_tx_hash = excluded.register_tx_hash, revoke_tx_hash = NULL",
                params![holder, mandate_id as i64, cred.to_string(), tx, cordon_core::now_ms() as i64],
            )
        })?;
        Ok(())
    }

    pub fn credential(&self, holder: &str) -> Result<Option<CredentialRow>> {
        self.with(|c| {
            c.query_row("SELECT * FROM cis4_credentials WHERE holder_key = ?1", [holder], |r| {
                let s: String = r.get("credential_json")?;
                Ok(CredentialRow {
                    holder_key: r.get("holder_key")?,
                    mandate_id: u(r.get("mandate_id")?),
                    credential_json: serde_json::from_str(&s).unwrap_or(Value::Null),
                    register_tx_hash: r.get("register_tx_hash")?,
                    revoke_tx_hash: r.get("revoke_tx_hash")?,
                })
            })
            .optional()
        })
    }

    pub fn credentials_for_mandates(&self, ids: &[u64]) -> Result<Vec<CredentialRow>> {
        let mut out = vec![];
        for id in ids {
            let rows: Vec<String> = self.with(|c| {
                let mut st = c.prepare("SELECT holder_key FROM cis4_credentials WHERE mandate_id = ?1")?;
                let rows = st.query_map([*id as i64], |r| r.get(0))?;
                rows.collect()
            })?;
            for h in rows {
                if let Some(c) = self.credential(&h)? {
                    out.push(c);
                }
            }
        }
        Ok(out)
    }

    pub fn set_credential_revoked(&self, holder: &str, tx: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "UPDATE cis4_credentials SET revoke_tx_hash = ?2 WHERE holder_key = ?1",
                params![holder, tx],
            )
        })?;
        Ok(())
    }

    // --- ZK challenges ------------------------------------------------------

    /// The decision that consumed a presentation challenge, if any.
    pub fn challenge_owner(&self, challenge: &str) -> Result<Option<String>> {
        self.with(|c| {
            c.query_row("SELECT decision_id FROM used_challenges WHERE challenge = ?1", [challenge], |r| r.get(0))
                .optional()
        })
    }

    /// Record a presentation challenge for a decision. Returns the decision
    /// that already used it, if it is a different one.
    pub fn use_challenge(&self, challenge: &str, decision_id: &str, mandate_id: u64) -> Result<Option<String>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let existing: Option<String> = c
            .query_row("SELECT decision_id FROM used_challenges WHERE challenge = ?1", [challenge], |r| r.get(0))
            .optional()?;
        match existing {
            Some(d) if d != decision_id => Ok(Some(d)),
            Some(_) => Ok(None),
            None => {
                c.execute(
                    "INSERT INTO used_challenges (challenge, decision_id, mandate_id, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![challenge, decision_id, mandate_id as i64, cordon_core::now_ms() as i64],
                )?;
                Ok(None)
            }
        }
    }

    // --- consents -------------------------------------------------------------

    pub fn upsert_consent(
        &self,
        intent: &str,
        mandate_id: u64,
        status: &str,
        request_tx: Option<&str>,
        approve_tx: Option<&str>,
        amount: Option<u64>,
        pay_to: Option<&str>,
    ) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO consents (intent_hash, mandate_id, request_tx_hash, approve_tx_hash, status, amount, pay_to, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(intent_hash) DO UPDATE SET status = excluded.status,
                   request_tx_hash = COALESCE(excluded.request_tx_hash, consents.request_tx_hash),
                   approve_tx_hash = COALESCE(excluded.approve_tx_hash, consents.approve_tx_hash),
                   amount = COALESCE(excluded.amount, consents.amount), pay_to = COALESCE(excluded.pay_to, consents.pay_to)",
                params![
                    intent,
                    mandate_id as i64,
                    request_tx,
                    approve_tx,
                    status,
                    amount.map(|a| a as i64),
                    pay_to,
                    cordon_core::now_ms() as i64
                ],
            )
        })?;
        Ok(())
    }

    /// Intent hashes known for a mandate (for `pendingConsents`).
    pub fn consent_intents(&self, mandate_id: u64) -> Result<Vec<String>> {
        self.with(|c| {
            let mut st = c.prepare("SELECT intent_hash FROM consents WHERE mandate_id = ?1 ORDER BY created_at DESC")?;
            let rows = st.query_map([mandate_id as i64], |r| r.get(0))?;
            rows.collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_chain_and_anchor_lookup() {
        let db = Db::in_memory().unwrap();
        for i in 0..3u64 {
            db.append_audit(
                NewAuditEntry {
                    decision_id: format!("d{i}"),
                    mandate_id: Some(1),
                    amount: Some(5),
                    reason: "OK".into(),
                    ..Default::default()
                },
                Decision::Allow,
                1000 + i,
            )
            .unwrap();
        }
        let all = db.audit_range(1, 3).unwrap();
        cordon_core::audit::verify_chain(&all).unwrap();
        assert_eq!(all[0].prev_hash, GENESIS_PREV_HASH);
        assert!(db
            .append_audit(NewAuditEntry { decision_id: "d1".into(), ..Default::default() }, Decision::Deny, 1)
            .is_err());
        db.insert_anchor(&AnchorRow {
            epoch: 1,
            merkle_root: "00".into(),
            from_seq: 1,
            to_seq: 3,
            register_data_tx_hash: None,
            contract_tx_hash: None,
            created_at: 0,
        })
        .unwrap();
        assert_eq!(db.anchor_for_seq(2).unwrap().unwrap().epoch, 1);
        assert!(db.anchor_for_seq(4).unwrap().is_none());
        assert_eq!(db.use_challenge("c", "d1", 1).unwrap(), None);
        assert_eq!(db.use_challenge("c", "d1", 1).unwrap(), None);
        assert_eq!(db.use_challenge("c", "d2", 1).unwrap(), Some("d1".into()));
    }
}
