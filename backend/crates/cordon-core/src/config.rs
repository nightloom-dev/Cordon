//! Shared environment configuration (`.env.example`, TECH_SPEC §4.6).
//!
//! Every backend binary (guardian, facilitator, CLI) reads the same variables.
//! Missing optional values fall back to the frozen testnet constants.

use crate::address::{parse_account, parse_contract};
use crate::base::contracts_common::{AccountAddress, ContractAddress};
use anyhow::{Context, Result};
use std::path::PathBuf;

pub const DEFAULT_GRPC_ENDPOINT: &str = "https://grpc.testnet.concordium.com:20000";
pub const DEFAULT_REGISTRY_MCP_URL: &str = "https://agent-registry-mcp.concordium.com";
pub const DEFAULT_EXPLORER_BASE: &str = "https://testnet.ccdscan.io";
pub const DEFAULT_CIS8004_INDEX: u64 = 12802;
pub const DEFAULT_CIS8_INDEX: u64 = 12801;
pub const DEFAULT_PLT_TOKEN_ID: &str = "EUDemo";
pub const DEFAULT_PLT_DECIMALS: u8 = 6;

/// Which ledger backend the services talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerKind {
    /// A live Concordium node over gRPC (`CCD_GRPC_ENDPOINT`).
    Grpc,
    /// The in-process simulator (offline demo / tests).
    Memory,
}

impl LedgerKind {
    pub fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "grpc" | "testnet" | "node" => Ok(LedgerKind::Grpc),
            "memory" | "mem" | "sim" | "offline" => Ok(LedgerKind::Memory),
            other => anyhow::bail!("CORDON_LEDGER must be `grpc` or `memory`, got `{other}`"),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LedgerKind::Grpc => "grpc",
            LedgerKind::Memory => "memory",
        }
    }
}

/// The full shared configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub network: String,
    pub grpc_endpoint: String,
    pub ledger: LedgerKind,
    pub cis8004: ContractAddress,
    pub cis8: ContractAddress,
    pub registry_mcp_url: String,
    pub plt_token_id: String,
    pub plt_decimals: u8,
    pub cordon_mandate: Option<ContractAddress>,
    pub cis4: Option<ContractAddress>,

    pub guardian_account: Option<AccountAddress>,
    pub guardian_key_path: Option<PathBuf>,
    pub sponsor_account: Option<AccountAddress>,
    pub sponsor_key_path: Option<PathBuf>,
    pub cis4_issuer_key_path: Option<PathBuf>,

    pub demo_principal_account: Option<AccountAddress>,
    pub demo_lock_account: Option<AccountAddress>,
    pub demo_agent_k2_privkey_hex: Option<String>,
    pub demo_agent_token_id: Option<String>,
    pub demo_subagent_sol_token_id: Option<String>,
    pub merchant_a_badge: Option<String>,
    pub merchant_b_badge: Option<String>,

    pub guardian_url: String,
    pub facilitator_url: String,
    pub merchants_url: String,
    pub explorer_base: String,

    /// Shared secret between facilitator and guardian for
    /// `POST /api/internal/settled`.
    pub internal_token: String,
    /// V&A verifier base URL (empty → built-in demo verifier).
    pub va_verifier_url: Option<String>,
    /// Guardian SQLite path.
    pub guardian_db: PathBuf,
    /// Directory of compiled contract modules (`contracts/concordium-out`).
    pub contracts_out_dir: PathBuf,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn var_or(name: &str, default: &str) -> String {
    var(name).unwrap_or_else(|| default.to_string())
}

fn account_var(name: &str) -> Result<Option<AccountAddress>> {
    var(name)
        .map(|v| parse_account(&v).with_context(|| format!("{name} is not a valid account address")))
        .transpose()
}

fn contract_var(name: &str) -> Result<Option<ContractAddress>> {
    var(name)
        .map(|v| parse_contract(&v).with_context(|| format!("{name} is not a valid contract index")))
        .transpose()
}

impl Config {
    /// Load `.env` (if present, searching parent directories) and read the
    /// environment.
    pub fn from_env() -> Result<Self> {
        let _ = dotenv_load();
        Self::from_current_env()
    }

    /// Read the process environment without touching `.env`.
    pub fn from_current_env() -> Result<Self> {
        let network = var_or("CCD_NETWORK", crate::TESTNET_CAIP2);
        let ledger = LedgerKind::parse(&var_or("CORDON_LEDGER", "grpc"))?;
        let cis8004 = contract_var("CCD_CIS8004_INDEX")?
            .unwrap_or(ContractAddress::new(DEFAULT_CIS8004_INDEX, 0));
        let cis8 =
            contract_var("CCD_CIS8_INDEX")?.unwrap_or(ContractAddress::new(DEFAULT_CIS8_INDEX, 0));
        let plt_decimals = match var("CCD_PLT_DECIMALS") {
            Some(d) => d.parse().context("CCD_PLT_DECIMALS must be a small integer")?,
            None => DEFAULT_PLT_DECIMALS,
        };
        let internal_token = var("CORDON_INTERNAL_TOKEN").unwrap_or_else(|| {
            // Deterministic per-network fallback so guardian + facilitator
            // started from the same .env agree without extra setup.
            hex::encode(crate::hashing::sha256(format!("cordon:internal:{network}").as_bytes()))
        });
        Ok(Config {
            grpc_endpoint: var_or("CCD_GRPC_ENDPOINT", DEFAULT_GRPC_ENDPOINT),
            ledger,
            cis8004,
            cis8,
            registry_mcp_url: var_or("CCD_REGISTRY_MCP_URL", DEFAULT_REGISTRY_MCP_URL),
            plt_token_id: var_or("CCD_PLT_TOKEN_ID", DEFAULT_PLT_TOKEN_ID),
            plt_decimals,
            cordon_mandate: contract_var("CORDON_MANDATE_INDEX")?,
            cis4: contract_var("CORDON_CIS4_INDEX")?,
            guardian_account: account_var("GUARDIAN_ACCOUNT")?,
            guardian_key_path: var("GUARDIAN_KEY_PATH").map(PathBuf::from),
            sponsor_account: account_var("SPONSOR_ACCOUNT")?,
            sponsor_key_path: var("SPONSOR_KEY_PATH").map(PathBuf::from),
            cis4_issuer_key_path: var("CIS4_ISSUER_KEY_PATH").map(PathBuf::from),
            demo_principal_account: account_var("DEMO_PRINCIPAL_ACCOUNT")?,
            demo_lock_account: account_var("DEMO_LOCK_ACCOUNT")?,
            demo_agent_k2_privkey_hex: var("DEMO_AGENT_K2_PRIVKEY_HEX"),
            demo_agent_token_id: var("DEMO_AGENT_TOKEN_ID"),
            demo_subagent_sol_token_id: var("DEMO_SUBAGENT_SOL_TOKEN_ID"),
            merchant_a_badge: var("MERCHANT_A_BADGE"),
            merchant_b_badge: var("MERCHANT_B_BADGE"),
            guardian_url: var_or("GUARDIAN_URL", "http://localhost:4001"),
            facilitator_url: var_or("FACILITATOR_URL", "http://localhost:4002"),
            merchants_url: var_or("MERCHANTS_URL", "http://localhost:4010"),
            explorer_base: var("EXPLORER_BASE")
                .or_else(|| var("NEXT_PUBLIC_EXPLORER_BASE"))
                .unwrap_or_else(|| DEFAULT_EXPLORER_BASE.to_string()),
            internal_token,
            va_verifier_url: var("VA_VERIFIER_URL"),
            guardian_db: PathBuf::from(var_or("GUARDIAN_DB_PATH", "./data/guardian.sqlite")),
            contracts_out_dir: PathBuf::from(var_or(
                "CORDON_CONTRACTS_OUT",
                "./contracts/concordium-out",
            )),
            network,
        })
    }

    pub fn is_testnet(&self) -> bool {
        self.network == crate::TESTNET_CAIP2
    }

    pub fn require_mandate_contract(&self) -> Result<ContractAddress> {
        self.cordon_mandate
            .context("CORDON_MANDATE_INDEX is not set (run scripts/deploy-contracts.sh)")
    }

    pub fn require_cis4_contract(&self) -> Result<ContractAddress> {
        self.cis4.context("CORDON_CIS4_INDEX is not set (run scripts/deploy-contracts.sh)")
    }

    /// Explorer link for a transaction hash.
    pub fn explorer_tx_url(&self, tx_hash: &str) -> String {
        let base = self.explorer_base.trim_end_matches('/');
        if base.contains("ccdscan") {
            format!("{base}/?dcount=1&dentity=transaction&dhash={tx_hash}")
        } else {
            format!("{base}/transaction/{tx_hash}")
        }
    }

    /// Explorer link for an account.
    pub fn explorer_account_url(&self, account: &str) -> String {
        let base = self.explorer_base.trim_end_matches('/');
        if base.contains("ccdscan") {
            format!("{base}/?dcount=1&dentity=account&daddress={account}")
        } else {
            format!("{base}/account/{account}")
        }
    }
}

/// Minimal `.env` loader: reads `KEY=VALUE` lines from the first `.env` found
/// in the current directory or its ancestors. Existing variables win.
pub fn dotenv_load() -> Option<PathBuf> {
    let mut dir = std::env::current_dir().ok()?;
    loop {
        let candidate = dir.join(".env");
        if candidate.is_file() {
            let text = std::fs::read_to_string(&candidate).ok()?;
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let line = line.strip_prefix("export ").unwrap_or(line);
                if let Some((k, v)) = line.split_once('=') {
                    let k = k.trim();
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    if std::env::var_os(k).is_none() {
                        std::env::set_var(k, v);
                    }
                }
            }
            return Some(candidate);
        }
        if !dir.pop() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_kind_parse() {
        assert_eq!(LedgerKind::parse("memory").unwrap(), LedgerKind::Memory);
        assert_eq!(LedgerKind::parse("").unwrap(), LedgerKind::Grpc);
        assert!(LedgerKind::parse("ethereum").is_err());
    }

    #[test]
    fn explorer_urls() {
        let mut c = Config::from_current_env().unwrap();
        c.explorer_base = "https://testnet.ccdscan.io".into();
        assert!(c.explorer_tx_url("ab").contains("dhash=ab"));
        c.explorer_base = "https://ccdexplorer.io/testnet".into();
        assert_eq!(c.explorer_tx_url("ab"), "https://ccdexplorer.io/testnet/transaction/ab");
    }
}
