//! Minimal deterministic CBOR (RFC 8949 §4.2) writer and a small strict
//! reader. Used for the payment memo and the P11 `LockConfigV0` encoding,
//! where we must reproduce byte-exact fixtures of `concordium-base@release/p11`
//! (which has no crates.io release yet).

use anyhow::{anyhow, bail, ensure};

/// A CBOR data item (the subset we need).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cbor {
    Uint(u64),
    NegInt(u64), // encodes -1 - n
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    /// Map entries; [`Cbor::encode`] sorts them canonically.
    Map(Vec<(Cbor, Cbor)>),
    Tag(u64, Box<Cbor>),
    Bool(bool),
    Null,
}

impl Cbor {
    pub fn text(s: impl Into<String>) -> Self {
        Cbor::Text(s.into())
    }

    pub fn tag(t: u64, v: Cbor) -> Self {
        Cbor::Tag(t, Box::new(v))
    }

    /// Map with text keys.
    pub fn text_map<I, K>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, Cbor)>,
        K: Into<String>,
    {
        Cbor::Map(
            entries
                .into_iter()
                .map(|(k, v)| (Cbor::Text(k.into()), v))
                .collect(),
        )
    }

    /// Map with unsigned integer keys.
    pub fn int_map<I>(entries: I) -> Self
    where
        I: IntoIterator<Item = (u64, Cbor)>,
    {
        Cbor::Map(entries.into_iter().map(|(k, v)| (Cbor::Uint(k), v)).collect())
    }

    /// Deterministic encoding: shortest-form heads, map keys sorted by the
    /// bytewise order of their encodings (RFC 8949 core deterministic), which
    /// for text keys coincides with the length-first order used by the
    /// Concordium Haskell/Rust encoders.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }

    fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Cbor::Uint(n) => head(out, 0, *n),
            Cbor::NegInt(n) => head(out, 1, *n),
            Cbor::Bytes(b) => {
                head(out, 2, b.len() as u64);
                out.extend_from_slice(b);
            }
            Cbor::Text(s) => {
                head(out, 3, s.len() as u64);
                out.extend_from_slice(s.as_bytes());
            }
            Cbor::Array(items) => {
                head(out, 4, items.len() as u64);
                for i in items {
                    i.encode_into(out);
                }
            }
            Cbor::Map(entries) => {
                let mut encoded: Vec<(Vec<u8>, Vec<u8>)> = entries
                    .iter()
                    .map(|(k, v)| (k.encode(), v.encode()))
                    .collect();
                encoded.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
                head(out, 5, encoded.len() as u64);
                for (k, v) in encoded {
                    out.extend_from_slice(&k);
                    out.extend_from_slice(&v);
                }
            }
            Cbor::Tag(t, v) => {
                head(out, 6, *t);
                v.encode_into(out);
            }
            Cbor::Bool(b) => out.push(if *b { 0xf5 } else { 0xf4 }),
            Cbor::Null => out.push(0xf6),
        }
    }

    /// Strictly decode exactly one item (no trailing bytes, definite lengths
    /// only, shortest-form heads only).
    pub fn decode(bytes: &[u8]) -> anyhow::Result<Cbor> {
        let mut r = Reader { b: bytes, pos: 0 };
        let v = r.item(0)?;
        ensure!(r.pos == bytes.len(), "trailing bytes after CBOR item");
        Ok(v)
    }

    pub fn as_uint(&self) -> Option<u64> {
        match self {
            Cbor::Uint(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Cbor::Bytes(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Cbor::Text(s) => Some(s),
            _ => None,
        }
    }

    /// Look up a map entry by key.
    pub fn get(&self, key: &Cbor) -> Option<&Cbor> {
        match self {
            Cbor::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

fn head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    if n < 24 {
        out.push(m | n as u8);
    } else if n <= u8::MAX as u64 {
        out.push(m | 24);
        out.push(n as u8);
    } else if n <= u16::MAX as u64 {
        out.push(m | 25);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else if n <= u32::MAX as u64 {
        out.push(m | 26);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> anyhow::Result<u8> {
        let v = *self.b.get(self.pos).ok_or_else(|| anyhow!("unexpected end of CBOR"))?;
        self.pos += 1;
        Ok(v)
    }

    fn take(&mut self, n: usize) -> anyhow::Result<&[u8]> {
        ensure!(self.pos + n <= self.b.len(), "unexpected end of CBOR");
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn arg(&mut self, info: u8) -> anyhow::Result<u64> {
        let v = match info {
            0..=23 => return Ok(info as u64),
            24 => {
                let v = self.byte()? as u64;
                ensure!(v >= 24, "non-canonical CBOR integer");
                v
            }
            25 => {
                let v = u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as u64;
                ensure!(v > u8::MAX as u64, "non-canonical CBOR integer");
                v
            }
            26 => {
                let v = u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as u64;
                ensure!(v > u16::MAX as u64, "non-canonical CBOR integer");
                v
            }
            27 => {
                let v = u64::from_be_bytes(self.take(8)?.try_into().unwrap());
                ensure!(v > u32::MAX as u64, "non-canonical CBOR integer");
                v
            }
            _ => bail!("indefinite-length / reserved CBOR items are not accepted"),
        };
        Ok(v)
    }

    fn item(&mut self, depth: usize) -> anyhow::Result<Cbor> {
        ensure!(depth < 32, "CBOR nesting too deep");
        let ib = self.byte()?;
        let major = ib >> 5;
        let info = ib & 0x1f;
        Ok(match major {
            0 => Cbor::Uint(self.arg(info)?),
            1 => Cbor::NegInt(self.arg(info)?),
            2 => {
                let n = self.arg(info)? as usize;
                Cbor::Bytes(self.take(n)?.to_vec())
            }
            3 => {
                let n = self.arg(info)? as usize;
                Cbor::Text(String::from_utf8(self.take(n)?.to_vec())?)
            }
            4 => {
                let n = self.arg(info)? as usize;
                ensure!(n <= 4096, "CBOR array too long");
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    v.push(self.item(depth + 1)?);
                }
                Cbor::Array(v)
            }
            5 => {
                let n = self.arg(info)? as usize;
                ensure!(n <= 4096, "CBOR map too long");
                let mut v = Vec::with_capacity(n);
                for _ in 0..n {
                    let k = self.item(depth + 1)?;
                    let val = self.item(depth + 1)?;
                    ensure!(v.iter().all(|(k2, _)| k2 != &k), "duplicate CBOR map key");
                    v.push((k, val));
                }
                Cbor::Map(v)
            }
            6 => {
                let t = self.arg(info)?;
                Cbor::Tag(t, Box::new(self.item(depth + 1)?))
            }
            7 => match info {
                20 => Cbor::Bool(false),
                21 => Cbor::Bool(true),
                22 => Cbor::Null,
                _ => bail!("unsupported CBOR simple/float value"),
            },
            _ => unreachable!(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_are_shortest_form() {
        assert_eq!(Cbor::Uint(0).encode(), vec![0x00]);
        assert_eq!(Cbor::Uint(23).encode(), vec![0x17]);
        assert_eq!(Cbor::Uint(24).encode(), vec![0x18, 24]);
        assert_eq!(Cbor::Uint(919).encode(), vec![0x19, 0x03, 0x97]);
        assert_eq!(Cbor::Uint(1804806000).encode(), vec![0x1a, 0x6b, 0x93, 0x27, 0x70]);
        assert_eq!(Cbor::tag(40307, Cbor::Null).encode()[..3], [0xd9, 0x9d, 0x73]);
    }

    #[test]
    fn maps_sort_length_first() {
        let m = Cbor::text_map([
            ("recipients", Cbor::Null),
            ("tokens", Cbor::Null),
            ("roles", Cbor::Null),
            ("expiry", Cbor::Null),
        ]);
        let enc = m.encode();
        let dec = Cbor::decode(&enc).unwrap();
        let Cbor::Map(entries) = dec else { panic!() };
        let keys: Vec<_> = entries.iter().map(|(k, _)| k.as_text().unwrap().to_string()).collect();
        assert_eq!(keys, ["roles", "expiry", "tokens", "recipients"]);
    }

    #[test]
    fn strict_decoder() {
        assert!(Cbor::decode(&[0x18, 0x01]).is_err()); // non-canonical
        assert!(Cbor::decode(&[0x00, 0x00]).is_err()); // trailing
        assert!(Cbor::decode(&[0x9f, 0xff]).is_err()); // indefinite
        let v = Cbor::int_map([(0, Cbor::Uint(1)), (1, Cbor::Bytes(vec![1, 2]))]);
        assert_eq!(Cbor::decode(&v.encode()).unwrap(), v);
    }
}
