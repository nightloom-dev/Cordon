//! `cordon dev`: the Guardian and the facilitator on one simulated chain.

use anyhow::Result;
use cordon_core::address::fmt_account;
use cordon_core::config::{Config, LedgerKind};
use cordon_facilitator::{FacilitatorParts, FacilitatorState, SettleNotifier, Settings};
use cordon_guardian::db::Db;
use cordon_guardian::demo::{DemoWorld, ExternalRegistry};
use cordon_guardian::{dev as gdev, flows, AppState};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

/// Settlement callback straight into the Guardian (same process).
pub struct InProcessGuardian(pub Arc<AppState>);

#[async_trait::async_trait]
impl SettleNotifier for InProcessGuardian {
    async fn settled(&self, body: Value) -> anyhow::Result<Value> {
        let b: flows::SettledBody = serde_json::from_value(body)?;
        flows::settled(&self.0, b).await.map_err(|e| anyhow::anyhow!("{}", e.body))
    }
}

/// The merchants registry to load: the one named, or the repository's.
fn registry_path(arg: Option<PathBuf>) -> Option<PathBuf> {
    match arg {
        Some(p) if p.as_os_str() == "none" => None,
        Some(p) => Some(p),
        None => ["apps/merchants/registry.json", "../apps/merchants/registry.json", "../../apps/merchants/registry.json"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.is_file()),
    }
}

pub async fn run(
    guardian_port: u16,
    facilitator_port: u16,
    db: Option<PathBuf>,
    seed: bool,
    registry: Option<PathBuf>,
) -> Result<()> {
    let mut cfg = Config::from_current_env()?;
    cfg.ledger = LedgerKind::Memory;
    if std::env::var("GUARDIAN_URL").is_err() {
        cfg.guardian_url = format!("http://localhost:{guardian_port}");
    }
    if std::env::var("FACILITATOR_URL").is_err() {
        cfg.facilitator_url = format!("http://localhost:{facilitator_port}");
    }
    let ext = match registry_path(registry) {
        Some(p) => {
            let r = ExternalRegistry::load(&p)?;
            eprintln!("merchants registry {} ({} identities, origin {})", p.display(), r.agents.len(), r.origin);
            if std::env::var("MERCHANTS_URL").is_err() {
                cfg.merchants_url = r.origin.clone();
            }
            Some(r)
        }
        None => None,
    };
    let world = DemoWorld::build_with(cfg, ext)?;
    let db = match db {
        Some(p) => {
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).ok();
            }
            // The simulated chain starts empty on every run: so must the index.
            if p.exists() {
                std::fs::remove_file(&p)?;
            }
            Db::open(&p)?
        }
        None => Db::in_memory()?,
    };
    let guardian = AppState::from_world(world.clone(), db);
    let fac = FacilitatorState::new(FacilitatorParts {
        cfg: world.cfg.clone(),
        ledger: world.shared_ledger(),
        sponsor: world.sponsor.clone(),
        mandate_contract: Some(world.contracts.mandate),
        cis4: Some(world.contracts.cis4),
        notifier: Some(Arc::new(InProcessGuardian(guardian.clone()))),
        settings: Settings::from_env(),
    });

    if seed {
        let m = gdev::dev_create_mandate(&guardian, gdev::DevMandateBody::default())
            .await
            .map_err(|e| anyhow::anyhow!("seeding the demo mandate: {}", e.body))?;
        eprintln!("seeded mandate {}", m["mandateId"]);
    }

    let acc = |a| fmt_account(a);
    eprintln!(
        "\n  Cordon dev stack (in-memory Concordium)\n\
         \x20 guardian     http://localhost:{guardian_port}   (dev API: /api/dev/world, /api/dev/mandates, /api/dev/purchase)\n\
         \x20 facilitator  http://localhost:{facilitator_port}\n\
         \x20 principal    {}\n\
         \x20 lock account {}\n\
         \x20 sponsor      {}\n\
         \x20 contracts    cordon_mandate <{},0>  CIS-4 <{},0>  CIS-8004 <{},0>\n\
         \x20 merchants    {}  (mock API: /mock/mandates, /mock/sub-delegate, /mock/nonce/:account)\n",
        acc(&world.principal.address),
        acc(&world.lock_account),
        acc(&world.sponsor.address),
        world.contracts.mandate.index,
        world.contracts.cis4.index,
        world.contracts.cis8004.index,
        world.cfg.merchants_url,
    );

    let g = cordon_guardian::serve(guardian, SocketAddr::from(([0, 0, 0, 0], guardian_port)));
    let f = cordon_facilitator::serve(fac, SocketAddr::from(([0, 0, 0, 0], facilitator_port)));
    tokio::try_join!(g, f)?;
    Ok(())
}
