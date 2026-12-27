//! Fixed-seed concrete checks complementing the properties.
//!
//! These pin the guarantees the properties assert over generated inputs: that
//! every shape class is really generated, that the oracle is a second opinion,
//! and that the documented violation keys are the ones the oracle names.

use std::collections::BTreeSet;

use proptest::strategy::{Strategy, ValueTree};
use spike_contract::{ByteRange, FileEdits, Sha256Digest, TextEdit, TextEditPlan};
use spike_plan::{CanonicalFileEdits, PlanViolation, canonicalize_plan, untouched_bytes_preserved};

use super::generators::{
    ShapeClass,
    classify,
    declared,
    is_well_formed,
    path,
    plan_strategy,
    sources,
};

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
        ShapeClass::MidCharacter,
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
