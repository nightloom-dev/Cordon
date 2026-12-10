//! `cordon-guardian` (:4001): the `k3` co-signer of every Lock Account, the
//! policy engine in front of it, the CIS-4 delegation-credential issuer, the
//! Verify & Access adapter and the EU AI Act Art. 12 journal with on-chain
//! Merkle anchoring. See TECH_SPEC §4.1.

pub mod agent;
pub mod api;
pub mod attack;
pub mod audit_log;
pub mod chain_ops;
pub mod cosign;
pub mod db;
pub mod demo;
pub mod dev;
pub mod error;
pub mod events;
pub mod flows;
pub mod session;
pub mod state;

pub use api::router;
pub use state::AppState;

use std::net::SocketAddr;
use std::sync::Arc;

/// Default port of the Guardian.
pub const DEFAULT_PORT: u16 = 4001;

/// Port from `GUARDIAN_PORT`, else `PORT`, else 4001.
pub fn port_from_env() -> u16 {
    std::env::var("GUARDIAN_PORT")
        .ok()
        .or_else(|| std::env::var("PORT").ok())
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

/// Bind and serve until the process ends. Starts the auto-anchor task, the
/// reservation sweeper and, with demo sessions on, theirs.
pub async fn serve(state: Arc<AppState>, addr: SocketAddr) -> anyhow::Result<()> {
    audit_log::spawn_auto_anchor(state.clone());
    spawn_reservation_sweeper(state.clone());
    session::spawn_sweeper(state.clone());
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("cordon-guardian listening on http://{addr} ({} ledger)", state.ledger.kind());
    axum::serve(listener, router(state)).await?;
    Ok(())
}

/// Expire spend reservations whose transaction can no longer land.
pub fn spawn_reservation_sweeper(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
        loop {
            tick.tick().await;
            match state.db.expire_reservations(state.now_ms()) {
                Ok(n) if n > 0 => tracing::info!("expired {n} spend reservation(s)"),
                Ok(_) => {}
                Err(e) => tracing::warn!("reservation sweep failed: {e:#}"),
            }
        }
    });
}

/// `tracing` subscriber honouring `RUST_LOG` (default `info`).
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,tower_http=info")),
        )
        .try_init();
}
