//! Binary Merkle tree over audit entry hashes, as the SDK's browser verifier
//! (`packages/cordon-sdk/src/merkle.ts`) computes it:
//!
//! * a leaf is the entry's `entryHash`;
//! * `node = SHA-256(left ‖ right)`;
//! * an odd node at the end of a level is carried up unchanged.
//!
//! Proof steps name the *sibling's* position: `"left"` means
//! `node = H(sibling ‖ acc)`, `"right"` means `H(acc ‖ sibling)`.
//!
//! Leaves and nodes share one hash: a verifier also checks that the entry's
//! preimage hashes to `entryHash` (`/api/audit/:seq/proof` returns both).

use crate::hashing::{sha256_parts, Hash32};
use serde::{Deserialize, Serialize};

pub fn leaf_hash(entry_hash: &Hash32) -> Hash32 {
    *entry_hash
}

pub fn node_hash(left: &Hash32, right: &Hash32) -> Hash32 {
    sha256_parts(&[left, right])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofStep {
    pub position: Position,
    #[serde(with = "hex32")]
    pub hash: Hash32,
}

mod hex32 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(h: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(h))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let s = String::deserialize(d)?;
        crate::hashing::parse_hash32(&s).map_err(serde::de::Error::custom)
    }
}

/// Merkle root of the given entry hashes (all-zero for an empty set).
pub fn root(entry_hashes: &[Hash32]) -> Hash32 {
    if entry_hashes.is_empty() {
        return [0u8; 32];
    }
    let mut level: Vec<Hash32> = entry_hashes.iter().map(leaf_hash).collect();
    while level.len() > 1 {
        level = next_level(&level);
    }
    level[0]
}

fn next_level(level: &[Hash32]) -> Vec<Hash32> {
    level
        .chunks(2)
        .map(|c| if c.len() == 2 { node_hash(&c[0], &c[1]) } else { c[0] })
        .collect()
}

/// Inclusion proof for the leaf at `index`.
pub fn proof(entry_hashes: &[Hash32], index: usize) -> Option<Vec<ProofStep>> {
    if index >= entry_hashes.len() {
        return None;
    }
    let mut steps = vec![];
    let mut level: Vec<Hash32> = entry_hashes.iter().map(leaf_hash).collect();
    let mut idx = index;
    while level.len() > 1 {
        let sibling = idx ^ 1;
        if sibling < level.len() {
            steps.push(ProofStep {
                position: if sibling < idx { Position::Left } else { Position::Right },
                hash: level[sibling],
            });
        }
        level = next_level(&level);
        idx /= 2;
    }
    Some(steps)
}

/// Verify an inclusion proof.
pub fn verify(entry_hash: &Hash32, steps: &[ProofStep], expected_root: &Hash32) -> bool {
    let mut acc = leaf_hash(entry_hash);
    for s in steps {
        acc = match s.position {
            Position::Left => node_hash(&s.hash, &acc),
            Position::Right => node_hash(&acc, &s.hash),
        };
    }
    &acc == expected_root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashing::sha256;

    #[test]
    fn proofs_verify_for_all_sizes() {
        for n in 1..=17usize {
            let leaves: Vec<Hash32> = (0..n).map(|i| sha256(&i.to_le_bytes())).collect();
            let r = root(&leaves);
            for i in 0..n {
                let p = proof(&leaves, i).unwrap();
                assert!(verify(&leaves[i], &p, &r), "n={n} i={i}");
                // Tampered leaf fails.
                assert!(!verify(&sha256(b"x"), &p, &r));
            }
        }
    }

    #[test]
    fn small_tree_vector() {
        let a = [1u8; 32];
        let b = [2u8; 32];
        let c = [3u8; 32];
        let expected = node_hash(&node_hash(&leaf_hash(&a), &leaf_hash(&b)), &leaf_hash(&c));
        assert_eq!(root(&[a, b, c]), expected);
        let p = proof(&[a, b, c], 2).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].position, Position::Left);
        let json = serde_json::to_value(&p[0]).unwrap();
        assert_eq!(json["position"], "left");
        assert_eq!(root(&[a]), leaf_hash(&a));
    }

    /// The SDK's `merkleTree` over three leaves (`packages/cordon-sdk/test`).
    #[test]
    fn matches_the_sdk_tree() {
        let a = [1u8; 32];
        let b = [2u8; 32];
        let c = [3u8; 32];
        let ab = sha256(&[a, b].concat());
        assert_eq!(root(&[a, b, c]), sha256(&[ab, c].concat()));
    }
}
