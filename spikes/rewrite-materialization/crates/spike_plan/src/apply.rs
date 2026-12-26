//! Apply a canonical plan to its sources with a single forward cursor.
//!
//! RFC 0007 §10.2 states application end to start with
//! `String::replace_range`, and that formulation is the oracle the property
//! tests compare against. Production applies forward, because a forward cursor
//! visits the source once and cannot shift an offset it has not yet used. The
//! two shapes must agree for every well-formed plan; that is
//! `L-FORWARD-EQUALS-SPEC` in `verus/rewrite_edit_plan.rs`, and
//! [`crate::apply_canonical_plan`] is written to mirror the model's
//! `forward_apply` step for step.
//!
//! Application refuses a source whose digest differs from the canonical plan's
//! record. That is the last line of defence against reading a file that
//! changed between materialization and application.

use spike_contract::{digest::Sha256Digest, model::SourceMap};

use crate::{
    canonical::{CanonicalFileEdits, CanonicalPlan},
    violation::PlanViolation,
};

/// Apply every edit in `plan` to `sources` and return the rewritten files.
///
/// Files the plan does not edit are returned unchanged, so the result is a
/// complete source map and a diff can compare it with the original.
///
/// # Errors
///
/// Returns [`PlanViolation::SourceChanged`] when a file's digest no longer
/// matches the one recorded at canonicalization.
pub fn apply_canonical_plan(
    plan: &CanonicalPlan,
    sources: &SourceMap,
) -> Result<SourceMap, PlanViolation> {
    let mut applied = sources.clone();
    for file in &plan.files {
        let Some(source) = sources.get(&file.path) else {
            return Err(PlanViolation::SourceMissing {
                path: file.path.clone(),
            });
        };
        check_digest(file, source)?;
        applied.insert(file.path.clone(), apply_file(file, source));
    }
    Ok(applied)
}

/// Check the source's digest against the one the plan recorded.
fn check_digest(file: &CanonicalFileEdits, source: &str) -> Result<(), PlanViolation> {
    if Sha256Digest::of_bytes(source.as_bytes()) == file.base_file_sha256 {
        Ok(())
    } else {
        Err(PlanViolation::SourceChanged {
            path: file.path.clone(),
        })
    }
}

/// Apply one file's canonical edits with a forward cursor.
///
/// The loop is the model's `forward_append`: for each edit, copy the bytes
/// between the cursor and the edit's start, then copy the replacement, then
/// move the cursor to the edit's end. The trailing copy after the loop is the
/// model's `suffix_after_last_edit`.
pub fn apply_file(file: &CanonicalFileEdits, source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0usize;
    for edit in &file.edits {
        append_gap(&mut output, source, cursor, edit.range.start);
        output.push_str(&edit.replacement);
        cursor = edit.range.end;
    }
    append_gap(&mut output, source, cursor, source.len());
    output
}

/// Copy `source[start..end]` into `output`, tolerating a reversed span.
///
/// A canonical plan guarantees `start <= end`, so this never truncates in
/// practice. It is written as a query that cannot panic because application
/// runs on a plan that has already passed validation, and a panic here would
/// be the one failure mode ADR 0007 forbids outright.
fn append_gap(output: &mut String, source: &str, start: usize, end: usize) {
    if let Some(gap) = source.get(start..end) {
        output.push_str(gap);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rstest::rstest;
    use spike_contract::{
        path::WorkspaceRelativePath,
        plan::{FileEdits, TextEdit, TextEditPlan},
        range::ByteRange,
    };

    use super::*;
    use crate::canonical::canonicalize_plan;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    fn source_map(text: &str) -> SourceMap {
        let mut map = SourceMap::new();
        map.insert(path("src/lib.rs"), String::from(text));
        map
    }

    fn apply(edits: Vec<TextEdit>, source: &str) -> Result<String, PlanViolation> {
        let plan = TextEditPlan::new(vec![FileEdits::new(path("src/lib.rs"), edits)]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        let canonical = canonicalize_plan(&plan, &declared, &source_map(source))?;
        let applied = apply_canonical_plan(&canonical, &source_map(source))?;
        Ok(applied
            .get(&path("src/lib.rs"))
            .cloned()
            .unwrap_or_default())
    }

    #[rstest]
    #[case::single_replacement(
        "abcdef",
        vec![TextEdit::new(ByteRange::new(1, 3), "X")],
        "aXdef"
    )]
    #[case::prefix_deletion(
        "abcdef",
        vec![TextEdit::deletion(ByteRange::new(0, 2))],
        "cdef"
    )]
    #[case::suffix_deletion(
        "abcdef",
        vec![TextEdit::deletion(ByteRange::new(4, 6))],
        "abcd"
    )]
    #[case::whole_file_deletion(
        "abcdef",
        vec![TextEdit::deletion(ByteRange::new(0, 6))],
        ""
    )]
    #[case::insertion_at_start(
        "abcdef",
        vec![TextEdit::new(ByteRange::new(0, 0), ">")],
        ">abcdef"
    )]
    #[case::insertion_at_end(
        "abcdef",
        vec![TextEdit::new(ByteRange::new(6, 6), "<")],
        "abcdef<"
    )]
    #[case::touching_edits(
        "abcdef",
        vec![
            TextEdit::new(ByteRange::new(0, 2), "X"),
            TextEdit::new(ByteRange::new(2, 4), "Y"),
        ],
        "XYef"
    )]
    #[case::growing_replacement_across_two_edits(
        "abcdef",
        vec![
            TextEdit::new(ByteRange::new(0, 1), "long"),
            TextEdit::new(ByteRange::new(4, 5), "er"),
        ],
        "longbcderf"
    )]
    fn applies_the_expected_output(
        #[case] source: &str,
        #[case] edits: Vec<TextEdit>,
        #[case] expected: &str,
    ) {
        assert_eq!(
            apply(edits, source),
            Ok(String::from(expected)),
            "the forward cursor must produce the expected text"
        );
    }

    #[test]
    fn an_empty_plan_leaves_the_source_unchanged() {
        let plan = TextEditPlan::new(vec![]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        let canonical =
            canonicalize_plan(&plan, &declared, &source_map("abcdef")).expect("an empty plan");
        let applied = apply_canonical_plan(&canonical, &source_map("abcdef")).expect("application");
        assert_eq!(
            applied.get(&path("src/lib.rs")).map(String::as_str),
            Some("abcdef"),
            "an empty plan must leave the source byte-identical"
        );
    }

    #[test]
    fn a_changed_source_is_refused() {
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path("src/lib.rs"),
            vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        )]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        let canonical = canonicalize_plan(&plan, &declared, &source_map("abcdef"))
            .expect("the plan must be valid");
        let changed = source_map("abcdefg");
        assert_eq!(
            apply_canonical_plan(&canonical, &changed),
            Err(PlanViolation::SourceChanged {
                path: path("src/lib.rs")
            }),
            "a source that changed after canonicalization must be refused"
        );
    }

    #[test]
    fn a_missing_source_is_refused() {
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path("src/lib.rs"),
            vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        )]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        let canonical = canonicalize_plan(&plan, &declared, &source_map("abcdef"))
            .expect("the plan must be valid");
        assert_eq!(
            apply_canonical_plan(&canonical, &SourceMap::new()),
            Err(PlanViolation::SourceMissing {
                path: path("src/lib.rs")
            }),
            "a missing source must be refused"
        );
    }

    #[test]
    fn untouched_files_are_returned_unchanged() {
        let mut sources = source_map("abcdef");
        sources.insert(path("src/other.rs"), String::from("untouched"));
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path("src/lib.rs"),
            vec![TextEdit::new(ByteRange::new(0, 1), "X")],
        )]);
        let declared: BTreeSet<WorkspaceRelativePath> = [path("src/lib.rs")].into_iter().collect();
        let canonical =
            canonicalize_plan(&plan, &declared, &sources).expect("the plan must be valid");
        let applied = apply_canonical_plan(&canonical, &sources).expect("application must succeed");
        assert_eq!(
            applied.get(&path("src/other.rs")).map(String::as_str),
            Some("untouched"),
            "a file the plan does not edit must survive unchanged"
        );
    }
}
