//! Unit tests for the `canonical` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

use rstest::rstest;

use super::*;

fn path(text: &str) -> WorkspaceRelativePath {
    WorkspaceRelativePath::new(text).expect("the test path is valid")
}

/// One file under test: its source text, declared as `src/lib.rs`.
struct Fixture {
    source: &'static str,
}

impl Fixture {
    /// Return the source map holding the fixture's one file.
    fn sources(&self) -> SourceMap {
        let mut map = SourceMap::new();
        map.insert(path("src/lib.rs"), String::from(self.source));
        map
    }

    /// Return the declared path set holding `src/lib.rs`.
    fn declared(&self) -> BTreeSet<WorkspaceRelativePath> {
        [path("src/lib.rs")].into_iter().collect()
    }

    /// Canonicalize `plan` against the fixture's source and declaration.
    fn canonicalize_plan(&self, plan: &TextEditPlan) -> Result<CanonicalPlan, PlanViolation> {
        canonicalize_plan(plan, &self.declared(), &self.sources())
    }

    /// Canonicalize a single-file edit list against the fixture.
    fn canonicalize(&self, edits: Vec<TextEdit>) -> Result<CanonicalPlan, PlanViolation> {
        self.canonicalize_plan(&TextEditPlan::new(vec![FileEdits::new(
            path("src/lib.rs"),
            edits,
        )]))
    }
}

/// One accepted shape: the raw edits, source text, and expected canonical ranges.
#[derive(Clone)]
struct AcceptedCase {
    edits: Vec<TextEdit>,
    source: &'static str,
    ranges: Vec<(usize, usize)>,
}

impl AcceptedCase {
    /// Consume the case and return its expected canonical ranges and result.
    fn run(self) -> (Result<CanonicalPlan, PlanViolation>, Vec<(usize, usize)>) {
        let fixture = Fixture {
            source: self.source,
        };
        (fixture.canonicalize(self.edits), self.ranges)
    }
}

/// One refused shape: the raw edits, source text, and expected diagnostic key.
#[derive(Clone)]
struct RefusedCase {
    edits: Vec<TextEdit>,
    source: &'static str,
    expected_key: &'static str,
}

impl RefusedCase {
    /// Consume the case and return its expected key and result.
    fn run(self) -> (Result<CanonicalPlan, PlanViolation>, &'static str) {
        let fixture = Fixture {
            source: self.source,
        };
        (fixture.canonicalize(self.edits), self.expected_key)
    }
}

#[rstest]
#[case::single_replacement(AcceptedCase {
    edits: vec![TextEdit::new(ByteRange::new(1, 3), "X")],
    source: "abcdef",
    ranges: vec![(1, 3)],
})]
#[case::touching_edits(AcceptedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(0, 2), "X"),
        TextEdit::new(ByteRange::new(2, 4), "Y"),
    ],
    source: "abcdef",
    ranges: vec![(0, 2), (2, 4)],
})]
#[case::zero_width_then_later_replacement(AcceptedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(2, 2), "X"),
        TextEdit::new(ByteRange::new(4, 6), "Y"),
    ],
    source: "abcdef",
    ranges: vec![(2, 2), (4, 6)],
})]
#[case::unsorted_input_becomes_sorted(AcceptedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(4, 6), "Y"),
        TextEdit::new(ByteRange::new(0, 2), "X"),
    ],
    source: "abcdef",
    ranges: vec![(0, 2), (4, 6)],
})]
#[case::whole_file_replacement(AcceptedCase {
    edits: vec![TextEdit::new(ByteRange::new(0, 6), "Z")],
    source: "abcdef",
    ranges: vec![(0, 6)],
})]
fn accepted_shapes(#[case] case: AcceptedCase) {
    let (outcome, ranges) = case.run();
    let plan = outcome.expect("the shape must be accepted");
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
#[case::out_of_bounds(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(0, 7), "X")],
    source: "abcdef",
    expected_key: "spike.plan.range.invalid",
})]
#[case::reversed(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(4, 2), "X")],
    source: "abcdef",
    expected_key: "spike.plan.range.invalid",
})]
#[case::no_op_edit(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(1, 3), "bc")],
    source: "abcdef",
    expected_key: "spike.plan.edit.no_op",
})]
#[case::zero_width_no_op(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(2, 2), "")],
    source: "abcdef",
    expected_key: "spike.plan.edit.no_op",
})]
#[case::shared_start(RefusedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(2, 4), "X"),
        TextEdit::new(ByteRange::new(2, 6), "Y"),
    ],
    source: "abcdef",
    expected_key: "spike.plan.edit.shared_start",
})]
#[case::shared_start_with_zero_width(RefusedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(2, 2), "X"),
        TextEdit::new(ByteRange::new(2, 4), "Y"),
    ],
    source: "abcdef",
    expected_key: "spike.plan.edit.shared_start",
})]
#[case::overlap(RefusedCase {
    edits: vec![
        TextEdit::new(ByteRange::new(0, 4), "X"),
        TextEdit::new(ByteRange::new(2, 6), "Y"),
    ],
    source: "abcdef",
    expected_key: "spike.plan.edit.overlap",
})]
#[case::mid_character_start(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(1, 3), "X")],
    source: "éa",
    expected_key: "spike.plan.range.invalid",
})]
#[case::mid_character_end(RefusedCase {
    edits: vec![TextEdit::new(ByteRange::new(0, 1), "X")],
    source: "éa",
    expected_key: "spike.plan.range.invalid",
})]
fn refused_shapes(#[case] case: RefusedCase) {
    let (outcome, expected_key) = case.run();
    let violation = outcome.expect_err("the shape must be refused");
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
    let fixture = Fixture { source: "abcdef" };
    let plan = TextEditPlan::new(vec![]);
    let canonical = fixture
        .canonicalize_plan(&plan)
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
    let fixture = Fixture { source: "abcdef" };
    let violation = fixture
        .canonicalize_plan(&plan)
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
    let fixture = Fixture { source: "abcdef" };
    let violation = fixture
        .canonicalize_plan(&plan)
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
    let fixture = Fixture { source: "abcdef" };
    let violation = fixture
        .canonicalize_plan(&plan)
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
    let fixture = Fixture { source: "abcdef" };
    let empty = SourceMap::new();
    let violation = canonicalize_plan(&plan, &fixture.declared(), &empty)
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
        let fixture = Fixture { source: "abcdef" };
        let plan = fixture
            .canonicalize(ordered)
            .expect("the shape must be accepted");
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
    let fixture = Fixture { source: "abcdef" };
    let plan = fixture
        .canonicalize(vec![TextEdit::new(
            ByteRange::new(0, 2),
            "a much longer replacement",
        )])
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
    let fixture = Fixture { source: "abcdef" };
    let plan = fixture
        .canonicalize(vec![TextEdit::new(ByteRange::new(0, 1), "X")])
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
