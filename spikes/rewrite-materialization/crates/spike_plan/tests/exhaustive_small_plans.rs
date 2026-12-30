//! The bounded exhaustive check for `INV-WF-SOUND-COMPLETE`.
//!
//! The `proptest` properties sample. This enumerates *every* plan of up to
//! three edits over a four-byte body, with offsets in `0..=4` and the three
//! replacements that make the interesting shapes reachable: delete, replace
//! with one byte, and replace with the original bytes (a no-op).
//!
//! It closes the gap between the Verus model — unbounded in edits and body
//! length, but a model — and the compiled code, within a stated bound. The
//! bound is small because the point is to cover every *combination* of shapes,
//! not every plan.

use std::collections::BTreeSet;

use spike_contract::{
    ByteRange,
    FileEdits,
    SourceMap,
    TextEdit,
    TextEditPlan,
    WorkspaceRelativePath,
};
use spike_plan::{apply_canonical_plan, canonicalize_plan, untouched_bytes_preserved};

/// The body every enumerated plan edits.
const BODY: &str = "abcd";

/// The replacements an enumerated edit may use.
const REPLACEMENTS: [&str; 3] = ["", "x", "\u{0}\u{0}"];

fn path() -> WorkspaceRelativePath {
    WorkspaceRelativePath::new("src/lib.rs")
        .unwrap_or_else(|fault| panic!("the literal path `src/lib.rs` must be valid: {fault}"))
}

fn sources() -> SourceMap {
    let mut map = SourceMap::new();
    map.insert(path(), String::from(BODY));
    map
}

fn declared() -> BTreeSet<WorkspaceRelativePath> { [path()].into_iter().collect() }

/// Enumerate every single edit over [`BODY`].
fn every_edit() -> Vec<TextEdit> {
    let length = BODY.len();
    let mut edits = Vec::new();
    for start in 0..=length {
        for end in start..=length {
            for replacement in REPLACEMENTS {
                // Skip the identity replacement here; it is added explicitly so
                // the enumeration covers it without depending on which
                // replacement happens to equal the body.
                edits.push(TextEdit::new(
                    ByteRange::new(start, end),
                    enumerated_replacement(start, end, replacement),
                ));
            }
        }
    }
    edits
}

/// Resolve a sentinel replacement to the body's own bytes.
///
/// The sentinel is how the enumeration reaches the identity case, where a
/// replacement equals the range it overwrites.
fn enumerated_replacement(start: usize, end: usize, replacement: &str) -> String {
    if replacement == "\u{0}\u{0}" {
        BODY.get(start..end).unwrap_or_default().to_owned()
    } else {
        String::from(replacement)
    }
}

/// Indices for every list of up to `max_len` edits, allowing repeats.
fn lists_of(max_len: usize, count: usize) -> Vec<Vec<usize>> {
    // Extend only the previous layer each round, so the total is exactly
    // `1 + n + n^2 + ... + n^max_len` rather than over-counting repeated
    // extensions of the same prefix.
    let mut all = vec![vec![]];
    let mut layer = vec![vec![]];
    for _ in 0..max_len {
        let mut next = Vec::new();
        for list in &layer {
            for index in 0..count {
                let mut extended = list.clone();
                extended.push(index);
                next.push(extended);
            }
        }
        all.extend(next.iter().cloned());
        layer = next;
    }
    all
}

/// Build a plan from an edit list, honouring `D4`'s no-empty-file-entry rule.
fn plan_of(edits: &[TextEdit]) -> TextEditPlan {
    if edits.is_empty() {
        return TextEditPlan::new(vec![]);
    }
    TextEditPlan::new(vec![FileEdits::new(path(), edits.to_vec())])
}

/// The independent validity oracle, restated rather than reused.
fn is_well_formed(edits: &[TextEdit]) -> bool {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    sorted.iter().all(edit_is_usable) && !any_pair_conflicts(&sorted)
}

/// Return whether one edit's range is usable and it is not a no-op.
fn edit_is_usable(edit: &TextEdit) -> bool {
    let range = edit.range;
    range.start <= range.end
        && range.end <= BODY.len()
        && BODY.is_char_boundary(range.start)
        && BODY.is_char_boundary(range.end)
        && BODY.get(range.start..range.end) != Some(edit.replacement.as_str())
}

/// Return whether any pair of sorted edits shares a start or overlaps.
fn any_pair_conflicts(sorted: &[TextEdit]) -> bool {
    sorted.iter().enumerate().any(|(index, first)| {
        sorted.iter().skip(index.saturating_add(1)).any(|second| {
            first.range.start == second.range.start || first.range.end > second.range.start
        })
    })
}

#[test]
fn every_plan_of_up_to_three_edits_agrees_with_the_oracle() {
    let edits = every_edit();
    let lists = lists_of(3, edits.len());
    let mut accepted = 0usize;
    let mut refused = 0usize;
    for list in &lists {
        let chosen: Vec<TextEdit> = list
            .iter()
            .filter_map(|index| edits.get(*index).cloned())
            .collect();
        let plan = plan_of(&chosen);
        let outcome = canonicalize_plan(&plan, &declared(), &sources());
        let expected = is_well_formed(&chosen);
        assert_eq!(
            outcome.is_ok(),
            expected,
            "plan {chosen:?} must be {} by the oracle and by canonicalization",
            if expected { "accepted" } else { "refused" }
        );
        if outcome.is_ok() {
            accepted = accepted.saturating_add(1);
        } else {
            refused = refused.saturating_add(1);
        }
    }
    assert!(
        accepted > 0,
        "the enumeration must accept at least one plan, or it proves nothing"
    );
    assert!(
        refused > 0,
        "the enumeration must refuse at least one plan, or it proves nothing"
    );
    assert_eq!(
        accepted + refused,
        lists.len(),
        "every enumerated plan must be classified exactly once"
    );
}

/// Apply `edits` end to start with string splicing: the independent oracle for
/// application, matching RFC 0007 §10.2's formulation.
fn apply_end_to_start(edits: &[TextEdit]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut output = String::from(BODY);
    for edit in sorted.iter().rev() {
        output.replace_range(edit.range.start..edit.range.end, &edit.replacement);
    }
    output
}

#[test]
fn every_accepted_plan_applies_and_preserves_untouched_bytes() {
    // The exhaustive bound also closes the gap between the model's
    // `spec_apply` and the compiled forward cursor: for every accepted plan
    // in the enumeration, application must succeed, match the independent
    // end-to-start oracle, and pass the frame check.
    let edits = every_edit();
    let lists = lists_of(3, edits.len());
    let mut checked = 0usize;
    for list in &lists {
        let chosen: Vec<TextEdit> = list
            .iter()
            .filter_map(|index| edits.get(*index).cloned())
            .collect();
        let plan = plan_of(&chosen);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &sources()) else {
            continue;
        };
        let applied =
            apply_canonical_plan(&canonical, &sources()).expect("an accepted plan must apply");
        let rewritten = applied.get(&path()).cloned().unwrap_or_default();
        let expected = apply_end_to_start(&chosen);
        assert_eq!(
            rewritten, expected,
            "plan {chosen:?} must match the end-to-start oracle"
        );
        for file in &canonical.files {
            assert_eq!(
                untouched_bytes_preserved(BODY, &rewritten, file),
                Ok(()),
                "plan {chosen:?} must preserve untouched bytes"
            );
        }
        checked = checked.saturating_add(1);
    }
    assert!(
        checked > 0,
        "at least one accepted plan must be checked, or the application and frame checks are \
         unexercised"
    );
}

#[test]
fn the_no_op_and_identity_cases_are_in_the_enumeration() {
    // A guard on the enumeration itself: it must contain a no-op (a
    // replacement equal to its range) and an insertion, or the bound misses
    // the two shapes `D4` adds to RFC 0007.
    let edits = every_edit();
    assert!(
        edits
            .iter()
            .any(|edit| BODY.get(edit.range.start..edit.range.end)
                == Some(edit.replacement.as_str())),
        "the enumeration must contain a no-op edit"
    );
    assert!(
        edits.iter().any(|edit| edit.range.is_empty()),
        "the enumeration must contain a zero-width edit"
    );
}

#[test]
fn the_enumeration_size_is_recorded() {
    // The bound is part of the evidence: a reviewer must be able to confirm
    // that "up to three edits over four bytes" really is exhaustive rather
    // than a sample that happens to be large.
    let edits = every_edit();
    let lists = lists_of(3, edits.len());
    assert_eq!(
        lists.len(),
        1 + edits.len()
            + edits.len().saturating_mul(edits.len())
            + edits
                .len()
                .saturating_mul(edits.len())
                .saturating_mul(edits.len()),
        "the enumeration must cover every list of length 0, 1, 2, and 3"
    );
    assert!(
        lists.len() > 10_000,
        "the bound must be large enough to be meaningful, got {}",
        lists.len()
    );
}
