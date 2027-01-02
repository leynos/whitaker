//! The edit-plan model a backend returns.
//!
//! A [`TextEditPlan`] is a backend's *raw* output. Nothing here is sorted,
//! validated, or applied: ADR 0007 makes those harness duties, and the
//! determinism gate compares raw plans byte for byte before the harness
//! canonicalizes anything. Keeping the raw model dumb is what lets that gate
//! observe emission-order nondeterminism at all.
//!
//! Ranges are against the original file, as the Language Server Protocol
//! defines them, so a plan is meaningful only alongside the source it was
//! produced from.

use serde::{Deserialize, Serialize};

use crate::{path::WorkspaceRelativePath, range::ByteRange};

/// One replacement of a byte range with new text.
///
/// ```
/// use spike_contract::{ByteRange, TextEdit};
///
/// let edit = TextEdit::new(ByteRange::new(0, 3), "abc");
/// assert_eq!(edit.replacement, "abc");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextEdit {
    /// The range of the original file the replacement overwrites.
    pub range: ByteRange,
    /// The bytes that replace the range. An empty string deletes it.
    pub replacement: String,
}

impl TextEdit {
    /// Construct an edit replacing `range` with `replacement`.
    #[must_use]
    pub fn new(range: ByteRange, replacement: impl Into<String>) -> Self {
        Self {
            range,
            replacement: replacement.into(),
        }
    }

    /// Construct an edit that deletes `range`.
    #[must_use]
    pub fn deletion(range: ByteRange) -> Self { Self::new(range, "") }
}

/// Every edit a backend proposes for one file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FileEdits {
    /// The file the edits apply to.
    pub path: WorkspaceRelativePath,
    /// The edits, in whatever order the backend emitted them.
    pub edits: Vec<TextEdit>,
}

impl FileEdits {
    /// Construct a file's edit list.
    #[must_use]
    pub const fn new(path: WorkspaceRelativePath, edits: Vec<TextEdit>) -> Self {
        Self { path, edits }
    }
}

/// A backend's complete, unsorted, unvalidated proposal.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextEditPlan {
    /// One entry per edited file, in emission order.
    pub files: Vec<FileEdits>,
}

impl TextEditPlan {
    /// Construct a plan from its file entries.
    #[must_use]
    pub const fn new(files: Vec<FileEdits>) -> Self { Self { files } }

    /// Return the total number of edits across every file.
    #[must_use]
    pub fn edit_count(&self) -> usize { self.files.iter().map(|file| file.edits.len()).sum() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    #[test]
    fn an_empty_plan_has_no_edits() {
        assert_eq!(
            TextEditPlan::default().edit_count(),
            0,
            "a default plan proposes nothing"
        );
    }

    #[test]
    fn the_edit_count_sums_across_files() {
        let plan = TextEditPlan::new(vec![
            FileEdits::new(
                path("src/lib.rs"),
                vec![
                    TextEdit::deletion(ByteRange::new(0, 1)),
                    TextEdit::new(ByteRange::new(2, 3), "x"),
                ],
            ),
            FileEdits::new(
                path("src/alpha.rs"),
                vec![TextEdit::deletion(ByteRange::new(9, 12))],
            ),
        ]);
        assert_eq!(plan.edit_count(), 3, "every file's edits must be counted");
    }

    #[test]
    fn a_deletion_replaces_with_nothing() {
        let edit = TextEdit::deletion(ByteRange::new(4, 8));
        assert!(
            edit.replacement.is_empty(),
            "a deletion must carry an empty replacement, not a missing one"
        );
    }

    #[test]
    fn plans_order_by_files_then_ranges() {
        // `Ord` is what gives the determinism gate a stable comparison key for
        // raw plans that happen to be equal, and what lets tests compare whole
        // plans without field-by-field assertions.
        let first = TextEditPlan::new(vec![FileEdits::new(
            path("a.rs"),
            vec![TextEdit::deletion(ByteRange::new(0, 1))],
        )]);
        let second = TextEditPlan::new(vec![FileEdits::new(
            path("b.rs"),
            vec![TextEdit::deletion(ByteRange::new(0, 1))],
        )]);
        assert!(first < second, "plans must order by path");
    }
}
