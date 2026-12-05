//! EU AI Act Art. 12 journal: Merkle anchoring (`register_data` +
//! `cordon_mandate.anchor_audit_root`) and inclusion proofs.

use crate::chain_ops::{outcome_rejection, MANDATE_UPDATE_ENERGY};
use crate::db::AnchorRow;
use crate::error::{ApiError, ApiResult};
use crate::events;
use crate::state::AppState;
use cordon_core::audit::{anchor_register_data, verify_chain, AuditEntry, GENESIS_PREV_HASH};
use cordon_core::hashing::Hash32;
use cordon_core::mandate::{hash, to_param, AnchorAuditRootParams};
use cordon_core::merkle;
use serde_json::{json, Value};

fn entry_hashes(entries: &[AuditEntry]) -> ApiResult<Vec<Hash32>> {
    entries
        .iter()
        .map(|e| e.entry_hash_bytes().map_err(ApiError::from))
        .collect()
}

pub fn anchor_json(a: &AnchorRow) -> Value {
    json!({
        "epoch": a.epoch,
        "merkleRoot": a.merkle_root,
        "fromSeq": a.from_seq,
        "toSeq": a.to_seq,
        "entryCount": a.entry_count(),
        "registerDataTxHash": a.register_data_tx_hash,
        "contractTxHash": a.contract_tx_hash,
        "createdAt": a.created_at,
    })
}

/// Anchor every journal entry not yet covered by an epoch. Returns `None`
/// when there is nothing to anchor.
pub async fn anchor_pending(state: &AppState) -> ApiResult<Option<AnchorRow>> {
    let _guard = state.anchor_lock.lock().await;
    let head = state.db.audit_head_seq()?;
    let latest = state.db.latest_anchor()?;
    let from = latest.as_ref().map(|a| a.to_seq + 1).unwrap_or(1);
    if head < from {
        return Ok(None);
    }
    let entries = state.db.audit_range(from, head)?;
    verify_chain(&entries).map_err(|e| ApiError::internal(format!("journal integrity: {e}")))?;
    let expected_prev = match from {
        1 => GENESIS_PREV_HASH.to_string(),
        _ => state
            .db
            .audit_entry(from - 1)?
            .map(|e| e.entry_hash)
            .ok_or_else(|| ApiError::internal("journal gap before anchor range"))?,
    };
    if entries.first().map(|e| e.prev_hash.as_str()) != Some(expected_prev.as_str()) {
        return Err(ApiError::internal("journal integrity: anchor range does not link to the previous entry"));
    }
    let hashes = entry_hashes(&entries)?;
    let root = merkle::root(&hashes);
    let epoch = latest.as_ref().map(|a| a.epoch + 1).unwrap_or(1);
    let count = entries.len() as u64;

    let rd = state.register_data(anchor_register_data(epoch, from, head, &root)).await?;
    let ct = state
        .guardian_update(
            state.contracts.mandate,
            "cordon_mandate.anchor_audit_root",
            to_param(&AnchorAuditRootParams {
                epoch,
                merkle_root: hash(root),
                entry_count: count,
            }),
            MANDATE_UPDATE_ENERGY,
        )
        .await?;
    if !ct.success {
        return Err(ApiError::from(outcome_rejection(&ct)));
    }
    let row = AnchorRow {
        epoch,
        merkle_root: hex::encode(root),
        from_seq: from,
        to_seq: head,
        register_data_tx_hash: Some(rd.tx_hash.clone()),
        contract_tx_hash: Some(ct.tx_hash.clone()),
        created_at: state.now_ms(),
    };
    state.db.insert_anchor(&row)?;
    tracing::info!(epoch, from, to = head, "anchored audit root {}", row.merkle_root);
    let mut ev = anchor_json(&row);
    ev["registerDataExplorerUrl"] = json!(state.explorer_tx(&rd.tx_hash));
    state.events.publish(events::AUDIT_ANCHORED, ev);
    Ok(Some(row))
}

/// `GET /api/audit/:seq/proof`: the entry, its Merkle inclusion proof in
/// its epoch, and whether the epoch root matches `get_audit_root` on chain.
/// Anchors on demand when the entry is not covered yet.
pub async fn proof(state: &AppState, seq: u64) -> ApiResult<Value> {
    let entry = state
        .db
        .audit_entry(seq)?
        .ok_or_else(|| ApiError::not_found(format!("no journal entry {seq}")))?;
    let anchor = match state.db.anchor_for_seq(seq)? {
        Some(a) => a,
        None => {
            anchor_pending(state).await?;
            state
                .db
                .anchor_for_seq(seq)?
                .ok_or_else(|| ApiError::internal("entry not covered after anchoring"))?
        }
    };
    let entries = state.db.audit_range(anchor.from_seq, anchor.to_seq)?;
    let hashes = entry_hashes(&entries)?;
    let root = merkle::root(&hashes);
    if hex::encode(root) != anchor.merkle_root {
        return Err(ApiError::internal(format!(
            "journal epoch {} no longer matches its anchored root",
            anchor.epoch
        )));
    }
    let idx = (seq - anchor.from_seq) as usize;
    let steps = merkle::proof(&hashes, idx).ok_or_else(|| ApiError::internal("cannot build proof"))?;
    let leaf = entry.entry_hash_bytes()?;
    let verified_locally = merkle::verify(&leaf, &steps, &root) && hex::encode(entry.compute_hash()) == entry.entry_hash;
    let onchain = state.mandates.get_audit_root(anchor.epoch).await;
    let (verified_on_chain, onchain_json) = match &onchain {
        Ok(Some(r)) => (
            r.merkle_root.0 == root && r.entry_count == anchor.entry_count(),
            json!({
                "merkleRoot": hex::encode(r.merkle_root.0),
                "entryCount": r.entry_count,
                "anchoredAt": r.anchored_at.timestamp_millis(),
            }),
        ),
        Ok(None) => (false, Value::Null),
        Err(e) => (false, json!({ "error": e.to_string() })),
    };
    let rd = anchor.register_data_tx_hash.clone();
    Ok(json!({
        "entry": entry,
        "entryPreimage": entry.preimage(),
        "leafHash": hex::encode(merkle::leaf_hash(&leaf)),
        "merkleRoot": anchor.merkle_root,
        "proof": steps,
        "epoch": anchor.epoch,
        "fromSeq": anchor.from_seq,
        "toSeq": anchor.to_seq,
        "entryCount": anchor.entry_count(),
        "registerDataTxHash": rd,
        "registerDataExplorerUrl": rd.as_deref().and_then(|h| state.explorer_tx(h)),
        "contractTxHash": anchor.contract_tx_hash,
        "onChainRoot": onchain_json,
        "verifiedLocally": verified_locally,
        "verifiedOnChain": verified_on_chain && verified_locally,
        "hashing": {
            "entryHash": "SHA-256(canonical_json(entry fields))",
            "leaf": "SHA-256(0x00 || entryHash)",
            "node": "SHA-256(0x01 || left || right); an odd node is carried up",
        },
    }))
}

/// Background task: anchor periodically when new entries exist.
pub fn spawn_auto_anchor(state: std::sync::Arc<AppState>) {
    let secs = state.settings.anchor_interval_secs;
    if secs == 0 {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(secs));
        tick.tick().await;
        loop {
            tick.tick().await;
            if let Err(e) = anchor_pending(&state).await {
                tracing::warn!("auto-anchor failed: {}", e.body);
            }
        }
    });
}
