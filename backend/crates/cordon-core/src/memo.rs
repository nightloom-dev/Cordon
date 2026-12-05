//! The CBOR memo inside the PLT `TokenUpdate` transfer (TECH_SPEC §3.4):
//!
//! ```text
//! { 0: 1, 1: mandateId (uint), 2: reqHash (bstr 32), 3: decisionId (bstr 32) }
//! ```
//!
//! On chain the transfer carries it as `CborMemo::Cbor` (CBOR tag 24 around a
//! byte string containing the map above). `memoHex` in the JSON transaction is
//! the hex of the *inner* map bytes.

use crate::cbor::Cbor;
use crate::hashing::Hash32;
use anyhow::{anyhow, bail, ensure};

pub const MEMO_VERSION: u64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CordonMemo {
    pub mandate_id: u64,
    pub req_hash: Hash32,
    pub decision_id: Hash32,
}

impl CordonMemo {
    pub fn new(mandate_id: u64, req_hash: Hash32, decision_id: Hash32) -> Self {
        Self {
            mandate_id,
            req_hash,
            decision_id,
        }
    }

    /// Deterministic CBOR bytes of the memo map.
    pub fn encode(&self) -> Vec<u8> {
        Cbor::int_map([
            (0, Cbor::Uint(MEMO_VERSION)),
            (1, Cbor::Uint(self.mandate_id)),
            (2, Cbor::Bytes(self.req_hash.to_vec())),
            (3, Cbor::Bytes(self.decision_id.to_vec())),
        ])
        .encode()
    }

    pub fn encode_hex(&self) -> String {
        hex::encode(self.encode())
    }

    /// Strict decode: exactly the four keys, canonical encoding, version 1.
    pub fn decode(bytes: &[u8]) -> anyhow::Result<Self> {
        ensure!(bytes.len() <= 256, "memo exceeds 256 bytes");
        let v = Cbor::decode(bytes)?;
        let Cbor::Map(entries) = &v else {
            bail!("memo is not a CBOR map")
        };
        ensure!(entries.len() == 4, "memo must have exactly 4 entries");
        let get = |k: u64| v.get(&Cbor::Uint(k)).ok_or_else(|| anyhow!("memo key {k} missing"));
        let version = get(0)?.as_uint().ok_or_else(|| anyhow!("memo version not uint"))?;
        ensure!(version == MEMO_VERSION, "unsupported memo version {version}");
        let mandate_id = get(1)?.as_uint().ok_or_else(|| anyhow!("mandateId not uint"))?;
        let h = |k: u64| -> anyhow::Result<Hash32> {
            get(k)?
                .as_bytes()
                .ok_or_else(|| anyhow!("memo key {k} not a byte string"))?
                .try_into()
                .map_err(|_| anyhow!("memo key {k} must be 32 bytes"))
        };
        let memo = Self {
            mandate_id,
            req_hash: h(2)?,
            decision_id: h(3)?,
        };
        // Reject non-canonical encodings (e.g. reordered keys): byte-exact.
        ensure!(memo.encode() == bytes, "memo is not canonically encoded");
        Ok(memo)
    }

    pub fn decode_hex(s: &str) -> anyhow::Result<Self> {
        Self::decode(&hex::decode(s.trim())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_vector() {
        let m = CordonMemo::new(1, [0xaa; 32], [0xbb; 32]);
        let enc = m.encode();
        let mut expected = vec![0xa4, 0x00, 0x01, 0x01, 0x01, 0x02, 0x58, 0x20];
        expected.extend([0xaa; 32]);
        expected.extend([0x03, 0x58, 0x20]);
        expected.extend([0xbb; 32]);
        assert_eq!(enc, expected);
        assert_eq!(CordonMemo::decode(&enc).unwrap(), m);
        assert!(enc.len() < 256);
    }

    #[test]
    fn rejects_tampering() {
        let m = CordonMemo::new(1822, [1; 32], [2; 32]);
        let mut enc = m.encode();
        enc[1] = 0x01; // version key -> duplicate/invalid
        assert!(CordonMemo::decode(&enc).is_err());
        let short = Cbor::int_map([(0, Cbor::Uint(1)), (1, Cbor::Uint(1))]).encode();
        assert!(CordonMemo::decode(&short).is_err());
    }
}
