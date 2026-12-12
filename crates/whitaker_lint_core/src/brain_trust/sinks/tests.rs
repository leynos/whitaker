//! Unit tests for the four sinks.
//!
//! These cover VP-9 at the sink level: a bodied and a bodyless declaration both
//! contribute their signature types, and a bodyless declaration contributes
//! zero complexity and no accesses.

use std::collections::BTreeSet;

use rstest::rstest;
use whitaker_common::brain_type_metrics::ForeignReferenceSet;

use super::{MethodSinks, SELF_FIELD};
use crate::brain_trust::{CcEvent, ForeignReference, MethodDeclaration};

fn declare(name: &str, signature_types: &[&str]) -> MethodSinks {
    MethodSinks::declare(&MethodDeclaration::new(
        name,
        true,
        signature_types.iter().map(|s| (*s).to_owned()).collect(),
    ))
}

fn declare_bodyless(name: &str, signature_types: &[&str]) -> MethodSinks {
    MethodSinks::declare(&MethodDeclaration::new(
        name,
        false,
        signature_types.iter().map(|s| (*s).to_owned()).collect(),
    ))
}

/// Score `run` after applying `body` to a fresh sink.
fn score_after(body: impl FnOnce(&mut MethodSinks)) -> usize {
    let mut sinks = declare("run", &[]);
    body(&mut sinks);
    sinks.cognitive_complexity_so_far()
}

#[rstest]
#[case::structural(CcEvent::Structural, 1)]
#[case::structural_nested(CcEvent::StructuralNested, 1)]
#[case::hybrid(CcEvent::Hybrid, 1)]
#[case::fundamental(CcEvent::Fundamental, 1)]
#[case::nesting_only(CcEvent::NestingOnly, 0)]
fn a_charge_at_depth_zero_costs_one_or_nothing(#[case] event: CcEvent, #[case] expected: usize) {
    let score = score_after(|sinks| sinks.on_cc(event, false));
    assert_eq!(
        score, expected,
        "{event:?} at depth zero should cost {expected}"
    );
}

#[rstest]
#[case::authored_levels(false, false, 3)]
#[case::generated_level_ignored(false, true, 2)]
fn structural_nesting_charges_only_the_authored_depth(
    #[case] outer_is_generated: bool,
    #[case] inner_is_generated: bool,
    #[case] expected: usize,
) {
    let score = score_after(|sinks| {
        sinks.enter_nesting(outer_is_generated);
        sinks.enter_nesting(inner_is_generated);
        sinks.on_cc(CcEvent::StructuralNested, false);
        sinks.leave_nesting();
        sinks.leave_nesting();
    });
    assert_eq!(score, expected, "nesting should charge {expected}");
}

#[test]
fn a_generated_event_charges_nothing() {
    let score = score_after(|sinks| sinks.on_cc(CcEvent::StructuralNested, true));
    assert_eq!(score, 0, "a generated node neither scores nor nests");
}

#[test]
fn the_score_is_balanced_after_equal_pushes_and_pops() {
    let mut sinks = declare("run", &[]);
    for _ in 0..4 {
        sinks.enter_nesting(false);
    }
    for _ in 0..4 {
        sinks.leave_nesting();
    }
    // `build` panics on an unbalanced stack, so reaching here proves balance.
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert_eq!(captured.cognitive_complexity, 0, "no charge was applied");
}

#[test]
fn field_accesses_reach_both_the_info_and_the_profile() {
    let mut sinks = declare("read", &[]);
    sinks.on_field_access("buffer", false);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert!(
        captured.info.accessed_fields().contains("buffer"),
        "LCOM4 metadata records the field"
    );
    assert!(
        captured.profile.accessed_fields().contains("buffer"),
        "the decomposition profile records the field"
    );
}

#[test]
fn a_generated_field_access_is_discarded() {
    let mut sinks = declare("read", &[]);
    sinks.on_field_access("generated", true);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert!(
        !captured.info.accessed_fields().contains("generated"),
        "derive output must not manufacture cohesion"
    );
    assert!(
        !captured.profile.accessed_fields().contains("generated"),
        "derive output must not shape the profile"
    );
}

#[test]
fn a_whole_self_use_records_the_synthetic_field() {
    let mut sinks = declare("inspect", &[]);
    sinks.on_whole_self_use(false);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert_eq!(
        captured.info.accessed_fields(),
        &BTreeSet::from([SELF_FIELD.to_owned()]),
        "whole-`self` use coheres with other whole-`self` users"
    );
}

#[test]
fn method_calls_reach_the_lcom4_info() {
    let mut sinks = declare("run", &[]);
    sinks.on_method_call("validate", false);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert!(
        captured.info.called_methods().contains("validate"),
        "direct calls join methods in the cohesion graph"
    );
}

#[test]
fn a_local_type_reaches_the_profile() {
    let mut sinks = declare("run", &[]);
    sinks.on_local_type("PathBuf", false);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert!(
        captured.profile.local_types().contains("PathBuf"),
        "written local annotations shape the profile"
    );
}

#[test]
fn a_foreign_reference_reaches_the_set_and_the_profile() {
    let mut sinks = declare("save", &[]);
    let mut foreign = ForeignReferenceSet::new();
    sinks.on_foreign_reference(
        &ForeignReference::foreign("std::fs::File", "std::fs", false),
        &mut foreign,
    );
    let profile = sinks.into_profile();
    assert_eq!(foreign.count(), 1, "the subject's set records the key");
    assert!(
        profile.external_domains().contains("std::fs"),
        "the method's profile records the domain"
    );
}

#[test]
fn a_local_reference_is_not_foreign() {
    let mut sinks = declare("save", &[]);
    let mut foreign = ForeignReferenceSet::new();
    sinks.on_foreign_reference(
        &ForeignReference {
            key: "my_app::Store",
            domain: "my_app::Store",
            is_foreign: false,
            is_generated: false,
        },
        &mut foreign,
    );
    assert_eq!(foreign.count(), 0, "a same-crate reference is not coupling");
}

#[test]
fn a_generated_foreign_reference_is_discarded() {
    let mut sinks = declare("save", &[]);
    let mut foreign = ForeignReferenceSet::new();
    sinks.on_foreign_reference(
        &ForeignReference::foreign("std::fs::File", "std::fs", true),
        &mut foreign,
    );
    assert_eq!(foreign.count(), 0, "macro output adds no coupling");
}

#[test]
fn a_bodyless_declaration_contributes_its_signature_and_zero_complexity() {
    let sinks = declare_bodyless("required", &["TokenStream", "Result"]);
    let captured = sinks.finish(&mut ForeignReferenceSet::new());
    assert_eq!(
        captured.cognitive_complexity, 0,
        "a declaration with no body scores nothing"
    );
    assert!(
        captured.info.accessed_fields().is_empty(),
        "a declaration with no body accesses nothing"
    );
    assert_eq!(
        captured.profile.signature_types(),
        &BTreeSet::from([String::from("TokenStream"), String::from("Result")]),
        "a bodyless declaration contributes every signature type"
    );
}

#[test]
fn a_bodied_declaration_contributes_its_signature_too() {
    let captured = declare("run", &["Store"]).finish(&mut ForeignReferenceSet::new());
    assert_eq!(
        captured.profile.signature_types(),
        &BTreeSet::from([String::from("Store")]),
        "a bodied declaration contributes its signature types too"
    );
}
