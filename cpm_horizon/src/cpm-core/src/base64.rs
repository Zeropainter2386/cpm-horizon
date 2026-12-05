//! Standard base64 (RFC 4648, with padding), as the `base64` crate's `STANDARD` engine: the
//! subset cpm-core uses, so the mod needs no registry crates.

/// The engine; `STANDARD.encode(..)` / `STANDARD.decode(..)` as with the `base64` crate.
pub struct Standard;
pub const STANDARD: Standard = Standard;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Why text is not base64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(String);

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Standard {
    pub fn encode(&self, data: impl AsRef<[u8]>) -> String {
        let data = data.as_ref();
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for c in data.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() {
                    out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    /// Strict, as the crate's `STANDARD`: canonical padding, no whitespace, no trailing bits set.
    pub fn decode(&self, text: impl AsRef<[u8]>) -> Result<Vec<u8>, DecodeError> {
        let t = text.as_ref();
        if t.len() % 4 != 0 {
            return Err(DecodeError(format!("invalid length {}", t.len())));
        }
        let mut out = Vec::with_capacity(t.len() / 4 * 3);
        for (ci, c) in t.chunks(4).enumerate() {
            let last = ci + 1 == t.len() / 4;
            let pad = c.iter().rev().take_while(|&&b| b == b'=').count();
            if pad > 2 || (pad > 0 && !last) {
                return Err(DecodeError(format!("invalid padding at {}", ci * 4)));
            }
            let mut n = 0u32;
            for (i, &b) in c[..4 - pad].iter().enumerate() {
                let v = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    _ => return Err(DecodeError(format!("invalid byte {b} at {}", ci * 4 + i))),
                };
                n |= (v as u32) << (18 - 6 * i);
            }
            let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            let keep = 3 - pad;
            if pad > 0 && n & ((1 << (8 * pad)) - 1) != 0 {
                return Err(DecodeError(format!("invalid last symbol at {}", ci * 4 + 3 - pad)));
            }
            out.extend_from_slice(&bytes[..keep]);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for n in 0..20u8 {
            let data: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37)).collect();
            assert_eq!(STANDARD.decode(STANDARD.encode(&data)).unwrap(), data);
        }
        assert_eq!(STANDARD.encode(b"Man"), "TWFu");
        assert_eq!(STANDARD.encode(b"Ma"), "TWE=");
        assert!(STANDARD.decode("TWE").is_err());
    }
}
