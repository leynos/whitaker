//! Sort and validate a raw plan into a canonical plan.
//!
//! Sorting is the harness's duty (ADR 0007 §Shared spike interface), so the
//! backend's emission order is normalized rather than rejected — that is one
//! of the recorded deviations from RFC 0007 §6.2, which requires sorted input.
//! Validation then runs on the sorted list, so a violation always names a
//! position a reviewer can reproduce.
//!
//! Two rules are additions to RFC 0007, chosen so that output never depends on
//! emission order:
//!
//! - two edits that share a start offset conflict, even when one is a zero-width insertion, because
//!   the Language Server Protocol resolves that case by array position and the harness has already
//!   discarded the array order; and
//! - an edit whose replacement equals the bytes it replaces is a no-op and is rejected, because it
//!   is indistinguishable from a backend that failed to find what it meant to change.
//!
//! Canonicalization never merges adjacent edits: two touching edits stay two,
//! so the exact range-set gate compares what the backend actually emitted.

use std::collections::{BTreeMap, BTreeSet};

use spike_contract::{
    digest::Sha256Digest,
    model::SourceMap,
    path::WorkspaceRelativePath,
    plan::{FileEdits, TextEdit, TextEditPlan},
    range::ByteRange,
};

use crate::violation::PlanViolation;

/// One file's edits, sorted and validated.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CanonicalFileEdits {
    /// The file the edits apply to.
    pub path: WorkspaceRelativePath,
    /// The digest of the source the edits were made against.
    pub base_file_sha256: Sha256Digest,
    /// The edits, sorted by `(start, end, replacement)`.
    pub edits: Vec<TextEdit>,
}

impl CanonicalFileEdits {
    /// Return the byte ranges of the edits, in canonical order.
    #[must_use]
    pub fn ranges(&self) -> Vec<ByteRange> { self.edits.iter().map(|edit| edit.range).collect() }
}

/// A plan whose files and edits are sorted and validated.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CanonicalPlan {
    /// The files, sorted by path.
    pub files: Vec<CanonicalFileEdits>,
}

impl CanonicalPlan {
    /// Return the file entry for `path`, if the plan edits it.
    #[must_use]
    pub fn file(&self, path: &WorkspaceRelativePath) -> Option<&CanonicalFileEdits> {
        self.files.iter().find(|file| &file.path == path)
    }

    /// Return the total number of edits across every file.
    #[must_use]
    pub fn edit_count(&self) -> usize { self.files.iter().map(|file| file.edits.len()).sum() }
}

/// Return each edited file's exact byte ranges, in canonical order.
///
/// This is the value the exact range-set gate compares against a fixture
/// manifest, so it deliberately excludes replacements and digests: a backend
/// that produced the right ranges and the wrong text fails a different gate,
/// and a single comparison must not conflate the two.
#[must_use]
pub fn edit_range_set(plan: &CanonicalPlan) -> BTreeMap<WorkspaceRelativePath, Vec<ByteRange>> {
    plan.files
        .iter()
        .map(|file| (file.path.clone(), file.ranges()))
        .collect()
}

/// Sort and validate `plan`, checking its digests against `sources`.
///
/// # Errors
///
/// Returns the first [`PlanViolation`] in canonical order: undeclared and
/// missing files first (they make a file's edits meaningless), then each
/// file's edits from the start.
pub fn canonicalize_plan(
    plan: &TextEditPlan,
    declared: &BTreeSet<WorkspaceRelativePath>,
    sources: &SourceMap,
) -> Result<CanonicalPlan, PlanViolation> {
    check_file_list(plan, declared)?;
    let mut files = Vec::with_capacity(plan.files.len());
    for entry in sorted_file_entries(plan) {
        files.push(canonicalize_file(entry, sources)?);
    }
    Ok(CanonicalPlan { files })
}

/// Canonicalize a plan, naming the source check the pipeline performs.
///
/// The pipeline reads as a sequence of explicit stages, and this is the name
/// for the one that both sorts and digests. It delegates to
/// [`canonicalize_plan`] so the two cannot drift.
///
/// # Errors
///
/// Returns whatever [`canonicalize_plan`] returns.
pub fn canonicalize_plan_against_sources(
    plan: &TextEditPlan,
    declared: &BTreeSet<WorkspaceRelativePath>,
    sources: &SourceMap,
) -> Result<CanonicalPlan, PlanViolation> {
    canonicalize_plan(plan, declared, sources)
}

/// Check that every file is declared, distinct, and non-empty.
fn check_file_list(
    plan: &TextEditPlan,
    declared: &BTreeSet<WorkspaceRelativePath>,
) -> Result<(), PlanViolation> {
    let mut seen: BTreeSet<&WorkspaceRelativePath> = BTreeSet::new();
    for entry in &plan.files {
        if !seen.insert(&entry.path) {
            return Err(PlanViolation::DuplicateFile {
                path: entry.path.clone(),
            });
        }
    }
    for entry in sorted_file_entries(plan) {
        if !declared.contains(&entry.path) {
            return Err(PlanViolation::UndeclaredFile {
                path: entry.path.clone(),
            });
        }
        if entry.edits.is_empty() {
            return Err(PlanViolation::EmptyFileEdits {
                path: entry.path.clone(),
            });
        }
    }
    Ok(())
}

/// Return the plan's file entries sorted by path.
fn sorted_file_entries(plan: &TextEditPlan) -> Vec<&FileEdits> {
    let mut entries: Vec<&FileEdits> = plan.files.iter().collect();
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    entries
}

/// Sort, validate, and digest one file's edits.
fn canonicalize_file(
    entry: &FileEdits,
    sources: &SourceMap,
) -> Result<CanonicalFileEdits, PlanViolation> {
    let Some(source) = sources.get(&entry.path) else {
        return Err(PlanViolation::SourceMissing {
            path: entry.path.clone(),
        });
    };
    let edits = sorted_edits(&entry.edits);
    check_edits(&entry.path, &edits, source)?;
    Ok(CanonicalFileEdits {
        path: entry.path.clone(),
        base_file_sha256: Sha256Digest::of_bytes(source.as_bytes()),
        edits,
    })
}

/// Return `edits` sorted by `(start, end, replacement)`.
fn sorted_edits(edits: &[TextEdit]) -> Vec<TextEdit> {
    let mut sorted = edits.to_vec();
    sorted.sort_by(compare_edits);
    sorted
}

/// Compare two edits by the canonical sort key.
fn compare_edits(left: &TextEdit, right: &TextEdit) -> std::cmp::Ordering {
    left.range
        .start
        .cmp(&right.range.start)
        .then_with(|| left.range.end.cmp(&right.range.end))
        .then_with(|| left.replacement.cmp(&right.replacement))
}

/// Validate a sorted edit list against its source.
///
/// This is the adjacency check the `L-ADJACENT-IMPLIES-PAIRWISE` lemma
/// justifies: starts strictly increase, so checking each adjacent pair is
/// enough to establish pairwise disjointness.
fn check_edits(
    path: &WorkspaceRelativePath,
    edits: &[TextEdit],
    source: &str,
) -> Result<(), PlanViolation> {
    for (index, edit) in edits.iter().enumerate() {
        check_edit(path, index, edit, source)?;
    }
    for (index, pair) in edits.windows(2).enumerate() {
        let (Some(first), Some(second)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        check_adjacent(path, index, first, second)?;
    }
    Ok(())
}

/// Validate one edit's range, boundaries, and non-no-op rule.
fn check_edit(
    path: &WorkspaceRelativePath,
    index: usize,
    edit: &TextEdit,
    source: &str,
) -> Result<(), PlanViolation> {
    let invalid = |fault| PlanViolation::InvalidRange {
        path: path.clone(),
        index,
        fault,
    };
    edit.range.validate_in(source).map_err(invalid)?;
    let replaced = edit.range.slice(source).map_err(invalid)?;
    if replaced == edit.replacement {
        return Err(PlanViolation::NoOpEdit {
            path: path.clone(),
            index,
        });
    }
    Ok(())
}

/// Validate that `first` and `second` neither share a start nor overlap.
fn check_adjacent(
    path: &WorkspaceRelativePath,
    index: usize,
    first: &TextEdit,
    second: &TextEdit,
) -> Result<(), PlanViolation> {
    if first.range.start == second.range.start {
        return Err(PlanViolation::SharedStart {
            path: path.clone(),
            first: index,
            second: index + 1,
            start: first.range.start,
        });
    }
    if first.range.end > second.range.start {
        return Err(PlanViolation::Overlap {
            path: path.clone(),
            first: index,
            second: index + 1,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    fn sources(text: &str) -> SourceMap {
        let mut map = SourceMap::new();
        map.insert(path("src/lib.rs"), String::from(text));
        map
    }

    fn declared(text: &str) -> BTreeSet<WorkspaceRelativePath> {
        [path(text)].into_iter().collect()
    }

    fn plan_of(edits: Vec<TextEdit>) -> TextEditPlan {
        TextEditPlan::new(vec![FileEdits::new(path("src/lib.rs"), edits)])
    }

    fn canonicalize(edits: Vec<TextEdit>, source: &str) -> Result<CanonicalPlan, PlanViolation> {
        canonicalize_plan(&plan_of(edits), &declared("src/lib.rs"), &sources(source))
    }

    #[rstest]
    #[case::empty_plan(vec![], "abcdef", vec![])]
    #[case::single_replacement(
        vec![TextEdit::new(ByteRange::new(1, 3), "X")],
        "abcdef",
        vec![(1, 3)]
    )]
    #[case::touching_edits(
        vec![
            TextEdit::new(ByteRange::new(0, 2), "X"),
            TextEdit::new(ByteRange::new(2, 4), "Y"),
        ],
        "abcdef",
        vec![(0, 2), (2, 4)]
    )]
    #[case::zero_width_then_later_replacement(
        vec![
            TextEdit::new(ByteRange::new(2, 2), "X"),
            TextEdit::new(ByteRange::new(4, 6), "Y"),
        ],
        "abcdef",
        vec![(2, 2), (4, 6)]
    )]
    #[case::unsorted_input_becomes_sorted(
        vec![
            TextEdit::new(ByteRange::new(4, 6), "Y"),
            TextEdit::new(ByteRange::new(0, 2), "X"),
        ],
        "abcdef",
        vec![(0, 2), (4, 6)]
    )]
    #[case::whole_file_replacement(
        vec![TextEdit::new(ByteRange::new(0, 6), "Z")],
        "abcdef",
        vec![(0, 6)]
    )]
    fn accepted_shapes(
        #[case] edits: Vec<TextEdit>,
        #[case] source: &str,
        #[case] ranges: Vec<(usize, usize)>,
    ) {
        let plan = canonicalize(edits, source).expect("the shape must be accepted");
        let expected: Vec<ByteRange> = ranges
            .iter()
            .map(|(start, end)| ByteRange::new(*start, *end))
            .collect();
        assert_eq!(
            plan.files.first().map(CanonicalFileEdits::ranges),
            Some(expected),
            "the canonical ranges must match the declared shapes"
        );
    }

    #[rstest]
    #[case::out_of_bounds(
        vec![TextEdit::new(ByteRange::new(0, 7), "X")],
        "abcdef",
        "spike.plan.range.invalid"
    )]
    #[case::reversed(
        vec![TextEdit::new(ByteRange::new(4, 2), "X")],
        "abcdef",
        "spike.plan.range.invalid"
    )]
    #[case::no_op_edit(
        vec![TextEdit::new(ByteRange::new(1, 3), "bc")],
        "abcdef",
        "spike.plan.edit.no_op"
    )]
    #[case::zero_width_no_op(
        vec![TextEdit::new(ByteRange::new(2, 2), "")],
        "abcdef",
        "spike.plan.edit.no_op"
    )]
    #[case::shared_start(
        vec![
            TextEdit::new(ByteRange::new(2, 4), "X"),
            TextEdit::new(ByteRange::new(2, 6), "Y"),
        ],
        "abcdef",
        "spike.plan.edit.shared_start"
    )]
    #[case::shared_start_with_zero_width(
        vec![
            TextEdit::new(ByteRange::new(2, 2), "X"),
            TextEdit::new(ByteRange::new(2, 4), "Y"),
        ],
        "abcdef",
        "spike.plan.edit.shared_start"
    )]
    #[case::overlap(
        vec![
            TextEdit::new(ByteRange::new(0, 4), "X"),
            TextEdit::new(ByteRange::new(2, 6), "Y"),
        ],
        "abcdef",
        "spike.plan.edit.overlap"
    )]
    #[case::mid_character_start(
        vec![TextEdit::new(ByteRange::new(1, 3), "X")],
        "éa",
        "spike.plan.range.invalid"
    )]
    #[case::mid_character_end(
        vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        "éa",
        "spike.plan.range.invalid"
    )]
    fn refused_shapes(
        #[case] edits: Vec<TextEdit>,
        #[case] source: &str,
        #[case] expected_key: &str,
    ) {
        let violation = canonicalize(edits, source).expect_err("the shape must be refused");
        assert_eq!(
            violation.diagnostic_key(),
            expected_key,
            "the violation must be reported as itself: {violation}"
        );
    }

    #[test]
    fn a_duplicate_file_is_refused() {
        let plan = TextEditPlan::new(vec![
            FileEdits::new(
                path("src/lib.rs"),
                vec![TextEdit::new(ByteRange::new(0, 1), "X")],
            ),
            FileEdits::new(
                path("src/lib.rs"),
                vec![TextEdit::new(ByteRange::new(2, 3), "Y")],
            ),
        ]);
        let violation = canonicalize_plan(&plan, &declared("src/lib.rs"), &sources("abcdef"))
            .expect_err("a repeated file must be refused");
        assert_eq!(
            violation.diagnostic_key(),
            "spike.plan.file.duplicate",
            "a repeated file must name itself"
        );
    }

    #[test]
    fn an_empty_file_entry_is_refused() {
        let plan = TextEditPlan::new(vec![FileEdits::new(path("src/lib.rs"), vec![])]);
        let violation = canonicalize_plan(&plan, &declared("src/lib.rs"), &sources("abcdef"))
            .expect_err("an empty file entry must be refused");
        assert_eq!(
            violation.diagnostic_key(),
            "spike.plan.file.empty_edits",
            "an empty entry must name itself"
        );
    }

    #[test]
    fn an_undeclared_file_is_refused() {
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path("src/other.rs"),
            vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        )]);
        let violation = canonicalize_plan(&plan, &declared("src/lib.rs"), &sources("abcdef"))
            .expect_err("an undeclared file must be refused");
        assert_eq!(
            violation,
            PlanViolation::UndeclaredFile {
                path: path("src/other.rs")
            },
            "the undeclared path must be named"
        );
    }

    #[test]
    fn a_file_without_a_source_is_refused() {
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path("src/lib.rs"),
            vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        )]);
        let empty = SourceMap::new();
        let violation = canonicalize_plan(&plan, &declared("src/lib.rs"), &empty)
            .expect_err("a missing source must be refused");
        assert_eq!(
            violation.diagnostic_key(),
            "spike.plan.file.source_missing",
            "a missing source must name itself"
        );
    }

    #[test]
    fn canonical_order_is_independent_of_input_order() {
        // The same three edits in every emission order must produce one plan.
        let edits = [
            TextEdit::new(ByteRange::new(4, 6), "Y"),
            TextEdit::new(ByteRange::new(0, 2), "X"),
            TextEdit::new(ByteRange::new(2, 4), "Z"),
        ];
        let mut expected: Option<CanonicalPlan> = None;
        for permutation in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let ordered: Vec<TextEdit> = permutation
                .iter()
                .filter_map(|index| edits.get(*index).cloned())
                .collect();
            let plan = canonicalize(ordered, "abcdef").expect("the shape must be accepted");
            match &expected {
                None => expected = Some(plan),
                Some(first) => {
                    assert_eq!(
                        first, &plan,
                        "every permutation must canonicalize identically"
                    );
                }
            }
        }
    }

    #[test]
    fn the_range_set_excludes_replacements() {
        let plan = canonicalize(
            vec![TextEdit::new(
                ByteRange::new(0, 2),
                "a much longer replacement",
            )],
            "abcdef",
        )
        .expect("the shape must be accepted");
        let ranges = edit_range_set(&plan);
        assert_eq!(
            ranges.get(&path("src/lib.rs")),
            Some(&vec![ByteRange::new(0, 2)]),
            "the range set must carry ranges only"
        );
    }

    #[test]
    fn the_digest_records_the_canonicalized_source() {
        let plan = canonicalize(vec![TextEdit::new(ByteRange::new(0, 1), "X")], "abcdef")
            .expect("the shape must be accepted");
        assert_eq!(
            plan.files.first().map(|file| file.base_file_sha256),
            Some(Sha256Digest::of_bytes(b"abcdef")),
            "the recorded digest must be the source's"
        );
    }

    #[test]
    fn the_edit_count_sums_across_files() {
        let mut sources = SourceMap::new();
        sources.insert(path("src/lib.rs"), String::from("abcdef"));
        sources.insert(path("src/alpha.rs"), String::from("uvwxyz"));
        let plan = TextEditPlan::new(vec![
            FileEdits::new(
                path("src/lib.rs"),
                vec![
                    TextEdit::new(ByteRange::new(0, 1), "X"),
                    TextEdit::new(ByteRange::new(2, 3), "Y"),
                ],
            ),
            FileEdits::new(
                path("src/alpha.rs"),
                vec![TextEdit::new(ByteRange::new(0, 1), "Z")],
            ),
        ]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs"), path("src/alpha.rs")]
            .into_iter()
            .collect();
        let canonical = canonicalize_plan(&plan, &declared, &sources).expect("the plan is valid");
        assert_eq!(
            canonical.edit_count(),
            3,
            "the edit count must span every file"
        );
    }
}
