//! Server-sent events for the Principal Dashboard (`GET /api/events`).
//!
//! Event names (TECH_SPEC §4.1): `mandate_updated`, `cosign_allow`,
//! `cosign_deny`, `payment_settled`, `consent_requested`,
//! `consent_approved`, `branch_revoked`, `audit_anchored`,
//! `attack_blocked`.

use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tokio::sync::broadcast;

pub const MANDATE_UPDATED: &str = "mandate_updated";
pub const COSIGN_ALLOW: &str = "cosign_allow";
pub const COSIGN_DENY: &str = "cosign_deny";
pub const PAYMENT_SETTLED: &str = "payment_settled";
pub const CONSENT_REQUESTED: &str = "consent_requested";
pub const CONSENT_APPROVED: &str = "consent_approved";
pub const BRANCH_REVOKED: &str = "branch_revoked";
pub const AUDIT_ANCHORED: &str = "audit_anchored";
pub const ATTACK_BLOCKED: &str = "attack_blocked";

#[derive(Debug, Clone, Serialize)]
pub struct GuardianEvent {
    pub id: u64,
    pub event: String,
    pub data: Value,
    pub at: u64,
}

pub struct EventBus {
    tx: broadcast::Sender<GuardianEvent>,
    counter: AtomicU64,
    recent: Mutex<VecDeque<GuardianEvent>>,
}

const RECENT: usize = 200;

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self {
            tx,
            counter: AtomicU64::new(0),
            recent: Mutex::new(VecDeque::with_capacity(RECENT)),
        }
    }

    pub fn publish(&self, event: &str, data: Value) {
        let ev = GuardianEvent {
            id: self.counter.fetch_add(1, Ordering::SeqCst) + 1,
            event: event.to_string(),
            data,
            at: cordon_core::now_ms(),
        };
        tracing::debug!(event = %ev.event, id = ev.id, "sse");
        {
            let mut r = self.recent.lock().unwrap_or_else(|p| p.into_inner());
            if r.len() == RECENT {
                r.pop_front();
            }
            r.push_back(ev.clone());
        }
        // No subscribers is fine.
        let _ = self.tx.send(ev);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GuardianEvent> {
        self.tx.subscribe()
    }

    /// Recently published events (oldest first), optionally after an id.
    pub fn recent(&self, after: Option<u64>) -> Vec<GuardianEvent> {
        let r = self.recent.lock().unwrap_or_else(|p| p.into_inner());
        r.iter().filter(|e| after.map_or(true, |a| e.id > a)).cloned().collect()
    }
}
