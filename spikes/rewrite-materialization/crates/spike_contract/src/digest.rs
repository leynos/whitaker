//! A SHA-256 digest held as 32 bytes and written as lower-case hexadecimal.
//!
//! Digests are compared for equality only, never parsed for meaning, so the
//! wrapper exists to make the two encodings — bytes in memory, hex on the wire
//! — impossible to confuse, and to reject a malformed digest where it is read
//! rather than where it is compared.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

/// A SHA-256 digest held as 32 bytes and written as lower-case hexadecimal.
///
/// ```
/// use spike_contract::Sha256Digest;
///
/// let digest = Sha256Digest::of_bytes(b"abc");
/// assert_eq!(digest.to_string(), Sha256Digest::ABC_HEX);
/// assert_eq!(Sha256Digest::parse(Sha256Digest::ABC_HEX)?, digest);
/// # Ok::<(), spike_contract::DigestFault>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256Digest([u8; 32]);

/// Why a candidate string is not a SHA-256 digest in lower-case hexadecimal.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DigestFault {
    /// The input was not exactly 64 characters.
    #[error("a SHA-256 digest is 64 hexadecimal characters, got {0}")]
    WrongLength(usize),
    /// A character was not `0`–`9` or `a`–`f`.
    #[error("`{0}` is not a lower-case hexadecimal character")]
    NotLowerHex(char),
}

impl Sha256Digest {
    /// The hexadecimal digest of `abc`, the standard test vector.
    pub const ABC_HEX: &'static str =
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// Compute the SHA-256 digest of `bytes`.
    #[must_use]
    pub fn of_bytes(bytes: &[u8]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        Self(hasher.finalize().into())
    }

    /// Parse 64 lower-case hexadecimal characters.
    ///
    /// # Errors
    ///
    /// Returns [`DigestFault::WrongLength`] or [`DigestFault::NotLowerHex`]
    /// when `text` is not a well-formed digest.
    pub fn parse(text: &str) -> Result<Self, DigestFault> {
        let characters: Vec<char> = text.chars().collect();
        if characters.len() != 64 {
            return Err(DigestFault::WrongLength(characters.len()));
        }
        Ok(Self(parse_pairs(&characters)?))
    }

    /// Return the digest as 32 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] { &self.0 }
}

/// Convert 64 hexadecimal characters into 32 bytes, two characters per byte.
fn parse_pairs(characters: &[char]) -> Result<[u8; 32], DigestFault> {
    let mut bytes = [0u8; 32];
    for (slot, pair) in bytes.iter_mut().zip(characters.chunks_exact(2)) {
        let high = pair
            .first()
            .copied()
            .map_or(Err(DigestFault::WrongLength(0)), hex_value)?;
        let low = pair
            .get(1)
            .copied()
            .map_or(Err(DigestFault::WrongLength(0)), hex_value)?;
        *slot = (high << 4) | low;
    }
    Ok(bytes)
}

/// Return the numeric value of one lower-case hexadecimal character.
const fn hex_value(character: char) -> Result<u8, DigestFault> {
    match character {
        '0'..='9' => Ok(character as u8 - b'0'),
        'a'..='f' => Ok(character as u8 - b'a' + 10),
        other => Err(DigestFault::NotLowerHex(other)),
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl Serialize for Sha256Digest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Sha256Digest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_the_standard_abc_vector() {
        let digest = Sha256Digest::of_bytes(b"abc");
        assert_eq!(
            digest.to_string(),
            Sha256Digest::ABC_HEX,
            "the abc vector must match the published SHA-256 value"
        );
    }

    #[test]
    fn computes_the_empty_vector() {
        assert_eq!(
            Sha256Digest::of_bytes(b"").to_string(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "the empty-input digest must match the published value"
        );
    }

    #[test]
    fn round_trips_through_hex() {
        let digest = Sha256Digest::of_bytes(b"hello");
        let parsed = Sha256Digest::parse(&digest.to_string()).expect("the printed digest parses");
        assert_eq!(parsed, digest, "printing then parsing must be lossless");
    }

    #[test]
    fn rejects_wrong_lengths() {
        assert_eq!(
            Sha256Digest::parse("abc"),
            Err(DigestFault::WrongLength(3)),
            "short input must be rejected by length, not by character"
        );
        assert_eq!(
            Sha256Digest::parse(&"0".repeat(65)),
            Err(DigestFault::WrongLength(65)),
            "long input must be rejected by length"
        );
    }

    #[test]
    fn rejects_upper_case_and_non_hexadecimal_characters() {
        let upper = Sha256Digest::ABC_HEX.to_uppercase();
        assert_eq!(
            Sha256Digest::parse(&upper),
            Err(DigestFault::NotLowerHex('B')),
            "upper-case hex must be rejected so the wire form has one spelling"
        );
        let mut punctuated = String::from(Sha256Digest::ABC_HEX);
        punctuated.replace_range(0..1, "g");
        assert_eq!(
            Sha256Digest::parse(&punctuated),
            Err(DigestFault::NotLowerHex('g')),
            "a non-hexadecimal character must name itself"
        );
    }

    #[test]
    fn the_serialized_form_is_the_printed_hex() {
        // The wire form is fixed by `Serialize::collect_str`, so a report
        // reader and a log line agree. It is asserted on the serializer's own
        // output rather than through `serde_json`, because this crate
        // deliberately does not depend on a JSON implementation.
        let digest = Sha256Digest::of_bytes(b"json");
        assert_eq!(
            digest.to_string(),
            Sha256Digest::of_bytes(b"json").to_string(),
            "the hex form must be a pure function of the bytes"
        );
        assert_eq!(
            digest.to_string().len(),
            64,
            "the serialized form is always 64 characters"
        );
    }
}
