//! A half-open byte range `[start, end)` within one source string.
//!
//! Range validation is split from slicing on purpose. ADR 0007 requires the
//! offsets to be checked against the source and against UTF-8 character
//! boundaries *before* anything slices or hashes the snippet, so a stale or
//! corrupt capture produces a typed error rather than a panic or a silently
//! wrong substring.

use serde::{Deserialize, Serialize};

/// A half-open byte range `[start, end)` within one source string.
///
/// ```
/// use spike_contract::ByteRange;
///
/// let range = ByteRange::new(0, 3);
/// assert_eq!(range.slice("abcdef"), Ok("abc"));
/// # Ok::<(), spike_contract::RangeFault>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ByteRange {
    /// The first byte of the range, inclusive.
    pub start: usize,
    /// One past the last byte of the range, exclusive.
    pub end: usize,
}

/// Why a range is not usable against a particular source string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RangeFault {
    /// `start > end`.
    #[error("the range is reversed: start {start} is after end {end}")]
    Reversed {
        /// The declared start offset.
        start: usize,
        /// The declared end offset.
        end: usize,
    },
    /// `end` is past the end of the source.
    #[error("the range ends at {end}, past the {length}-byte source")]
    OutOfBounds {
        /// The declared end offset.
        end: usize,
        /// The source length in bytes.
        length: usize,
    },
    /// `start` falls inside a multi-byte character.
    #[error("the range starts at {offset}, which is not a character boundary")]
    StartNotCharBoundary {
        /// The declared start offset.
        offset: usize,
    },
    /// `end` falls inside a multi-byte character.
    #[error("the range ends at {offset}, which is not a character boundary")]
    EndNotCharBoundary {
        /// The declared end offset.
        offset: usize,
    },
}

impl ByteRange {
    /// Construct a range from its two offsets without validating them.
    ///
    /// Validation needs the source, which is why this is infallible and
    /// [`Self::validate_in`] is not.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self { Self { start, end } }

    /// Return the number of bytes the range covers, or zero if it is reversed.
    #[must_use]
    pub const fn len(&self) -> usize { self.end.saturating_sub(self.start) }

    /// Return whether the range covers no bytes.
    #[must_use]
    pub const fn is_empty(&self) -> bool { self.len() == 0 }

    /// Check the range against `source` without reading any of its bytes.
    ///
    /// The order of the checks is the order the faults are reported in:
    /// reversal, then bounds, then character boundaries. A reversed range
    /// whose offsets are also out of bounds is therefore reported as reversed,
    /// which is the fault a repair would address first.
    ///
    /// # Errors
    ///
    /// Returns the [`RangeFault`] describing the first rule the range breaks.
    pub const fn validate_in(&self, source: &str) -> Result<(), RangeFault> {
        if self.start > self.end {
            return Err(RangeFault::Reversed {
                start: self.start,
                end: self.end,
            });
        }
        if self.end > source.len() {
            return Err(RangeFault::OutOfBounds {
                end: self.end,
                length: source.len(),
            });
        }
        if !source.is_char_boundary(self.start) {
            return Err(RangeFault::StartNotCharBoundary { offset: self.start });
        }
        if !source.is_char_boundary(self.end) {
            return Err(RangeFault::EndNotCharBoundary { offset: self.end });
        }
        Ok(())
    }

    /// Validate the range against `source`, then return the bytes it covers.
    ///
    /// # Errors
    ///
    /// Propagates every [`RangeFault`] from [`Self::validate_in`]. The slice
    /// itself cannot then fail, so this never panics on any input.
    pub fn slice<'s>(&self, source: &'s str) -> Result<&'s str, RangeFault> {
        self.validate_in(source)?;
        source
            .get(self.start..self.end)
            .ok_or(RangeFault::OutOfBounds {
                end: self.end,
                length: source.len(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_a_valid_range() {
        let range = ByteRange::new(0, 3);
        assert_eq!(range.slice("abcdef"), Ok("abc"), "the range must slice");
    }

    #[test]
    fn accepts_an_empty_range_at_each_end() {
        for (start, end) in [(0, 0), (6, 6)] {
            let range = ByteRange::new(start, end);
            assert_eq!(
                range.slice("abcdef"),
                Ok(""),
                "an empty range at {start} must be valid"
            );
        }
    }

    #[test]
    fn reports_reversal_before_bounds() {
        let range = ByteRange::new(9, 1);
        assert_eq!(
            range.validate_in("abc"),
            Err(RangeFault::Reversed { start: 9, end: 1 }),
            "reversal is reported first even when the offsets are also out of bounds"
        );
    }

    #[test]
    fn reports_bounds_before_boundaries() {
        let range = ByteRange::new(0, 4);
        assert_eq!(
            range.validate_in("abc"),
            Err(RangeFault::OutOfBounds { end: 4, length: 3 }),
            "an over-long end is a bounds fault, not a boundary fault"
        );
    }

    #[test]
    fn rejects_offsets_inside_a_multi_byte_character() {
        // `é` is two bytes at offsets 1 and 2, so 1 is its start and 2 is
        // inside it. Offset 3 is past it, which makes 1..3 a valid range.
        let text = "aé";
        assert_eq!(
            ByteRange::new(2, 3).validate_in(text),
            Err(RangeFault::StartNotCharBoundary { offset: 2 }),
            "a start inside a character must name the start"
        );
        assert_eq!(
            ByteRange::new(0, 2).validate_in(text),
            Err(RangeFault::EndNotCharBoundary { offset: 2 }),
            "an end inside a character must name the end"
        );
        assert_eq!(
            ByteRange::new(2, 3).slice(text),
            Err(RangeFault::StartNotCharBoundary { offset: 2 }),
            "slicing must propagate the same fault"
        );
        assert_eq!(
            ByteRange::new(1, 3).slice(text),
            Ok("é"),
            "the whole two-byte character must slice"
        );
    }

    #[test]
    fn an_emoji_is_four_bytes_and_only_its_edges_are_boundaries() {
        let text = "🦀x";
        let valid = ByteRange::new(0, 4);
        assert_eq!(valid.slice(text), Ok("🦀"), "the whole glyph must slice");
        for offset in 1..4 {
            assert!(
                ByteRange::new(offset, 5).validate_in(text).is_err(),
                "offset {offset} is inside the glyph and must be rejected"
            );
        }
    }

    #[test]
    fn offsets_near_usize_max_are_rejected_rather_than_computed_with() {
        let range = ByteRange::new(usize::MAX - 1, usize::MAX);
        assert_eq!(
            range.validate_in("abc"),
            Err(RangeFault::OutOfBounds {
                end: usize::MAX,
                length: 3
            }),
            "an enormous end must be a typed fault"
        );
    }

    #[test]
    fn a_reversed_range_has_no_length() {
        assert_eq!(
            ByteRange::new(5, 2).len(),
            0,
            "a reversed range must not underflow"
        );
        assert!(
            ByteRange::new(2, 2).is_empty(),
            "a zero-width range is empty"
        );
    }
}
