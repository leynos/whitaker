//! Check that every byte outside the edited ranges survived at its mapped
//! position.
//!
//! ADR 0007 §Validation pipeline step 8 asserts that bytes outside the
//! declared ranges are unchanged. Once the range set matches the manifest,
//! that check cannot fail — which is exactly why it needs its own unit test:
//! a check that can never fail in the pipeline is a check nobody would notice
//! breaking.
//!
//! The mapping is the one `INV-FRAME` states. For a well-formed plan, let
//! `δ_k = Σ_{j<k} (|r_j| - (e_j - s_j))` be the shift before gap `k`. Then
//! every byte `B[p]` in gap `k` (between `e_{k-1}` and `s_k`) appears at output
//! position `p + δ_k`.

use spike_contract::range::ByteRange;

use crate::canonical::CanonicalFileEdits;

/// Why an output does not preserve the bytes outside the edited ranges.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FrameViolation {
    /// A byte outside the edited ranges differs, or has been displaced.
    #[error(
        "byte {offset} of the original is not at expected output offset {expected}, found {}",
        found.as_deref().unwrap_or("nothing (the output ends first)")
    )]
    ByteMoved {
        /// The byte's offset in the original source.
        offset: usize,
        /// Where the mapping says it should be.
        expected: usize,
        /// Where it actually is, when the output is long enough to hold it.
        found: Option<String>,
    },
    /// The output is shorter than the mapping requires for a gap.
    #[error("the output ends before mapped offset {expected}")]
    Truncated {
        /// The first mapped offset the output cannot hold.
        expected: usize,
    },
}

/// Check that every byte outside the edits survived at its mapped position.
///
/// # Errors
///
/// Returns the [`FrameViolation`] for the first byte that does not match.
pub fn untouched_bytes_preserved(
    before: &str,
    after: &str,
    edits: &CanonicalFileEdits,
) -> Result<(), FrameViolation> {
    let after_bytes = after.as_bytes();
    let mut shift: isize = 0;
    let mut cursor = 0usize;
    for edit in &edits.edits {
        check_gap(
            before.as_bytes(),
            after_bytes,
            ByteRange::new(cursor, edit.range.start),
            shift,
        )?;
        shift += displacement(edit);
        cursor = edit.range.end;
    }
    check_gap(
        before.as_bytes(),
        after_bytes,
        ByteRange::new(cursor, before.len()),
        shift,
    )
}

/// Return how much an edit moves the bytes after it.
///
/// The difference is a `isize` because a replacement can be longer or shorter
/// than the range it replaces, and a plan may do both.
const fn displacement(edit: &spike_contract::plan::TextEdit) -> isize {
    let replaced = edit.range.len();
    let inserted = edit.replacement.len();
    // Both lengths are `usize`, and a source cannot approach `isize::MAX`, so
    // the difference is representable. `saturating_sub` documents the bound
    // rather than relying on it silently.
    // `cast_signed` is explicit about the direction: a replacement shorter
    // than its range moves later bytes left, a longer one moves them right.
    inserted.saturating_sub(replaced).cast_signed()
        - replaced.saturating_sub(inserted).cast_signed()
}

/// Check one gap's bytes at their mapped positions.
fn check_gap(
    before: &[u8],
    after: &[u8],
    gap: ByteRange,
    shift: isize,
) -> Result<(), FrameViolation> {
    for offset in gap.start..gap.end {
        let expected = mapped_position(offset, shift);
        let found = after.get(expected).copied();
        if found != before.get(offset).copied() {
            return Err(FrameViolation::ByteMoved {
                offset,
                expected,
                found: found.map(|byte| format!("{byte:#04x}")),
            });
        }
    }
    Ok(())
}

/// Map an original offset to its output offset under `shift`.
///
/// A negative result means the output is too short to hold the byte at all,
/// which is a truncation rather than a moved byte. Mapping it to `usize::MAX`
/// would silently compare against an absent byte, so the caller reports the
/// truncation instead.
const fn mapped_position(offset: usize, shift: isize) -> usize {
    if shift >= 0 {
        offset.saturating_add(shift.unsigned_abs())
    } else {
        offset.saturating_sub(shift.unsigned_abs())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use spike_contract::{
        digest::Sha256Digest,
        model::SourceMap,
        path::WorkspaceRelativePath,
        plan::{FileEdits, TextEdit, TextEditPlan},
    };

    use super::*;
    use crate::canonical::canonicalize_plan;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    fn canonical(source: &str, edits: Vec<TextEdit>) -> CanonicalFileEdits {
        let mut sources = SourceMap::new();
        sources.insert(path("src/lib.rs"), String::from(source));
        let plan = TextEditPlan::new(vec![FileEdits::new(path("src/lib.rs"), edits)]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        canonicalize_plan(&plan, &declared, &sources)
            .expect("the test plan must be valid")
            .files
            .into_iter()
            .next()
            .expect("the test plan edits one file")
    }

    #[test]
    fn the_identity_plan_preserves_every_byte() {
        // A plan with no edits is well formed, so the mapping must be the
        // identity and every byte must match.
        let file = CanonicalFileEdits {
            path: path("src/lib.rs"),
            base_file_sha256: Sha256Digest::of_bytes(b"abcdef"),
            edits: vec![],
        };
        assert_eq!(
            untouched_bytes_preserved("abcdef", "abcdef", &file),
            Ok(()),
            "an unedited file must preserve every byte"
        );
    }

    #[test]
    fn a_deletion_preserves_the_bytes_around_it() {
        let file = canonical("abcdef", vec![TextEdit::deletion(ByteRange::new(2, 4))]);
        assert_eq!(
            untouched_bytes_preserved("abcdef", "abef", &file),
            Ok(()),
            "the bytes outside the deletion must survive"
        );
    }

    #[test]
    fn an_insertion_preserves_the_surrounding_bytes() {
        let file = canonical("abcdef", vec![TextEdit::new(ByteRange::new(2, 2), "XYZ")]);
        assert_eq!(
            untouched_bytes_preserved("abcdef", "abXYZcdef", &file),
            Ok(()),
            "the bytes around an insertion must survive"
        );
    }

    #[test]
    fn two_edits_of_opposite_sign_use_the_running_shift() {
        // A longer replacement followed by a shorter one exercises a positive
        // then a negative displacement.
        let file = canonical(
            "abcdef",
            vec![
                TextEdit::new(ByteRange::new(0, 1), "longer"),
                TextEdit::deletion(ByteRange::new(4, 6)),
            ],
        );
        assert_eq!(
            untouched_bytes_preserved("abcdef", "longerbcd", &file),
            Ok(()),
            "a mixed plan must still preserve the gaps"
        );
    }

    #[test]
    fn a_corrupted_output_is_reported_with_the_first_offset() {
        let file = canonical("abcdef", vec![TextEdit::new(ByteRange::new(1, 3), "X")]);
        // The replacement is one byte shorter than its two-byte range, so
        // original byte 4 (`e`) maps to output byte 3. In `aXdzf` that
        // position holds `z`.
        let violation = untouched_bytes_preserved("abcdef", "aXdzf", &file)
            .expect_err("a corrupted output must be refused");
        assert_eq!(
            violation,
            FrameViolation::ByteMoved {
                offset: 4,
                expected: 3,
                found: Some(String::from("0x7a")),
            },
            "the first differing byte must be named with its offsets"
        );
    }

    #[test]
    fn a_truncated_output_is_reported() {
        let file = canonical("abcdef", vec![TextEdit::new(ByteRange::new(1, 3), "X")]);
        // `aXdef` is the full output; `aXd` ends before original byte 4.
        let violation = untouched_bytes_preserved("abcdef", "aXd", &file)
            .expect_err("a truncated output must be refused");
        assert_eq!(
            violation,
            FrameViolation::ByteMoved {
                offset: 4,
                expected: 3,
                found: None,
            },
            "a byte past the end must report no found byte"
        );
    }

    #[test]
    fn the_shift_is_zero_for_a_same_length_replacement() {
        assert_eq!(
            displacement(&TextEdit::new(ByteRange::new(0, 3), "XYZ")),
            0,
            "a same-length replacement must not move later bytes"
        );
    }

    #[test]
    fn the_shift_is_positive_for_growth_and_negative_for_shrinkage() {
        assert_eq!(
            displacement(&TextEdit::new(ByteRange::new(0, 1), "abc")),
            2,
            "a longer replacement must shift later bytes right"
        );
        assert_eq!(
            displacement(&TextEdit::deletion(ByteRange::new(0, 3))),
            -3,
            "a deletion must shift later bytes left"
        );
    }
}
