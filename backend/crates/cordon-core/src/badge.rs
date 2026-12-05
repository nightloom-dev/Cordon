//! CIS-8004 merchant badges and the 5-check verifier.
//!
//! A badge is the Base58Check CIS-2 *token address* of the merchant's agent
//! NFT in the CIS-8004 Agent Registry: `base58check(0x02 ‖ leb128(index) ‖
//! leb128(subindex) ‖ tokenIdBytes)`; CIS-8004 token ids are 8-byte LE u64.
//!
//! The five checks (fail closed, first failure wins):
//!
//! 1. **parse** — the badge is a well-formed token address (and matches
//!    `merchantTokenId` if both are given);
//! 2. **trusted registry** — the contract is the configured CIS-8004
//!    registry (`<12802,0>` on testnet);
//! 3. **on-chain record** — `agentOf(token)` exists and is `Active`;
//! 4. **card integrity** — SHA-256 of the bytes served at `agent_uri` equals
//!    the on-chain `metadata_hash` (`CARD_HASH_MISMATCH`);
//! 5. **wallet binding** — `payTo == agent_wallet` (`PAYTO_WALLET_MISMATCH`).

use crate::base::contracts_common as concordium_std;
use crate::errors::{RejectCode, Rejection};
use crate::hashing::sha256;
use async_trait::async_trait;
use concordium_std::{
    AccountAddress, ContractAddress, Deserial, ParseResult, Read, Serial, Timestamp, Write,
};
use crate::mandate::HashSha2256;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const TOKEN_ADDRESS_VERSION: u8 = 2;
pub const CIS8004_CONTRACT_NAME: &str = "CIS-8004";

// ---------------------------------------------------------------------------
// Token addresses
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenAddress {
    pub index: u64,
    pub subindex: u64,
    pub token_id: u64,
}

fn leb128(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn read_leb128(b: &[u8], pos: &mut usize) -> anyhow::Result<u64> {
    let mut v: u64 = 0;
    let mut shift = 0;
    loop {
        let byte = *b.get(*pos).ok_or_else(|| anyhow::anyhow!("truncated LEB128"))?;
        *pos += 1;
        anyhow::ensure!(shift < 64, "LEB128 overflow");
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Ok(v);
        }
        shift += 7;
    }
}

fn checksum(payload: &[u8]) -> [u8; 4] {
    let h = sha256(&sha256(payload));
    [h[0], h[1], h[2], h[3]]
}

impl TokenAddress {
    pub fn new(contract: ContractAddress, token_id: u64) -> Self {
        Self {
            index: contract.index,
            subindex: contract.subindex,
            token_id,
        }
    }

    pub fn contract(&self) -> ContractAddress {
        ContractAddress::new(self.index, self.subindex)
    }

    pub fn encode(&self) -> String {
        let mut payload = vec![TOKEN_ADDRESS_VERSION];
        leb128(self.index, &mut payload);
        leb128(self.subindex, &mut payload);
        payload.extend_from_slice(&self.token_id.to_le_bytes());
        let cs = checksum(&payload);
        payload.extend_from_slice(&cs);
        bs58::encode(payload).into_string()
    }

    pub fn parse(s: &str) -> anyhow::Result<Self> {
        let raw = bs58::decode(s.trim()).into_vec()?;
        anyhow::ensure!(raw.len() > 5, "token address too short");
        let (payload, cs) = raw.split_at(raw.len() - 4);
        anyhow::ensure!(checksum(payload) == cs, "token address checksum mismatch");
        anyhow::ensure!(
            payload[0] == TOKEN_ADDRESS_VERSION,
            "token address version byte must be 2, got {}",
            payload[0]
        );
        let mut pos = 1;
        let index = read_leb128(payload, &mut pos)?;
        let subindex = read_leb128(payload, &mut pos)?;
        let tid = &payload[pos..];
        anyhow::ensure!(
            tid.len() == 8,
            "CIS-8004 token ids are 8-byte u64, got {} bytes",
            tid.len()
        );
        Ok(Self {
            index,
            subindex,
            token_id: u64::from_le_bytes(tid.try_into().unwrap()),
        })
    }
}

// ---------------------------------------------------------------------------
// CIS-8004 wire types (`agentOf`)
// ---------------------------------------------------------------------------

/// CIS-2 `TokenIdU64` form: `0x08 ‖ u64 LE`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgentTokenId(pub u64);

impl Serial for AgentTokenId {
    fn serial<W: Write>(&self, out: &mut W) -> Result<(), W::Err> {
        8u8.serial(out)?;
        self.0.serial(out)
    }
}

impl Deserial for AgentTokenId {
    fn deserial<R: Read>(source: &mut R) -> ParseResult<Self> {
        let len = u8::deserial(source)?;
        if len != 8 {
            return Err(Default::default());
        }
        Ok(AgentTokenId(u64::deserial(source)?))
    }
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct ExternalKeyId {
    pub namespace: String,
    pub key_type: String,
    pub public_key: Vec<u8>,
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub enum ExternalRefKind {
    Cis8(ExternalKeyId),
}

#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct ExternalReference {
    pub contract_address: ContractAddress,
    pub kind: ExternalRefKind,
}

#[derive(Serial, Deserial, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentStatus {
    Active,
    Revoked,
}

/// Return value of `CIS-8004.agentOf` (spec v1.1).
#[derive(Serial, Deserial, Clone, PartialEq, Eq, Debug)]
pub struct AgentView {
    pub token_id: AgentTokenId,
    pub owner_account: AccountAddress,
    pub agent_uri: Option<String>,
    pub metadata_hash: Option<HashSha2256>,
    pub external_reference: Option<ExternalReference>,
    pub agent_wallet: Option<AccountAddress>,
    pub status: AgentStatus,
    pub registered_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub revocation_reason: Option<String>,
}

impl AgentView {
    pub fn to_json(&self, registry: ContractAddress) -> Value {
        json!({
            "tokenId": self.token_id.0,
            "tokenAddress": TokenAddress::new(registry, self.token_id.0).encode(),
            "ownerAccount": self.owner_account.to_string(),
            "agentUri": self.agent_uri,
            "metadataHash": self.metadata_hash.map(|h| hex::encode(h.0)),
            "agentWallet": self.agent_wallet.map(|a| a.to_string()),
            "status": match self.status { AgentStatus::Active => "Active", AgentStatus::Revoked => "Revoked" },
            "externalReference": self.external_reference.as_ref().map(|r| {
                let ExternalRefKind::Cis8(k) = &r.kind;
                json!({
                    "contract": format!("<{},{}>", r.contract_address.index, r.contract_address.subindex),
                    "kind": "Cis8",
                    "namespace": k.namespace,
                    "keyType": k.key_type,
                    "publicKey": hex::encode(&k.public_key),
                })
            }),
            "registeredAt": self.registered_at.timestamp_millis(),
            "revokedAt": self.revoked_at.map(|t| t.timestamp_millis()),
            "revocationReason": self.revocation_reason,
        })
    }
}

/// Parameter of `CIS-8004.agentOf`.
pub fn agent_of_param(token_id: u64) -> Vec<u8> {
    concordium_std::to_bytes(&AgentTokenId(token_id))
}

// ---------------------------------------------------------------------------
// Sources
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("registry unavailable: {0}")]
    Unavailable(String),
    #[error("malformed registry response: {0}")]
    Malformed(String),
}

/// Reads agent records from a CIS-8004 registry.
#[async_trait]
pub trait AgentRegistry: Send + Sync {
    /// `Ok(None)` if the registry has no agent with that token id.
    async fn agent_of(
        &self,
        registry: ContractAddress,
        token_id: u64,
    ) -> Result<Option<AgentView>, RegistryError>;
}

/// Fetches Agent Card bytes.
#[async_trait]
pub trait CardFetcher: Send + Sync {
    async fn fetch(&self, uri: &str) -> anyhow::Result<Vec<u8>>;
}

/// HTTP(S) card fetcher. Hashes the bytes exactly as served: reqwest is built
/// without the `gzip`/`brotli` features, so bodies are never transparently
/// decompressed or re-encoded.
pub struct HttpCardFetcher {
    client: reqwest::Client,
}

impl HttpCardFetcher {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(6))
                .redirect(reqwest::redirect::Policy::limited(3))
                .build()
                .expect("reqwest client"),
        }
    }
}

impl Default for HttpCardFetcher {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl CardFetcher for HttpCardFetcher {
    async fn fetch(&self, uri: &str) -> anyhow::Result<Vec<u8>> {
        let resp = self
            .client
            .get(uri)
            .header("Accept", "application/json")
            .header("Cache-Control", "no-transform")
            .send()
            .await?;
        anyhow::ensure!(resp.status().is_success(), "HTTP {}", resp.status());
        Ok(resp.bytes().await?.to_vec())
    }
}

/// In-memory card store (tests, memory ledger demo world).
#[derive(Default, Clone)]
pub struct StaticCardFetcher {
    pub cards: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl StaticCardFetcher {
    pub fn insert(&self, uri: impl Into<String>, bytes: Vec<u8>) {
        self.cards.write().unwrap().insert(uri.into(), bytes);
    }
}

#[async_trait]
impl CardFetcher for StaticCardFetcher {
    async fn fetch(&self, uri: &str) -> anyhow::Result<Vec<u8>> {
        self.cards
            .read()
            .unwrap()
            .get(uri)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("404 {uri}"))
    }
}

/// Tries a primary card fetcher, then a fallback (e.g. static demo cards,
/// then HTTP).
pub struct ChainedCardFetcher(pub Vec<Arc<dyn CardFetcher>>);

#[async_trait]
impl CardFetcher for ChainedCardFetcher {
    async fn fetch(&self, uri: &str) -> anyhow::Result<Vec<u8>> {
        let mut last = anyhow::anyhow!("no card fetchers configured");
        for f in &self.0 {
            match f.fetch(uri).await {
                Ok(b) => return Ok(b),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

/// Reads `agentOf` through the hosted Agent Registry MCP (`tools/call agent_of`),
/// as an alternative to a direct gRPC `invokeInstance`.
pub struct McpAgentRegistry {
    pub base_url: String,
    pub network: String,
    client: reqwest::Client,
}

impl McpAgentRegistry {
    pub fn new(base_url: impl Into<String>, network: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            network: network.into(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(8))
                .build()
                .expect("reqwest client"),
        }
    }

    pub async fn call_tool(&self, name: &str, args: Value) -> Result<Value, RegistryError> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}});
        let resp: Value = self
            .client
            .post(format!("{}/mcp", self.base_url))
            .header("Accept", "application/json, text/event-stream")
            .json(&body)
            .send()
            .await
            .map_err(|e| RegistryError::Unavailable(e.to_string()))?
            .json()
            .await
            .map_err(|e| RegistryError::Malformed(e.to_string()))?;
        if let Some(err) = resp.get("error") {
            return Err(RegistryError::Unavailable(err.to_string()));
        }
        let text = resp
            .pointer("/result/content/0/text")
            .and_then(Value::as_str)
            .ok_or_else(|| RegistryError::Malformed(format!("unexpected MCP response: {resp}")))?;
        if resp.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
            return Err(RegistryError::Unavailable(text.to_string()));
        }
        serde_json::from_str(text).map_err(|e| RegistryError::Malformed(e.to_string()))
    }
}

/// Parse the hosted MCP's `agent_of` JSON into an [`AgentView`].
pub fn agent_view_from_mcp_json(v: &Value) -> Result<Option<AgentView>, RegistryError> {
    if v.is_null() {
        return Ok(None);
    }
    let m = |e: &str| RegistryError::Malformed(e.to_string());
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    let acct = |k: &str| -> Result<Option<AccountAddress>, RegistryError> {
        match s(k) {
            Some(a) if !a.is_empty() => a.parse().map(Some).map_err(|_| m(k)),
            _ => Ok(None),
        }
    };
    let token_id = v
        .get("token_id")
        .and_then(|t| t.as_u64().or_else(|| t.as_str().and_then(|s| s.parse().ok())))
        .ok_or_else(|| m("token_id"))?;
    let status = match s("status") {
        Some("Active") => AgentStatus::Active,
        Some("Revoked") => AgentStatus::Revoked,
        other => return Err(m(&format!("status {other:?}"))),
    };
    let metadata_hash = match s("metadata_hash") {
        Some(h) if !h.is_empty() => Some(HashSha2256(
            crate::hashing::parse_hash32(h).map_err(|_| m("metadata_hash"))?,
        )),
        _ => None,
    };
    let ts = |k: &str| -> Option<Timestamp> {
        let t = v.get(k)?;
        if let Some(n) = t.as_u64() {
            return Some(Timestamp::from_timestamp_millis(n));
        }
        let s = t.as_str()?;
        chrono::DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| Timestamp::from_timestamp_millis(d.timestamp_millis().max(0) as u64))
    };
    Ok(Some(AgentView {
        token_id: AgentTokenId(token_id),
        owner_account: acct("owner_account")?.ok_or_else(|| m("owner_account"))?,
        agent_uri: s("agent_uri").map(str::to_string),
        metadata_hash,
        external_reference: None,
        agent_wallet: acct("agent_wallet")?,
        status,
        registered_at: ts("registered_at").unwrap_or(Timestamp::from_timestamp_millis(0)),
        revoked_at: ts("revoked_at"),
        revocation_reason: s("revocation_reason").map(str::to_string),
    }))
}

#[async_trait]
impl AgentRegistry for McpAgentRegistry {
    async fn agent_of(
        &self,
        _registry: ContractAddress,
        token_id: u64,
    ) -> Result<Option<AgentView>, RegistryError> {
        let v = self
            .call_tool("agent_of", json!({"token_id": token_id, "network": self.network}))
            .await?;
        agent_view_from_mcp_json(&v)
    }
}

/// Reads `agentOf` with a contract invocation on a [`crate::chain::Ledger`].
pub struct LedgerAgentRegistry {
    pub ledger: Arc<dyn crate::chain::Ledger>,
}

#[async_trait]
impl AgentRegistry for LedgerAgentRegistry {
    async fn agent_of(
        &self,
        registry: ContractAddress,
        token_id: u64,
    ) -> Result<Option<AgentView>, RegistryError> {
        use crate::chain::InvokeOutcome;
        let out = self
            .ledger
            .invoke(
                registry,
                &format!("{CIS8004_CONTRACT_NAME}.agentOf"),
                agent_of_param(token_id),
                None,
            )
            .await
            .map_err(|e| RegistryError::Unavailable(e.to_string()))?;
        match out {
            InvokeOutcome::Success { return_value } => concordium_std::from_bytes(&return_value)
                .map(Some)
                .map_err(|_| RegistryError::Malformed("agentOf return value".into())),
            // CIS-8004 rejects `agentOf` for unknown token ids.
            InvokeOutcome::Reject { .. } => Ok(None),
        }
    }
}

// ---------------------------------------------------------------------------
// Verifier
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeCheck {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeReport {
    pub valid: bool,
    pub badge: Option<String>,
    pub registry: Option<String>,
    pub token_id: Option<u64>,
    pub agent_wallet: Option<String>,
    pub owner_account: Option<String>,
    pub agent_uri: Option<String>,
    pub card_sha256: Option<String>,
    pub metadata_hash: Option<String>,
    pub checks: Vec<BadgeCheck>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reject_code: Option<RejectCode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

pub struct BadgeVerifier {
    pub trusted_registry: ContractAddress,
    pub registry: Arc<dyn AgentRegistry>,
    pub cards: Arc<dyn CardFetcher>,
}

/// What the merchant claims (from `extra.cordonMandate`).
#[derive(Debug, Clone, Default)]
pub struct BadgeClaim {
    pub badge: Option<String>,
    pub merchant_token_id: Option<u64>,
    /// The account the payment goes to.
    pub pay_to: Option<AccountAddress>,
}

impl BadgeVerifier {
    /// Run the five checks. Returns the full report; `Err` carries the
    /// rejection of the first failing check.
    pub async fn verify(&self, claim: &BadgeClaim) -> (BadgeReport, Result<AgentView, Rejection>) {
        let mut report = BadgeReport {
            valid: false,
            badge: claim.badge.clone(),
            registry: None,
            token_id: None,
            agent_wallet: None,
            owner_account: None,
            agent_uri: None,
            card_sha256: None,
            metadata_hash: None,
            checks: vec![],
            reject_code: None,
            reason: None,
        };
        let res = self.run(claim, &mut report).await;
        match &res {
            Ok(_) => report.valid = true,
            Err(r) => {
                report.reject_code = Some(r.code);
                report.reason = Some(r.reason());
            }
        }
        (report, res)
    }

    async fn run(&self, claim: &BadgeClaim, report: &mut BadgeReport) -> Result<AgentView, Rejection> {
        let fail = |report: &mut BadgeReport, name: &'static str, code: RejectCode, detail: String| {
            report.checks.push(BadgeCheck {
                name,
                ok: false,
                detail: detail.clone(),
            });
            Err(Rejection::new(code, detail))
        };
        let pass = |report: &mut BadgeReport, name: &'static str, detail: String| {
            report.checks.push(BadgeCheck {
                name,
                ok: true,
                detail,
            });
        };

        // 1. parse
        let addr = match (&claim.badge, claim.merchant_token_id) {
            (Some(b), tid) => match TokenAddress::parse(b) {
                Ok(a) => {
                    if let Some(t) = tid {
                        if t != a.token_id {
                            return fail(
                                report,
                                "parse",
                                RejectCode::MerchantTokenMismatch,
                                format!("badge token id {} != merchantTokenId {t}", a.token_id),
                            );
                        }
                    }
                    a
                }
                Err(e) => {
                    return fail(report, "parse", RejectCode::BadgeMalformed, format!("badge {b:?}: {e}"))
                }
            },
            (None, Some(t)) => TokenAddress::new(self.trusted_registry, t),
            (None, None) => {
                return fail(
                    report,
                    "parse",
                    RejectCode::RecipientNotEligible,
                    "merchant presents no CIS-8004 badge (not registered in the Agent Registry)".into(),
                )
            }
        };
        report.token_id = Some(addr.token_id);
        report.registry = Some(format!("<{},{}>", addr.index, addr.subindex));
        report.badge.get_or_insert_with(|| addr.encode());
        pass(report, "parse", format!("token {} in <{},{}>", addr.token_id, addr.index, addr.subindex));

        // 2. trusted registry
        if addr.contract() != self.trusted_registry {
            return fail(
                report,
                "trustedRegistry",
                RejectCode::UntrustedRegistry,
                format!(
                    "badge registry <{},{}> is not the trusted CIS-8004 registry <{},{}>",
                    addr.index, addr.subindex, self.trusted_registry.index, self.trusted_registry.subindex
                ),
            );
        }
        pass(report, "trustedRegistry", "CIS-8004 Agent Registry".into());

        // 3. on-chain record
        let view = match self.registry.agent_of(self.trusted_registry, addr.token_id).await {
            Ok(Some(v)) => v,
            Ok(None) => {
                return fail(
                    report,
                    "onChainRecord",
                    RejectCode::RecipientNotEligible,
                    format!("token {} is not registered in the CIS-8004 registry", addr.token_id),
                )
            }
            Err(e) => {
                return fail(report, "onChainRecord", RejectCode::ChainUnavailable, format!("agentOf failed: {e}"))
            }
        };
        report.owner_account = Some(view.owner_account.to_string());
        report.agent_wallet = view.agent_wallet.map(|a| a.to_string());
        report.agent_uri = view.agent_uri.clone();
        report.metadata_hash = view.metadata_hash.map(|h| hex::encode(h.0));
        if view.status != AgentStatus::Active {
            return fail(
                report,
                "onChainRecord",
                RejectCode::BadgeRevoked,
                format!(
                    "agent {} is revoked{}",
                    addr.token_id,
                    view.revocation_reason
                        .as_ref()
                        .map(|r| format!(": {r}"))
                        .unwrap_or_default()
                ),
            );
        }
        pass(report, "onChainRecord", "Active".into());

        // 4. card integrity
        let (Some(uri), Some(expected)) = (view.agent_uri.clone(), view.metadata_hash) else {
            return fail(
                report,
                "cardIntegrity",
                RejectCode::CardHashMismatch,
                "agent has no agent_uri / metadata_hash anchored on chain".into(),
            );
        };
        let bytes = match self.cards.fetch(&uri).await {
            Ok(b) => b,
            Err(e) => {
                return fail(report, "cardIntegrity", RejectCode::CardFetchFailed, format!("GET {uri}: {e}"))
            }
        };
        let got = sha256(&bytes);
        report.card_sha256 = Some(hex::encode(got));
        if got != expected.0 {
            return fail(
                report,
                "cardIntegrity",
                RejectCode::CardHashMismatch,
                format!(
                    "SHA-256(card) {} != on-chain metadata_hash {}",
                    hex::encode(got),
                    hex::encode(expected.0)
                ),
            );
        }
        pass(report, "cardIntegrity", "card bytes match metadata_hash".into());

        // 5. wallet binding
        match (claim.pay_to, view.agent_wallet) {
            (Some(p), Some(w)) if p == w => {
                pass(report, "walletBinding", format!("payTo == agentWallet {w}"));
            }
            (Some(p), w) => {
                return fail(
                    report,
                    "walletBinding",
                    RejectCode::PaytoWalletMismatch,
                    format!(
                        "payTo {p} != agentWallet {}",
                        w.map(|w| w.to_string()).unwrap_or_else(|| "<unset>".into())
                    ),
                )
            }
            (None, _) => pass(report, "walletBinding", "no payTo to bind (lookup only)".into()),
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_address_vectors() {
        // Mainnet registry <10082,0>, token 484 (from the hosted registry docs).
        let a = TokenAddress::parse("Mf22soLh1NuZYFgBK8iSs").unwrap();
        assert_eq!((a.index, a.subindex, a.token_id), (10082, 0, 484));
        assert_eq!(a.encode(), "Mf22soLh1NuZYFgBK8iSs");
        let b = TokenAddress::parse("Mf22tDVkPKjbJDCFK4W73").unwrap();
        assert_eq!((b.index, b.subindex, b.token_id), (10082, 0, 5114));
        let t = TokenAddress {
            index: 12802,
            subindex: 0,
            token_id: 1822,
        };
        assert_eq!(TokenAddress::parse(&t.encode()).unwrap(), t);
        assert!(TokenAddress::parse("Mf22soLh1NuZYFgBK8iSt").is_err(), "checksum");
    }

    struct MapRegistry(HashMap<u64, AgentView>);

    #[async_trait]
    impl AgentRegistry for MapRegistry {
        async fn agent_of(&self, _: ContractAddress, id: u64) -> Result<Option<AgentView>, RegistryError> {
            Ok(self.0.get(&id).cloned())
        }
    }

    fn view(id: u64, uri: &str, card: &[u8], wallet: AccountAddress, status: AgentStatus) -> AgentView {
        AgentView {
            token_id: AgentTokenId(id),
            owner_account: wallet,
            agent_uri: Some(uri.into()),
            metadata_hash: Some(HashSha2256(sha256(card))),
            external_reference: None,
            agent_wallet: Some(wallet),
            status,
            registered_at: Timestamp::from_timestamp_millis(0),
            revoked_at: None,
            revocation_reason: None,
        }
    }

    #[tokio::test]
    async fn five_checks() {
        let reg = ContractAddress::new(12802, 0);
        let wallet_a = AccountAddress([6; 32]);
        let card_a = br#"{"name":"Merchant A"}"#.to_vec();
        let cards = StaticCardFetcher::default();
        cards.insert("https://m/a.json", card_a.clone());
        cards.insert("https://m/tampered.json", br#"{"name":"Merchant A!"}"#.to_vec());
        let registry = MapRegistry(HashMap::from([
            (1822, view(1822, "https://m/a.json", &card_a, wallet_a, AgentStatus::Active)),
            (1825, view(1825, "https://m/tampered.json", &card_a, wallet_a, AgentStatus::Active)),
            (1824, view(1824, "https://m/a.json", &card_a, wallet_a, AgentStatus::Revoked)),
        ]));
        let v = BadgeVerifier {
            trusted_registry: reg,
            registry: Arc::new(registry),
            cards: Arc::new(cards),
        };
        let badge = |id| TokenAddress::new(reg, id).encode();
        let claim = |id: u64, pay_to| BadgeClaim {
            badge: Some(badge(id)),
            merchant_token_id: Some(id),
            pay_to: Some(pay_to),
        };

        let (r, ok) = v.verify(&claim(1822, wallet_a)).await;
        assert!(ok.is_ok() && r.valid && r.checks.len() == 5);

        let code = |res: Result<AgentView, Rejection>| res.unwrap_err().code;
        assert_eq!(code(v.verify(&claim(1825, wallet_a)).await.1), RejectCode::CardHashMismatch);
        assert_eq!(code(v.verify(&claim(1822, AccountAddress([9; 32]))).await.1), RejectCode::PaytoWalletMismatch);
        assert_eq!(code(v.verify(&claim(1824, wallet_a)).await.1), RejectCode::BadgeRevoked);
        assert_eq!(code(v.verify(&claim(9999, wallet_a)).await.1), RejectCode::RecipientNotEligible);
        let foreign = BadgeClaim {
            badge: Some(TokenAddress::new(ContractAddress::new(10082, 0), 1822).encode()),
            merchant_token_id: None,
            pay_to: Some(wallet_a),
        };
        assert_eq!(code(v.verify(&foreign).await.1), RejectCode::UntrustedRegistry);
        let none = BadgeClaim { pay_to: Some(wallet_a), ..Default::default() };
        assert_eq!(code(v.verify(&none).await.1), RejectCode::RecipientNotEligible);
        let mismatch = BadgeClaim { badge: Some(badge(1822)), merchant_token_id: Some(1823), pay_to: Some(wallet_a) };
        assert_eq!(code(v.verify(&mismatch).await.1), RejectCode::MerchantTokenMismatch);
    }

    #[test]
    fn mcp_json_parsing() {
        let v = json!({
            "token_id": "1822",
            "owner_account": "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G",
            "agent_uri": "https://example.com/card.json",
            "metadata_hash": "aa".repeat(32),
            "agent_wallet": "3kBx2h5Y2veb4hZgAJWPrr8RyQESKm5TjzF3ti1QQ4VSYLwK1G",
            "status": "Active",
            "registered_at": "2026-11-30T10:00:00Z"
        });
        let a = agent_view_from_mcp_json(&v).unwrap().unwrap();
        assert_eq!(a.token_id.0, 1822);
        assert_eq!(a.status, AgentStatus::Active);
        assert!(agent_view_from_mcp_json(&Value::Null).unwrap().is_none());
    }
}
