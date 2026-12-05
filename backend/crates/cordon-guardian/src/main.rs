//! `cordon-guardian` binary. With `CORDON_LEDGER=grpc` (default when a
//! mandate contract is configured) it connects to the Concordium node; with
//! `CORDON_LEDGER=memory` it runs on the in-memory ledger with the demo
//! world (use `cordon dev` to run the Guardian and the facilitator
//! together on one simulated chain).

use cordon_core::config::{Config, LedgerKind};
use cordon_guardian::{db::Db, demo::DemoWorld, init_tracing, port_from_env, serve, AppState};
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cordon_core::config::dotenv_load();
    init_tracing();
    let cfg = Config::from_env()?;
    let state = match cfg.ledger {
        LedgerKind::Memory => {
            tracing::warn!(
                "running on the in-memory ledger: the facilitator is not part of this process; \
                 use `cordon dev` to run both services on one simulated chain"
            );
            let world = DemoWorld::build(cfg.clone())?;
            let db = match std::env::var("GUARDIAN_DB_PATH") {
                Ok(p) if !p.is_empty() => Db::open(std::path::Path::new(&p))?,
                _ => Db::in_memory()?,
            };
            AppState::from_world(world, db)
        }
        _ => AppState::from_config(cfg).await?,
    };
    let addr = SocketAddr::from(([0, 0, 0, 0], port_from_env()));
    serve(state, addr).await
}
