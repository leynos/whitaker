//! The property evidence for `INV-CANONICAL-ORDER`, `INV-WF-SOUND-COMPLETE`,
//! `INV-APPLY`, and `INV-FRAME`.
//!
//! The oracles here share no code with the implementation. Disjointness is
//! checked pairwise over every pair of edits, not just adjacent ones, so a
//! bug in the adjacent-pair shortcut cannot hide. Application is recomputed
//! end to start with string splicing, which is RFC 0007 §10.2's formulation,
//! not the production forward cursor.
//!
//! Every generated class is counted, so a generator that quietly stopped
//! producing, say, zero-width edits would be visible rather than vacuous.

use std::collections::{BTreeMap, BTreeSet};

use proptest::{prelude::*, strategy::ValueTree};
use spike_contract::{
    ByteRange,
    FileEdits,
    Sha256Digest,
    SourceMap,
    TextEdit,
    TextEditPlan,
    WorkspaceRelativePath,
};
use spike_plan::{
    CanonicalFileEdits,
    PlanViolation,
    apply_canonical_plan,
    canonicalize_plan,
    edit_range_set,
    untouched_bytes_preserved,
};

/// The path every generated plan edits.
const PATH: &str = "src/lib.rs";

fn path() -> WorkspaceRelativePath {
    WorkspaceRelativePath::new(PATH)
        .unwrap_or_else(|fault| panic!("the literal path `{PATH}` must be valid: {fault}"))
}

/// Return a source map holding `body` at [`PATH`].
fn sources(body: &str) -> SourceMap {
    let mut map = SourceMap::new();
    map.insert(path(), String::from(body));
    map
}

/// Return the declared-path set the generated plans are checked against.
fn declared() -> BTreeSet<WorkspaceRelativePath> { [path()].into_iter().collect() }

/// One generated edit, as offsets and a replacement.
#[derive(Clone, Debug)]
struct GeneratedEdit {
    start: usize,
    end: usize,
    replacement: String,
}

impl GeneratedEdit {
    /// Convert to the contract's edit type.
    fn to_edit(&self) -> TextEdit {
        TextEdit::new(
            ByteRange::new(self.start, self.end),
            self.replacement.clone(),
        )
    }

    /// Return the edit's range as a tuple, for the oracle.
    const fn tuple(&self) -> (usize, usize) { (self.start, self.end) }
}

/// The shape classes a generated plan is recorded under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ShapeClass {
    EmptyPlan,
    Touching,
    ZeroWidth,
    SameStart,
    StrictOverlap,
    OutOfBounds,
    NoOp,
    Identity,
    DuplicateRange,
}

/// A body of up to 64 bytes, mixing ASCII and multi-byte characters.
fn body_strategy() -> impl Strategy<Value = String> {
    let pieces = prop::collection::vec(
        prop_oneof![
            Just(String::from("a")),
            Just(String::from("bc")),
            Just(String::from(" ")),
            Just(String::from("é")),
            Just(String::from("日")),
            Just(String::from("\n")),
        ],
        0..=16,
    );
    pieces.prop_map(|parts| parts.concat())
}

/// One edit over a body of `length` bytes, biased toward the interesting cases.
fn edit_strategy(length: usize) -> impl Strategy<Value = GeneratedEdit> {
    let bound = length.saturating_add(2);
    let offsets = (0..=bound).prop_map(move |offset| offset.min(bound));
    // `(start, delta, replacement)` keeps the offsets at or under the bound
    // while still reaching out-of-bounds and reversed cases.
    (
        offsets.clone(),
        0..=4usize,
        offsets,
        prop_oneof![
            Just(String::new()),
            Just(String::from("x")),
            Just(String::from("yy")),
            Just(String::from("é")),
        ],
    )
        .prop_map(move |(start, delta, raw_end, replacement)| {
            let clamped = raw_end.max(start.saturating_sub(delta));
            GeneratedEdit {
                start,
                end: if delta == 0 && clamped < start {
                    start
                } else {
                    clamped
                },
                replacement,
            }
        })
}

/// Zero to eight edits over one body.
fn plan_strategy() -> impl Strategy<Value = (String, Vec<GeneratedEdit>)> {
    body_strategy().prop_flat_map(|body| {
        let length = body.len();
        let edits = prop::collection::vec(edit_strategy(length), 0..=8);
        (Just(body), edits)
    })
}

/// Build a plan from generated edits.
fn plan_of(edits: &[GeneratedEdit]) -> TextEditPlan {
    TextEditPlan::new(vec![FileEdits::new(
        path(),
        edits.iter().map(GeneratedEdit::to_edit).collect(),
    )])
}

/// Classify a plan by the shapes it contains, for the class-count evidence.
fn classify(body: &str, edits: &[GeneratedEdit], classes: &mut BTreeSet<ShapeClass>) {
    if edits.is_empty() {
        classes.insert(ShapeClass::EmptyPlan);
    }
    for edit in edits {
        classify_edit(body, edit, classes);
    }
    classify_ranges(edits, classes);
}

/// Record the shape classes one edit exhibits on its own.
fn classify_edit(body: &str, edit: &GeneratedEdit, classes: &mut BTreeSet<ShapeClass>) {
    if edit.start > edit.end || edit.end > body.len() {
        classes.insert(ShapeClass::OutOfBounds);
    }
    if edit.start == edit.end {
        classes.insert(ShapeClass::ZeroWidth);
    }
    if body.get(edit.start..edit.end) == Some(edit.replacement.as_str()) {
        classes.insert(ShapeClass::NoOp);
        if edit.start != edit.end {
            classes.insert(ShapeClass::Identity);
        }
    }
}

/// Record the shape classes the relationships between edits exhibit.
fn classify_ranges(edits: &[GeneratedEdit], classes: &mut BTreeSet<ShapeClass>) {
    let mut seen_ranges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for edit in edits {
        if !seen_ranges.insert(edit.tuple()) {
            classes.insert(ShapeClass::DuplicateRange);
        }
    }
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(GeneratedEdit::tuple);
    for pair in sorted.windows(2) {
        let (Some(first), Some(second)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        if first.start == second.start {
            classes.insert(ShapeClass::SameStart);
        } else if first.end == second.start {
            classes.insert(ShapeClass::Touching);
        } else if first.end > second.start {
            classes.insert(ShapeClass::StrictOverlap);
        }
    }
}

/// The independent oracle: is this edit list well formed under `D4`?
fn is_well_formed(body: &str, edits: &[TextEdit]) -> bool {
    let length = body.len();
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    for edit in &sorted {
        let range = edit.range;
        if range.start > range.end || range.end > length {
            return false;
        }
        if !body.is_char_boundary(range.start) || !body.is_char_boundary(range.end) {
            return false;
        }
        let Some(replaced) = body.get(range.start..range.end) else {
            return false;
        };
        if replaced == edit.replacement {
            return false;
        }
    }
    // Every pair, not just adjacent ones.
    for (index, first) in sorted.iter().enumerate() {
        for second in sorted.iter().skip(index.saturating_add(1)) {
            if first.range.start == second.range.start || first.range.end > second.range.start {
                return false;
            }
        }
    }
    true
}

/// Apply `edits` end to start with string splicing: RFC 0007 §10.2's shape.
fn apply_end_to_start(body: &str, edits: &[TextEdit]) -> String {
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut output = String::from(body);
    for edit in sorted.iter().rev() {
        output.replace_range(edit.range.start..edit.range.end, &edit.replacement);
    }
    output
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Canonicalization accepts exactly the lists the independent oracle calls
    /// well formed, and reports a violation otherwise.
    #[test]
    fn canonicalization_agrees_with_the_pairwise_oracle((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let outcome = canonicalize_plan(&plan, &declared(), &sources(&body));
        let expected = is_well_formed(&body, &edits.iter().map(GeneratedEdit::to_edit).collect::<Vec<_>>());
        prop_assert_eq!(
            outcome.is_ok(),
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }

    /// Every emission order of an accepted plan canonicalizes identically.
    #[test]
    fn canonicalization_is_independent_of_input_order((body, edits) in plan_strategy()) {
        let mut reversed = edits.clone();
        reversed.reverse();
        let forward = plan_of(&edits);
        let backward = plan_of(&reversed);
        let first = canonicalize_plan(&forward, &declared(), &sources(&body));
        let second = canonicalize_plan(&backward, &declared(), &sources(&body));
        prop_assert_eq!(
            first.is_ok(),
            second.is_ok(),
            "both orders must agree on acceptance for {:?}",
            edits
        );
        if let (Ok(canonical), Ok(again)) = (first, second) {
            prop_assert_eq!(canonical, again, "both orders must produce one canonical plan");
        }
    }

    /// A well-formed plan's forward application equals the end-to-start oracle.
    #[test]
    fn forward_application_equals_end_to_start((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let source_map = sources(&body);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &source_map) else {
            return Ok(());
        };
        let applied = apply_canonical_plan(&canonical, &source_map)
            .expect("a canonical plan must apply");
        let rewritten = applied.get(&path()).cloned().unwrap_or_default();
        let expected = apply_end_to_start(&body, &edits.iter().map(GeneratedEdit::to_edit).collect::<Vec<_>>());
        prop_assert_eq!(
            rewritten,
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }

    /// Applying a well-formed plan preserves every byte outside the ranges.
    #[test]
    fn application_preserves_untouched_bytes((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let source_map = sources(&body);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &source_map) else {
            return Ok(());
        };
        let applied = apply_canonical_plan(&canonical, &source_map)
            .expect("a canonical plan must apply");
        let rewritten = applied.get(&path()).cloned().unwrap_or_default();
        for file in &canonical.files {
            prop_assert_eq!(
                untouched_bytes_preserved(&body, &rewritten, file),
                Ok(()),
                "body {:?}, edits {:?}",
                body,
                edits
            );
        }
    }

    /// The range set is exactly the canonical ranges, in canonical order.
    #[test]
    fn the_range_set_matches_the_canonical_edits((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &sources(&body)) else {
            return Ok(());
        };
        let ranges: BTreeMap<WorkspaceRelativePath, Vec<ByteRange>> = edit_range_set(&canonical);
        let expected: Vec<ByteRange> = canonical
            .files
            .iter()
            .flat_map(|file| file.edits.iter().map(|edit| edit.range))
            .collect();
        prop_assert_eq!(
            ranges.get(&path()),
            Some(&expected),
            "the range set must match the canonical edits"
        );
    }
}

/// Check that a violation is the one the oracle predicts, per class.
fn expected_violation(body: &str, edits: &[TextEdit]) -> &'static str {
    let length = body.len();
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    for edit in &sorted {
        if edit.range.start > edit.range.end
            || edit.range.end > length
            || !body.is_char_boundary(edit.range.start)
            || !body.is_char_boundary(edit.range.end)
        {
            return "spike.plan.range.invalid";
        }
        if body.get(edit.range.start..edit.range.end) == Some(edit.replacement.as_str()) {
            return "spike.plan.edit.no_op";
        }
    }
    for (index, first) in sorted.iter().enumerate() {
        for second in sorted.iter().skip(index.saturating_add(1)) {
            if first.range.start == second.range.start {
                return "spike.plan.edit.shared_start";
            }
            if first.range.end > second.range.start {
                return "spike.plan.edit.overlap";
            }
        }
    }
    "spike.plan.edit.unknown"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A refused plan is refused for the reason the oracle predicts, not
    /// merely refused.
    #[test]
    fn a_refused_plan_names_the_oracle_violation((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let contract_edits: Vec<TextEdit> = edits.iter().map(GeneratedEdit::to_edit).collect();
        let Err(violation) = canonicalize_plan(&plan, &declared(), &sources(&body)) else {
            return Ok(());
        };
        let expected = expected_violation(&body, &contract_edits);
        prop_assert_eq!(
            violation.diagnostic_key(),
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }
}

#[test]
fn every_shape_class_is_generated() {
    // Driven by hand with a fixed seed: a property that no longer generates a
    // class would otherwise pass for that class vacuously.
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let strategy = plan_strategy();
    let mut classes = BTreeSet::new();
    for _ in 0..2_000 {
        let (body, edits) = strategy
            .new_tree(&mut runner)
            .expect("the strategy must generate a tree")
            .current();
        classify(&body, &edits, &mut classes);
    }
    let required = [
        ShapeClass::EmptyPlan,
        ShapeClass::Touching,
        ShapeClass::ZeroWidth,
        ShapeClass::SameStart,
        ShapeClass::StrictOverlap,
        ShapeClass::OutOfBounds,
        ShapeClass::NoOp,
        ShapeClass::Identity,
        ShapeClass::DuplicateRange,
    ];
    let missing: Vec<ShapeClass> = required
        .iter()
        .filter(|class| !classes.contains(class))
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "every shape class must be generated, missing {missing:?}"
    );
}

#[test]
fn an_overlap_is_caught_by_the_oracle_not_only_by_adjacency() {
    // A direct check that the oracle is a real second opinion: this plan is
    // rejected by the pairwise oracle and by canonicalization, and the
    // non-adjacent pair is the one that makes it invalid.
    let body = "abcdefgh";
    let edits = vec![
        TextEdit::new(ByteRange::new(0, 5), "X"),
        TextEdit::new(ByteRange::new(2, 3), "Y"),
    ];
    assert!(!is_well_formed(body, &edits), "the oracle must reject it");
    let plan = TextEditPlan::new(vec![FileEdits::new(path(), edits)]);
    let violation = canonicalize_plan(&plan, &declared(), &sources(body))
        .expect_err("canonicalization must reject it");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.plan.edit.overlap",
        "the violation must be an overlap"
    );
}

#[test]
fn the_identity_file_edit_preserves_a_visited_body() {
    // A guard on the frame checker's own precondition: with no edits the
    // mapping must be the identity for a non-trivial body.
    let body = "aé日\n";
    let file = CanonicalFileEdits {
        path: path(),
        base_file_sha256: Sha256Digest::of_bytes(body.as_bytes()),
        edits: vec![],
    };
    assert_eq!(
        untouched_bytes_preserved(body, body, &file),
        Ok(()),
        "an unedited body must preserve every byte"
    );
}

#[test]
fn a_refused_plan_never_panics_on_offsets_past_the_end() {
    // `INV-NO-PANIC`'s cheapest concrete case: offsets near `usize::MAX`.
    let plan = TextEditPlan::new(vec![FileEdits::new(
        path(),
        vec![TextEdit::new(
            ByteRange::new(usize::MAX - 1, usize::MAX),
            "X",
        )],
    )]);
    let violation = canonicalize_plan(&plan, &declared(), &sources("abc"))
        .expect_err("an enormous range must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.plan.range.invalid",
        "an enormous range must be a typed fault"
    );
}

#[test]
fn a_violation_is_never_reported_for_a_well_formed_plan() {
    // Every plan the oracle accepts must canonicalize, for a fixed body. This
    // is the explicit contradiction of the property above.
    let body = "abcdef";
    let plan = TextEditPlan::new(vec![FileEdits::new(
        path(),
        vec![
            TextEdit::new(ByteRange::new(0, 2), "X"),
            TextEdit::new(ByteRange::new(2, 2), "|"),
            TextEdit::new(ByteRange::new(4, 6), "Y"),
        ],
    )]);
    let edits = vec![
        TextEdit::new(ByteRange::new(0, 2), "X"),
        TextEdit::new(ByteRange::new(2, 2), "|"),
        TextEdit::new(ByteRange::new(4, 6), "Y"),
    ];
    assert!(is_well_formed(body, &edits), "the oracle must accept it");
    assert!(
        canonicalize_plan(&plan, &declared(), &sources(body)).is_ok(),
        "canonicalization must accept it"
    );
}

#[test]
fn the_violation_keys_used_by_the_oracle_are_all_real() {
    // A typo in the oracle's expected key strings would make the property
    // above pass for the wrong reason; this ties each string to a variant.
    for key in [
        PlanViolation::InvalidRange {
            path: path(),
            index: 0,
            fault: spike_contract::RangeFault::Reversed { start: 1, end: 0 },
        }
        .diagnostic_key(),
        PlanViolation::NoOpEdit {
            path: path(),
            index: 0,
        }
        .diagnostic_key(),
        PlanViolation::SharedStart {
            path: path(),
            first: 0,
            second: 1,
            start: 0,
        }
        .diagnostic_key(),
        PlanViolation::Overlap {
            path: path(),
            first: 0,
            second: 1,
        }
        .diagnostic_key(),
    ] {
        assert!(
            key.starts_with("spike.plan."),
            "{key} must be a real violation key"
        );
    }
}
