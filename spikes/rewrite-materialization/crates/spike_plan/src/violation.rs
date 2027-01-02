//! Every way a raw plan can fail canonicalization.
//!
//! Each variant names the file and the *canonical* indices of the edits
//! involved, so a report can point at a position a reviewer can reproduce by
//! sorting the raw plan the same way. A violation is never a panic: ADR 0007
//! requires unsupported shapes to be reported.

use spike_contract::{WorkspaceRelativePath, range::RangeFault};

/// One reason a plan or an application was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanViolation {
    /// A file appears more than once in the plan.
    #[error("`{path}` appears more than once in the plan")]
    DuplicateFile {
        /// The repeated path.
        path: WorkspaceRelativePath,
    },
    /// A file entry carries no edits.
    #[error("`{path}` has an empty edit list")]
    EmptyFileEdits {
        /// The file with no edits.
        path: WorkspaceRelativePath,
    },
    /// The plan edits a file the intent did not declare.
    #[error("`{path}` is edited but was not declared by the intent")]
    UndeclaredFile {
        /// The undeclared path.
        path: WorkspaceRelativePath,
    },
    /// The source map has no entry for a file the plan edits.
    #[error("`{path}` is edited but has no source")]
    SourceMissing {
        /// The path with no source.
        path: WorkspaceRelativePath,
    },
    /// A range is reversed, out of bounds, or inside a character.
    #[error("edit {index} of `{path}` has an invalid range: {fault}")]
    InvalidRange {
        /// The file the edit is in.
        path: WorkspaceRelativePath,
        /// The edit's index in canonical order.
        index: usize,
        /// Why the range is unusable.
        fault: RangeFault,
    },
    /// An edit's replacement equals the bytes it replaces.
    #[error("edit {index} of `{path}` replaces its range with identical bytes")]
    NoOpEdit {
        /// The file the edit is in.
        path: WorkspaceRelativePath,
        /// The edit's index in canonical order.
        index: usize,
    },
    /// Two edits start at the same offset.
    #[error("edits {first} and {second} of `{path}` share start offset {start}")]
    SharedStart {
        /// The file both edits are in.
        path: WorkspaceRelativePath,
        /// The earlier edit's canonical index.
        first: usize,
        /// The later edit's canonical index.
        second: usize,
        /// The shared start offset.
        start: usize,
    },
    /// Two edits overlap.
    #[error("edits {first} and {second} of `{path}` overlap")]
    Overlap {
        /// The file both edits are in.
        path: WorkspaceRelativePath,
        /// The earlier edit's canonical index.
        first: usize,
        /// The later edit's canonical index.
        second: usize,
    },
    /// A file's digest changed between canonicalization and application.
    #[error("`{path}` changed since the plan was made")]
    SourceChanged {
        /// The file whose digest no longer matches.
        path: WorkspaceRelativePath,
    },
}

impl PlanViolation {
    /// Return a stable diagnostic key for the violation.
    ///
    /// The harness records this rather than the rendered message, so a
    /// reworded error cannot change a report's bytes.
    #[must_use]
    pub const fn diagnostic_key(&self) -> &'static str {
        match self {
            Self::DuplicateFile { .. } => "spike.plan.file.duplicate",
            Self::EmptyFileEdits { .. } => "spike.plan.file.empty_edits",
            Self::UndeclaredFile { .. } => "spike.plan.file.undeclared",
            Self::SourceMissing { .. } => "spike.plan.file.source_missing",
            Self::InvalidRange { .. } => "spike.plan.range.invalid",
            Self::NoOpEdit { .. } => "spike.plan.edit.no_op",
            Self::SharedStart { .. } => "spike.plan.edit.shared_start",
            Self::Overlap { .. } => "spike.plan.edit.overlap",
            Self::SourceChanged { .. } => "spike.plan.file.source_changed",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    fn every_violation() -> Vec<PlanViolation> {
        vec![
            PlanViolation::DuplicateFile {
                path: path("src/lib.rs"),
            },
            PlanViolation::EmptyFileEdits {
                path: path("src/lib.rs"),
            },
            PlanViolation::UndeclaredFile {
                path: path("src/lib.rs"),
            },
            PlanViolation::SourceMissing {
                path: path("src/lib.rs"),
            },
            PlanViolation::InvalidRange {
                path: path("src/lib.rs"),
                index: 0,
                fault: RangeFault::Reversed { start: 4, end: 1 },
            },
            PlanViolation::NoOpEdit {
                path: path("src/lib.rs"),
                index: 1,
            },
            PlanViolation::SharedStart {
                path: path("src/lib.rs"),
                first: 0,
                second: 1,
                start: 4,
            },
            PlanViolation::Overlap {
                path: path("src/lib.rs"),
                first: 0,
                second: 1,
            },
            PlanViolation::SourceChanged {
                path: path("src/lib.rs"),
            },
        ]
    }

    #[test]
    fn every_violation_has_a_distinct_prefixed_key() {
        let keys: Vec<&str> = every_violation()
            .iter()
            .map(PlanViolation::diagnostic_key)
            .collect();
        for key in &keys {
            assert!(
                key.starts_with("spike.plan."),
                "{key} must be namespaced under `spike.plan.`"
            );
        }
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            keys.len(),
            "each violation needs its own key, got {keys:?}"
        );
    }
}
