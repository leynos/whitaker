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
    check_distinct_files(&plan.files)?;
    for entry in sorted_file_entries(plan) {
        check_declared_entry(entry, declared)?;
    }
    Ok(())
}

/// Check that no file appears twice in `files`.
fn check_distinct_files(files: &[FileEdits]) -> Result<(), PlanViolation> {
    let mut seen: BTreeSet<&WorkspaceRelativePath> = BTreeSet::new();
    for entry in files {
        if !seen.insert(&entry.path) {
            return Err(PlanViolation::DuplicateFile {
                path: entry.path.clone(),
            });
        }
    }
    Ok(())
}

/// Check that one declared, sorted entry names a declared file and edits it.
fn check_declared_entry(
    entry: &FileEdits,
    declared: &BTreeSet<WorkspaceRelativePath>,
) -> Result<(), PlanViolation> {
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
///
/// Violations are reported by canonical index: at index `i` the edit's own
/// range and boundaries are checked, then its pair with edit `i + 1`, then
/// its no-op rule. The fixed order stops a later edit's own fault from
/// masking an earlier pair conflict, or a pair with the next edit from being
/// hidden by a no-op at this index.
fn check_edits(
    path: &WorkspaceRelativePath,
    edits: &[TextEdit],
    source: &str,
) -> Result<(), PlanViolation> {
    for (index, edit) in edits.iter().enumerate() {
        check_range(path, index, edit, source)?;
        if let Some(next) = edits.get(index + 1) {
            check_adjacent(path, index, edit, next)?;
        }
        check_no_op(path, index, edit, source)?;
    }
    Ok(())
}

/// Validate one edit's range and UTF-8 boundaries.
fn check_range(
    path: &WorkspaceRelativePath,
    index: usize,
    edit: &TextEdit,
    source: &str,
) -> Result<(), PlanViolation> {
    edit.range
        .validate_in(source)
        .map_err(|fault| PlanViolation::InvalidRange {
            path: path.clone(),
            index,
            fault,
        })
}

/// Reject an edit whose replacement equals the bytes it replaces.
fn check_no_op(
    path: &WorkspaceRelativePath,
    index: usize,
    edit: &TextEdit,
    source: &str,
) -> Result<(), PlanViolation> {
    let replaced = edit
        .range
        .slice(source)
        .map_err(|fault| PlanViolation::InvalidRange {
            path: path.clone(),
            index,
            fault,
        })?;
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
#[path = "canonical_tests.rs"]
mod tests;
