//! `cordon-facilitator` binary (gRPC node). The in-memory ledger is only
//! meaningful together with the Guardian on the same simulated chain: use
//! `cordon dev` for that.

use cordon_core::config::{Config, LedgerKind};
use cordon_facilitator::{port_from_env, serve, FacilitatorState};
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cordon_core::config::dotenv_load();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
    let cfg = Config::from_env()?;
    if cfg.ledger == LedgerKind::Memory {
        anyhow::bail!(
            "CORDON_LEDGER=memory: the facilitator must share the simulated chain with the Guardian; run `cordon dev` instead"
        );
    }
    let st = FacilitatorState::from_config(cfg).await?;
    serve(st, SocketAddr::from(([0, 0, 0, 0], port_from_env()))).await
}
