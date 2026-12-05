//! `cordon` — operator CLI for Cordon (Dev 1).
//!
//! * `cordon dev` — Guardian (:4001) + facilitator (:4002) on one in-memory
//!   Concordium simulation (real contract wasm, real signatures and ZK).
//! * `cordon deploy-contracts` — deploy + init `cordon_mandate` and the CIS-4
//!   registry on testnet from the Guardian account.
//! * `cordon lock-setup` — turn a fresh account into a Lock Account
//!   (`k0..k3`, keyThreshold 2) and optionally fund it with EUDemo.
//! * `cordon register-agents` — register agents / merchants in CIS-8004
//!   (optionally bound to an external key through CIS-8).
//! * `cordon attack-leaked-key` — the published-`k2` attack.
//! * `cordon migrate --pll --mandate <id>` — P11 `LockConfigV0` export.
//! * `cordon keygen` — Ed25519 keys for the Lock Account.

mod chain_cmds;
mod dev;
mod registry;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "cordon", version, about = "Cordon operator CLI (Guardian, facilitator, Lock Accounts, CIS-8004, P11)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the Guardian and the facilitator on one in-memory chain.
    Dev {
        #[arg(long, env = "GUARDIAN_PORT", default_value_t = 4001)]
        guardian_port: u16,
        #[arg(long, env = "FACILITATOR_PORT", default_value_t = 4002)]
        facilitator_port: u16,
        /// SQLite file for the Guardian (default: in memory).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Create and register the demo mandate on start.
        #[arg(long)]
        seed: bool,
        /// The merchants app's public identities (`registry.json` with its
        /// `cards/`): registered in the simulated CIS-8004 registry in place
        /// of the built-in merchants. Default: `apps/merchants/registry.json`
        /// when it exists; `--registry none` for the built-in ones.
        #[arg(long, env = "CORDON_DEV_REGISTRY")]
        registry: Option<PathBuf>,
    },
    /// Generate Ed25519 keys (hex).
    Keygen {
        #[arg(long, default_value_t = 1)]
        count: usize,
        /// Labels, one per key (e.g. k0,k1,k2).
        #[arg(long, value_delimiter = ',')]
        labels: Vec<String>,
    },
    /// Deploy and initialize cordon_mandate and the CIS-4 registry (testnet).
    DeployContracts {
        /// Only print what would be deployed.
        #[arg(long)]
        dry_run: bool,
        /// Reuse an existing CIS-4 registry instead of creating one.
        #[arg(long)]
        cis4: Option<String>,
    },
    /// Configure a Lock Account: keys k0..k3 on credential 0, keyThreshold 2.
    LockSetup {
        /// Key export of the (fresh) Lock Account.
        #[arg(long)]
        lock_key: PathBuf,
        /// Public keys (hex); generated (and written to --keys-out) if omitted.
        #[arg(long)]
        k0: Option<String>,
        #[arg(long)]
        k1: Option<String>,
        #[arg(long)]
        k2: Option<String>,
        /// Guardian key (default: GUARDIAN_KEY_PATH key 0).
        #[arg(long)]
        k3: Option<String>,
        #[arg(long, default_value_t = 2)]
        threshold: u8,
        /// Where generated private keys are written (gitignored).
        #[arg(long, default_value = "./secrets/lock-keys.json")]
        keys_out: PathBuf,
        /// Fund the Lock Account with PLT from this account export.
        #[arg(long)]
        fund_from: Option<PathBuf>,
        /// Amount in token base units (EUDemo: 6 decimals).
        #[arg(long, default_value_t = 50_000_000)]
        amount: u64,
        #[arg(long)]
        dry_run: bool,
    },
    /// Register agents / merchants in the CIS-8004 Agent Registry.
    RegisterAgents {
        /// JSON manifest (see scripts/agents.example.json).
        #[arg(long, default_value = "./scripts/agents.json")]
        manifest: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// The leaked-k2 attack against a Lock Account.
    AttackLeakedKey {
        #[arg(long)]
        mandate: u64,
        /// single_sig_transfer | update_credential_keys
        #[arg(long = "type", default_value = "single_sig_transfer")]
        attack_type: String,
        #[arg(long)]
        amount: Option<u64>,
        #[arg(long)]
        attacker: Option<String>,
        /// Submit directly to the node with DEMO_AGENT_K2_PRIVKEY_HEX instead
        /// of going through the Guardian's demo endpoint.
        #[arg(long)]
        direct: bool,
        #[arg(long, env = "GUARDIAN_URL", default_value = "http://localhost:4001")]
        guardian_url: String,
    },
    /// Export a mandate as a P11 LockConfigV0 (`--pll`).
    Migrate {
        #[arg(long)]
        pll: bool,
        #[arg(long)]
        mandate: u64,
        /// Directory for lock-config.json + CBOR hex files.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Read through the Guardian API instead of the node.
        #[arg(long)]
        via_guardian: bool,
        #[arg(long, env = "GUARDIAN_URL", default_value = "http://localhost:4001")]
        guardian_url: String,
    },
    /// Health of the Guardian and the facilitator.
    Status {
        #[arg(long, env = "GUARDIAN_URL", default_value = "http://localhost:4001")]
        guardian_url: String,
        #[arg(long, env = "FACILITATOR_URL", default_value = "http://localhost:4002")]
        facilitator_url: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    cordon_core::config::dotenv_load();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,tower_http=warn")),
        )
        .with_writer(std::io::stderr)
        .try_init();
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Dev { guardian_port, facilitator_port, db, seed, registry } => {
            dev::run(guardian_port, facilitator_port, db, seed, registry).await
        }
        Cmd::Keygen { count, labels } => chain_cmds::keygen(count, labels),
        Cmd::DeployContracts { dry_run, cis4 } => chain_cmds::deploy_contracts(dry_run, cis4).await,
        Cmd::LockSetup { lock_key, k0, k1, k2, k3, threshold, keys_out, fund_from, amount, dry_run } => {
            chain_cmds::lock_setup(chain_cmds::LockSetup {
                lock_key,
                k0,
                k1,
                k2,
                k3,
                threshold,
                keys_out,
                fund_from,
                amount,
                dry_run,
            })
            .await
        }
        Cmd::RegisterAgents { manifest, dry_run } => registry::register_agents(&manifest, dry_run).await,
        Cmd::AttackLeakedKey { mandate, attack_type, amount, attacker, direct, guardian_url } => {
            chain_cmds::attack(mandate, &attack_type, amount, attacker, direct, &guardian_url).await
        }
        Cmd::Migrate { pll, mandate, out, via_guardian, guardian_url } => {
            anyhow::ensure!(pll, "only `--pll` (P11 Protocol-Level Locks) migration is supported");
            chain_cmds::migrate_pll(mandate, out, via_guardian, &guardian_url).await
        }
        Cmd::Status { guardian_url, facilitator_url } => chain_cmds::status(&guardian_url, &facilitator_url).await,
    }
}
