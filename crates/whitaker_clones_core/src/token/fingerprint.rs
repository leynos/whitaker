//! Shingling, Rabin-Karp rolling hashing, and winnowing helpers.

use super::types::{
    Fingerprint,
    IdentifierSymbol,
    LiteralSymbol,
    NormalizedToken,
    NormalizedTokenKind,
    ShingleSize,
    WinnowWindow,
};
use crate::hashing::{
    FNV_OFFSET_BASIS,
    RABIN_KARP_BASE,
    mix_byte as hash_byte,
    mix_bytes as hash_bytes,
};

/// Builds Rabin-Karp fingerprints for all `k`-sized normalized token windows.
///
/// If fewer than `k` tokens are available, the returned vector is empty.
///
/// # Examples
///
/// ```
/// use std::convert::TryFrom;
///
/// use whitaker_clones_core::{NormProfile, ShingleSize, hash_shingles, normalize};
///
/// let tokens = normalize("fn demo() { 1 + 2 }", NormProfile::T2)?;
/// let fingerprints = hash_shingles(&tokens, ShingleSize::try_from(3)?);
///
/// assert!(!fingerprints.is_empty());
/// # Ok::<(), whitaker_clones_core::TokenPassError>(())
/// ```
#[must_use]
pub fn hash_shingles(tokens: &[NormalizedToken], k: ShingleSize) -> Vec<Fingerprint> {
    let width = k.get();
    if tokens.len() < width {
        return Vec::new();
    }

    let codes = tokens.iter().map(stable_token_code).collect::<Vec<_>>();
    let mut hashes = Vec::with_capacity(tokens.len() - width + 1);
    let window = RollingWindow::new(width);

    let mut rolling = window.initial_hash(&codes);
    hashes.push(window.fingerprint(tokens, 0, rolling));

    for start in 1..=(tokens.len() - width) {
        rolling = window.slide(rolling, &codes, start);
        hashes.push(window.fingerprint(tokens, start, rolling));
    }

    hashes
}

/// The fixed-width window a Rabin-Karp rolling hash moves along.
///
/// Callers guarantee `1 <= width <= tokens.len()` for every method, and that
/// `start + width <= tokens.len()` where a `start` is passed.
struct RollingWindow {
    width: usize,
    highest_power: u64,
}

impl RollingWindow {
    /// Create a window of `width` tokens and precompute its highest power.
    fn new(width: usize) -> Self {
        Self {
            width,
            highest_power: highest_power(width),
        }
    }

    /// Hash of the first `width` token codes.
    fn initial_hash(&self, codes: &[u64]) -> u64 {
        codes.iter().take(self.width).fold(0_u64, |rolling, code| {
            rolling.wrapping_mul(RABIN_KARP_BASE).wrapping_add(*code)
        })
    }

    /// Move the hash from the window at `start - 1` to the one at `start`,
    /// dropping the code that leaves and adding the one that enters.
    #[expect(
        clippy::indexing_slicing,
        reason = "bounds pre-validated by the caller's loop range"
    )]
    const fn slide(&self, rolling: u64, codes: &[u64], start: usize) -> u64 {
        let outgoing = codes[start - 1];
        let incoming = codes[start + self.width - 1];
        rolling
            .wrapping_sub(outgoing.wrapping_mul(self.highest_power))
            .wrapping_mul(RABIN_KARP_BASE)
            .wrapping_add(incoming)
    }

    /// The fingerprint of the window starting at `start`, spanning its bytes.
    #[expect(
        clippy::indexing_slicing,
        reason = "bounds pre-validated by the caller's length check and loop range"
    )]
    const fn fingerprint(
        &self,
        tokens: &[NormalizedToken],
        start: usize,
        hash: u64,
    ) -> Fingerprint {
        Fingerprint::new(
            hash,
            tokens[start].range.start..tokens[start + self.width - 1].range.end,
        )
    }
}

/// Applies deterministic winnowing using the rightmost minimum in each window.
///
/// When the fingerprint count is less than or equal to the window size, the
/// global rightmost minimum is retained once.
///
/// # Examples
///
/// ```
/// use std::convert::TryFrom;
///
/// use whitaker_clones_core::{Fingerprint, WinnowWindow, winnow};
///
/// let fingerprints = vec![
///     Fingerprint::new(7, 0..1),
///     Fingerprint::new(3, 1..2),
///     Fingerprint::new(5, 2..3),
/// ];
///
/// let retained = winnow(&fingerprints, WinnowWindow::try_from(4)?);
/// assert_eq!(retained, vec![Fingerprint::new(3, 1..2)]);
/// # Ok::<(), whitaker_clones_core::TokenPassError>(())
/// ```
#[must_use]
pub fn winnow(fingerprints: &[Fingerprint], window: WinnowWindow) -> Vec<Fingerprint> {
    if fingerprints.is_empty() {
        return Vec::new();
    }

    let width = window.get();
    if fingerprints.len() <= width {
        #[expect(
            clippy::indexing_slicing,
            reason = "bounds checked by the preceding fingerprints.len() <= width comparison"
        )]
        return vec![fingerprints[rightmost_minimum_index(fingerprints)].clone()];
    }

    let mut retained = Vec::new();
    let mut last_index = None;

    for start in 0..=(fingerprints.len() - width) {
        let end = start + width;
        #[expect(
            clippy::indexing_slicing,
            reason = "bounds pre-validated by loop range"
        )]
        let index = start + rightmost_minimum_index(&fingerprints[start..end]);
        if last_index != Some(index) {
            #[expect(
                clippy::indexing_slicing,
                reason = "index derived from valid window slice"
            )]
            retained.push(fingerprints[index].clone());
            last_index = Some(index);
        }
    }

    retained
}

fn highest_power(width: usize) -> u64 {
    let mut power = 1_u64;
    for _ in 1..width {
        power = power.wrapping_mul(RABIN_KARP_BASE);
    }
    power
}

fn stable_token_code(token: &NormalizedToken) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;

    hash = hash_byte(hash, token_kind_tag(token));
    hash_token_kind_bytes(hash, &token.kind)
}

fn hash_token_kind_bytes(hash: u64, kind: &NormalizedTokenKind) -> u64 {
    match kind {
        NormalizedTokenKind::Atom(atom) => hash_bytes(hash, atom.as_bytes()),
        NormalizedTokenKind::Identifier(symbol) | NormalizedTokenKind::Lifetime(symbol) => {
            hash_identifier_symbol_bytes(hash, symbol)
        }
        NormalizedTokenKind::Literal(symbol) => hash_literal_symbol_bytes(hash, symbol),
    }
}

fn hash_identifier_symbol_bytes(hash: u64, symbol: &IdentifierSymbol) -> u64 {
    match symbol {
        IdentifierSymbol::Original(value) => hash_bytes(hash, value.as_bytes()),
        IdentifierSymbol::Canonical(index) => hash_canonical_identifier_bytes(hash, *index),
    }
}

fn hash_literal_symbol_bytes(hash: u64, symbol: &LiteralSymbol) -> u64 {
    match symbol {
        LiteralSymbol::Original(value) => hash_bytes(hash, value.as_bytes()),
        LiteralSymbol::Canonical(value) => hash_bytes(hash, value.as_bytes()),
    }
}

fn hash_canonical_identifier_bytes(mut hash: u64, index: usize) -> u64 {
    hash = hash_bytes(hash, b"<ID_");
    hash = hash_usize_bytes(hash, index);
    hash_byte(hash, b'>')
}

/// Hash a `usize` as its decimal ASCII representation.
fn hash_usize_bytes(hash: u64, value: usize) -> u64 {
    if value == 0 {
        return hash_byte(hash, b'0');
    }

    let (buffer, digits) = decimal_digits(value);
    let start = buffer.len().saturating_sub(digits);
    buffer
        .iter()
        .skip(start)
        .fold(hash, |acc, byte| hash_byte(acc, *byte))
}

/// Write the decimal digits of a non-zero `value` at the end of a buffer.
///
/// Returns the buffer and the digit count.
fn decimal_digits(mut value: usize) -> ([u8; 20], usize) {
    const ASCII_DIGITS: [u8; 10] = *b"0123456789";
    let mut buffer = [0_u8; 20];

    // Write digits least-significant first from the end of the buffer. A
    // 64-bit `usize` has at most 20 decimal digits, so the reverse iterator
    // never runs out before `value` reaches zero.
    let mut digits = 0_usize;
    for slot in buffer.iter_mut().rev() {
        if value == 0 {
            break;
        }
        // `rem_euclid(10)` is always below 10, so the lookup never falls
        // through to the fallback digit.
        *slot = ASCII_DIGITS
            .get(value.rem_euclid(10))
            .copied()
            .unwrap_or(b'0');
        value = value.div_euclid(10);
        digits = digits.saturating_add(1);
    }

    (buffer, digits)
}

/// Return the stable fingerprint tag for a normalized token kind.
const fn token_kind_tag(token: &NormalizedToken) -> u8 {
    match token.kind {
        super::types::NormalizedTokenKind::Atom(_) => b'a',
        super::types::NormalizedTokenKind::Identifier(_) => b'i',
        super::types::NormalizedTokenKind::Lifetime(_) => b'l',
        super::types::NormalizedTokenKind::Literal(_) => b'v',
    }
}

/// Returns the index of the rightmost minimum hash in the window.
///
/// # Panics
///
/// The `window` slice must be non-empty. Calling this function with an empty
/// slice will cause out-of-bounds access.
fn rightmost_minimum_index(window: &[Fingerprint]) -> usize {
    debug_assert!(!window.is_empty(), "window must be non-empty");
    let mut best_index = 0_usize;

    for (index, fingerprint) in window.iter().enumerate().skip(1) {
        #[expect(clippy::indexing_slicing, reason = "best_index always < window.len()")]
        let best = &window[best_index];
        if fingerprint.hash <= best.hash {
            best_index = index;
        }
    }

    best_index
}

#[cfg(test)]
mod tests {
    //! Property checks for the canonical identifier digit encoding.

    use proptest::prelude::*;

    use super::{FNV_OFFSET_BASIS, hash_byte, hash_usize_bytes};

    proptest! {
        /// Check that `usize` hashing matches mixing its decimal ASCII digits.
        #[test]
        fn usize_hashing_matches_decimal_ascii(value in any::<usize>()) {
            let mut reference = FNV_OFFSET_BASIS;
            for byte in value.to_string().as_bytes() {
                reference = hash_byte(reference, *byte);
            }

            prop_assert_eq!(hash_usize_bytes(FNV_OFFSET_BASIS, value), reference);
        }
    }
}
