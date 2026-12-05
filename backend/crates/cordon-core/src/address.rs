//! Small helpers around Concordium account / contract addresses.

use crate::base::contracts_common::{AccountAddress, ContractAddress};
use anyhow::{anyhow, Context};

/// Parse a Base58Check account address.
pub fn parse_account(s: &str) -> anyhow::Result<AccountAddress> {
    s.trim()
        .parse::<AccountAddress>()
        .map_err(|e| anyhow!("invalid account address {s:?}: {e}"))
}

/// Base58Check form of an account address.
pub fn fmt_account(a: &AccountAddress) -> String {
    a.to_string()
}

/// Parse `"<index,subindex>"`, `"index,subindex"` or a bare `"index"`.
pub fn parse_contract(s: &str) -> anyhow::Result<ContractAddress> {
    let t = s.trim().trim_start_matches('<').trim_end_matches('>');
    let mut parts = t.split(',');
    let index: u64 = parts
        .next()
        .ok_or_else(|| anyhow!("empty contract address"))?
        .trim()
        .parse()
        .with_context(|| format!("invalid contract index in {s:?}"))?;
    let subindex: u64 = match parts.next() {
        Some(p) => p
            .trim()
            .parse()
            .with_context(|| format!("invalid contract subindex in {s:?}"))?,
        None => 0,
    };
    Ok(ContractAddress::new(index, subindex))
}

/// `"<index,subindex>"`.
pub fn fmt_contract(c: &ContractAddress) -> String {
    format!("<{},{}>", c.index, c.subindex)
}

/// Deterministic account address derived from a label (memory ledger / tests
/// only). Uses the same Base58Check encoding as real addresses.
pub fn account_from_seed(label: &str) -> AccountAddress {
    let h = crate::hashing::sha256(format!("cordon:test-account:{label}").as_bytes());
    AccountAddress(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_formats() {
        let c = parse_contract("<12802,0>").unwrap();
        assert_eq!((c.index, c.subindex), (12802, 0));
        assert_eq!(fmt_contract(&c), "<12802,0>");
        assert_eq!(parse_contract("7").unwrap(), ContractAddress::new(7, 0));
        assert_eq!(parse_contract("7, 1").unwrap(), ContractAddress::new(7, 1));
        assert!(parse_contract("x").is_err());
    }

    #[test]
    fn account_roundtrip() {
        let a = account_from_seed("principal");
        let s = fmt_account(&a);
        assert_eq!(parse_account(&s).unwrap(), a);
    }
}
