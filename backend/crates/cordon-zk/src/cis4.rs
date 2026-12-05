//! Host-side wire types of the official CIS-4 `credential_registry` contract
//! (`contracts/credential-registry`, unmodified from
//! `concordium-rust-smart-contracts/examples/credential-registry`).
//!
//! Field order and length prefixes mirror the contract exactly; the
//! integration tests run these parameters against the compiled module.

use cordon_core::base::cis4_types::{CredentialInfo, CredentialStatus, CredentialType, SchemaRef};
use cordon_core::base::contracts_common as concordium_std;
use cordon_core::chain::{InvokeOutcome, Ledger, LedgerError};
use cordon_core::errors::{RejectCode, Rejection};
use concordium_std::{
    AccountAddress, ContractAddress, Deserial, OwnedEntrypointName, PublicKeyEd25519, Serial,
    Timestamp,
};
use ed25519_dalek::Signer;

pub use cordon_core::base::cis2_types::MetadataUrl;

/// Revocation reason (`size_length = 1` string, as in the contract).
#[derive(Serial, Deserial, Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    #[concordium(size_length = 1)]
    pub reason: String,
}

/// Contract name (`init_credential_registry`).
pub const CONTRACT_NAME: &str = "credential_registry";
/// Domain separator of revocation signatures (sic, as in the contract).
pub const REVOKE_SIGNATURE_DOMAIN: &[u8] = b"WEB3ID:REVOKE";

/// `ContractError` reject codes of the registry (position-assigned).
pub mod codes {
    pub const PARSE_PARAMS: i32 = -1;
    pub const CREDENTIAL_NOT_FOUND: i32 = -2;
    pub const CREDENTIAL_ALREADY_EXISTS: i32 = -3;
    pub const INCORRECT_STATUS_BEFORE_REVOCATION: i32 = -4;
    pub const KEY_ALREADY_EXISTS: i32 = -6;
    pub const KEY_DOES_NOT_EXIST: i32 = -7;
    pub const NOT_AUTHORIZED: i32 = -8;
    pub const NONCE_MISMATCH: i32 = -9;
    pub const WRONG_CONTRACT: i32 = -10;
    pub const WRONG_ENTRYPOINT: i32 = -11;
    pub const EXPIRED_SIGNATURE: i32 = -12;
    pub const WRONG_SIGNATURE: i32 = -13;
}

/// `init_credential_registry` parameter.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct InitParams {
    pub issuer_metadata: MetadataUrl,
    pub credential_type: CredentialType,
    pub schema: SchemaRef,
    pub issuer_account: Option<AccountAddress>,
    pub issuer_key: PublicKeyEd25519,
    #[concordium(size_length = 1)]
    pub revocation_keys: Vec<PublicKeyEd25519>,
}

/// `registerCredential` parameter.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct RegisterCredentialParam {
    pub credential_info: CredentialInfo,
    #[concordium(size_length = 2)]
    pub auxiliary_data: Vec<u8>,
}

/// `registerRevocationKeys` / `removeRevocationKeys` parameter.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct RegisterPublicKeyParameters {
    #[concordium(size_length = 2)]
    pub keys: Vec<PublicKeyEd25519>,
    #[concordium(size_length = 2)]
    pub auxiliary_data: Vec<u8>,
}

/// `revokeCredentialIssuer` parameter.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct RevokeCredentialIssuerParam {
    pub credential_id: PublicKeyEd25519,
    pub reason: Option<Reason>,
    #[concordium(size_length = 2)]
    pub auxiliary_data: Vec<u8>,
}

/// Metadata of a revocation signature.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct SigningData {
    pub contract_address: ContractAddress,
    pub entry_point: OwnedEntrypointName,
    pub nonce: u64,
    pub timestamp: Timestamp,
}

/// The signed part of `revokeCredentialOther`.
#[derive(Serial, Deserial, Clone, Debug)]
pub struct RevocationDataOther {
    pub credential_id: PublicKeyEd25519,
    pub signing_data: SigningData,
    pub revocation_key: PublicKeyEd25519,
    pub reason: Option<Reason>,
}

impl RevocationDataOther {
    /// The exact bytes the revocation key signs:
    /// `"WEB3ID:REVOKE" ‖ serial(self)`.
    pub fn message(&self) -> Vec<u8> {
        let mut m = REVOKE_SIGNATURE_DOMAIN.to_vec();
        m.extend(concordium_std::to_bytes(self));
        m
    }
}

pub fn metadata_url(url: &str, hash: Option<[u8; 32]>) -> MetadataUrl {
    MetadataUrl::new_unchecked(url.to_string(), hash.map(Into::into))
}

pub fn init_params(
    issuer_metadata_url: &str,
    credential_type: &str,
    schema_url: &str,
    issuer_account: Option<AccountAddress>,
    issuer_key: [u8; 32],
    revocation_keys: Vec<[u8; 32]>,
) -> Vec<u8> {
    concordium_std::to_bytes(&InitParams {
        issuer_metadata: metadata_url(issuer_metadata_url, None),
        credential_type: CredentialType {
            credential_type: credential_type.to_string(),
        },
        schema: SchemaRef {
            schema_ref: metadata_url(schema_url, None),
        },
        issuer_account,
        issuer_key: PublicKeyEd25519(issuer_key),
        revocation_keys: revocation_keys.into_iter().map(PublicKeyEd25519).collect(),
    })
}

pub fn register_credential_param(info: CredentialInfo) -> Vec<u8> {
    concordium_std::to_bytes(&RegisterCredentialParam {
        credential_info: info,
        auxiliary_data: vec![],
    })
}

pub fn register_revocation_keys_param(keys: &[[u8; 32]]) -> Vec<u8> {
    concordium_std::to_bytes(&RegisterPublicKeyParameters {
        keys: keys.iter().copied().map(PublicKeyEd25519).collect(),
        auxiliary_data: vec![],
    })
}

pub fn revoke_issuer_param(holder: [u8; 32], reason: Option<&str>) -> Vec<u8> {
    concordium_std::to_bytes(&RevokeCredentialIssuerParam {
        credential_id: PublicKeyEd25519(holder),
        reason: reason.map(|r| Reason { reason: r.to_string() }),
        auxiliary_data: vec![],
    })
}

/// Build a signed `revokeCredentialOther` parameter
/// (`signature(64) ‖ serial(RevocationDataOther)`).
///
/// `nonce` is the revocation key's current nonce (`revocationKeys` view);
/// `valid_until_ms` bounds the signature's lifetime.
pub fn revoke_other_param(
    registry: ContractAddress,
    holder: [u8; 32],
    revoker: &ed25519_dalek::SigningKey,
    nonce: u64,
    valid_until_ms: u64,
    reason: Option<&str>,
) -> Vec<u8> {
    let data = RevocationDataOther {
        credential_id: PublicKeyEd25519(holder),
        signing_data: SigningData {
            contract_address: registry,
            entry_point: OwnedEntrypointName::new_unchecked("revokeCredentialOther".into()),
            nonce,
            timestamp: Timestamp::from_timestamp_millis(valid_until_ms),
        },
        revocation_key: PublicKeyEd25519(revoker.verifying_key().to_bytes()),
        reason: reason.map(|r| Reason { reason: r.to_string() }),
    };
    let sig = revoker.sign(&data.message());
    let mut out = sig.to_bytes().to_vec();
    out.extend(concordium_std::to_bytes(&data));
    out
}

fn receive(entry: &str) -> String {
    format!("{CONTRACT_NAME}.{entry}")
}

fn status_rejection(code: RejectCode, detail: impl Into<String>) -> Rejection {
    Rejection::new(code, detail)
}

/// `credentialStatus` of a holder key, mapped to Guardian reject codes when
/// it is not `Active`.
pub async fn credential_status(
    ledger: &dyn Ledger,
    registry: ContractAddress,
    holder: [u8; 32],
) -> Result<CredentialStatus, Rejection> {
    let param = concordium_std::to_bytes(&PublicKeyEd25519(holder));
    match ledger.invoke(registry, &receive("credentialStatus"), param, None).await {
        Ok(InvokeOutcome::Success { return_value }) => {
            concordium_std::from_bytes::<CredentialStatus>(&return_value).map_err(|_| {
                status_rejection(RejectCode::InternalError, "cannot parse credentialStatus")
            })
        }
        Ok(InvokeOutcome::Reject { code, reason }) => {
            if code == codes::CREDENTIAL_NOT_FOUND {
                Err(status_rejection(
                    RejectCode::CredentialNotFound,
                    format!("no CIS-4 credential for holder {}", hex::encode(holder)),
                ))
            } else {
                Err(status_rejection(
                    RejectCode::ChainUnavailable,
                    format!("credentialStatus rejected ({code}): {reason}"),
                ))
            }
        }
        Err(LedgerError::Unavailable(e)) => Err(status_rejection(RejectCode::ChainUnavailable, e)),
        Err(e) => Err(status_rejection(RejectCode::ChainUnavailable, e.to_string())),
    }
}

/// Require `Active`; map other statuses to `CREDENTIAL_REVOKED` /
/// `CREDENTIAL_EXPIRED`.
pub fn require_active(status: CredentialStatus) -> Result<(), Rejection> {
    match status {
        CredentialStatus::Active => Ok(()),
        CredentialStatus::Revoked => Err(Rejection::new(
            RejectCode::CredentialRevoked,
            "CIS-4 credential is revoked",
        )),
        CredentialStatus::Expired => Err(Rejection::new(
            RejectCode::CredentialExpired,
            "CIS-4 credential has expired",
        )),
        CredentialStatus::NotActivated => Err(Rejection::new(
            RejectCode::CredentialExpired,
            "CIS-4 credential is not yet valid",
        )),
    }
}

pub fn status_str(s: CredentialStatus) -> &'static str {
    match s {
        CredentialStatus::Active => "Active",
        CredentialStatus::Revoked => "Revoked",
        CredentialStatus::Expired => "Expired",
        CredentialStatus::NotActivated => "NotActivated",
    }
}

/// The issuer's public key (`issuer` view).
pub async fn issuer_key(ledger: &dyn Ledger, registry: ContractAddress) -> anyhow::Result<[u8; 32]> {
    match ledger.invoke(registry, &receive("issuer"), vec![], None).await? {
        InvokeOutcome::Success { return_value } => {
            Ok(concordium_std::from_bytes::<PublicKeyEd25519>(&return_value)
                .map_err(|_| anyhow::anyhow!("cannot parse issuer key"))?
                .0)
        }
        InvokeOutcome::Reject { code, reason } => anyhow::bail!("issuer view rejected ({code}): {reason}"),
    }
}

/// Current nonce of a revocation key (`revocationKeys` view).
pub async fn revocation_key_nonce(
    ledger: &dyn Ledger,
    registry: ContractAddress,
    key: [u8; 32],
) -> anyhow::Result<Option<u64>> {
    match ledger.invoke(registry, &receive("revocationKeys"), vec![], None).await? {
        InvokeOutcome::Success { return_value } => {
            let keys: Vec<(PublicKeyEd25519, u64)> = concordium_std::from_bytes(&return_value)
                .map_err(|_| anyhow::anyhow!("cannot parse revocationKeys"))?;
            Ok(keys.into_iter().find(|(k, _)| k.0 == key).map(|(_, n)| n))
        }
        InvokeOutcome::Reject { code, reason } => {
            anyhow::bail!("revocationKeys view rejected ({code}): {reason}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revoke_other_layout() {
        let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let p = revoke_other_param(ContractAddress::new(5, 0), [1; 32], &key, 3, 1_000, None);
        // sig 64 ‖ holder 32 ‖ contract 16 ‖ entrypoint (u16 + 21) ‖ nonce 8 ‖ ts 8 ‖ key 32 ‖ None 1
        assert_eq!(p.len(), 64 + 32 + 16 + 2 + 21 + 8 + 8 + 32 + 1);
        let data: RevocationDataOther = concordium_std::from_bytes(&p[64..]).unwrap();
        let sig = ed25519_dalek::Signature::from_slice(&p[..64]).unwrap();
        use ed25519_dalek::Verifier;
        key.verifying_key().verify(&data.message(), &sig).unwrap();
    }
}
