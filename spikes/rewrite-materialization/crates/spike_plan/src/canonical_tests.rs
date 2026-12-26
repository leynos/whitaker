//! Unit tests for the `canonical` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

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

fn declared(text: &str) -> BTreeSet<WorkspaceRelativePath> { [path(text)].into_iter().collect() }

fn plan_of(edits: Vec<TextEdit>) -> TextEditPlan {
    TextEditPlan::new(vec![FileEdits::new(path("src/lib.rs"), edits)])
}

fn canonicalize(edits: Vec<TextEdit>, source: &str) -> Result<CanonicalPlan, PlanViolation> {
    canonicalize_plan(&plan_of(edits), &declared("src/lib.rs"), &sources(source))
}

#[rstest]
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
fn refused_shapes(#[case] edits: Vec<TextEdit>, #[case] source: &str, #[case] expected_key: &str) {
    let violation = canonicalize(edits, source).expect_err("the shape must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        expected_key,
        "the violation must be reported as itself: {violation}"
    );
}

#[test]
fn an_empty_plan_with_no_file_entries_is_accepted() {
    // `D4` forbids a file entry with no edits, but a plan that edits
    // nothing at all has no file entries and is well formed.
    let plan = TextEditPlan::new(vec![]);
    let canonical = canonicalize_plan(&plan, &declared("src/lib.rs"), &sources("abcdef"))
        .expect("an empty plan must be accepted");
    assert_eq!(
        canonical.edit_count(),
        0,
        "an empty plan must contribute no edits"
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
