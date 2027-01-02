//! Tests for decomposition-note truncation and rendering through the shipped
//! `format_decomposition_note`.

use whitaker_common::{
    brain_trait_metrics::{
        TraitMetricsBuilder,
        evaluation::{BrainTraitDiagnostic, BrainTraitDisposition, format_decomposition_note},
    },
    decomposition_advice::{
        DecompositionContext,
        MethodProfileBuilder,
        SubjectKind,
        suggest_decomposition,
    },
};

use crate::policy::{Advice, BrainTraitFinding, FindingParts, OrderKey, SourcePosition, render};

/// Build a diagnostic for a trait with the given name.
fn diagnostic(name: &str) -> BrainTraitDiagnostic {
    let metrics = TraitMetricsBuilder::new(name).build();
    BrainTraitDiagnostic::new(&metrics, BrainTraitDisposition::Warn)
}

/// Build suggestions from domain-tagged method profiles.
fn suggestions_for(
    name: &str,
    domains: &[(&str, &str)],
) -> Vec<whitaker_common::decomposition_advice::DecompositionSuggestion> {
    let context = DecompositionContext::new(name, SubjectKind::Trait);
    let methods: Vec<_> = domains
        .iter()
        .map(|(method, domain)| {
            let mut builder = MethodProfileBuilder::new(*method);
            builder.record_external_domain(*domain);
            builder.build()
        })
        .collect();
    suggest_decomposition(&context, &methods).expect("well-formed profiles analyse")
}

/// Check empty suggestions yield no decomposition note.
#[test]
fn empty_suggestions_yield_no_note() {
    let diagnostic = diagnostic("Quiet");
    assert_eq!(
        format_decomposition_note(&diagnostic, &[]),
        None,
        "an empty suggestion list produces no note"
    );
}

/// Check three areas with three names each render completely.
#[test]
fn three_areas_and_three_names_render_completely() {
    let domains = [
        ("alpha_one", "domain_a"),
        ("alpha_two", "domain_a"),
        ("alpha_three", "domain_a"),
        ("beta_one", "domain_b"),
        ("beta_two", "domain_b"),
        ("beta_three", "domain_b"),
        ("gamma_one", "domain_c"),
        ("gamma_two", "domain_c"),
        ("gamma_three", "domain_c"),
    ];
    let suggestions = suggestions_for("Wide", &domains);
    assert_eq!(suggestions.len(), 3, "three communities are detected");
    let note = format_decomposition_note(&diagnostic("Wide"), &suggestions)
        .expect("three suggestions produce a note");
    assert!(
        !note.contains("more areas omitted"),
        "exactly three areas fit without an omission line: {note}"
    );
    assert!(
        !note.contains("more methods"),
        "exactly three names per area fit without a truncation marker: {note}"
    );
    assert!(
        note.contains("sub-trait"),
        "trait subjects suggest sub-traits: {note}"
    );
}

/// Check a fourth area is reported as omitted.
#[test]
fn four_areas_omit_the_extra_area() {
    let domains = [
        ("a1", "domain_a"),
        ("a2", "domain_a"),
        ("b1", "domain_b"),
        ("b2", "domain_b"),
        ("c1", "domain_c"),
        ("c2", "domain_c"),
        ("d1", "domain_d"),
        ("d2", "domain_d"),
    ];
    let suggestions = suggestions_for("VeryWide", &domains);
    assert_eq!(suggestions.len(), 4, "four communities are detected");
    let note = format_decomposition_note(&diagnostic("VeryWide"), &suggestions)
        .expect("four suggestions produce a note");
    assert!(
        note.contains("1 more area omitted"),
        "the fourth area is reported omitted: {note}"
    );
}

/// Check a fourth name in one area is reported as `+1 more methods`.
#[test]
fn four_names_in_one_area_truncate_method_names() {
    let domains = [
        ("alpha_one", "domain_a"),
        ("alpha_two", "domain_a"),
        ("alpha_three", "domain_a"),
        ("alpha_four", "domain_a"),
        ("beta_one", "domain_b"),
        ("beta_two", "domain_b"),
    ];
    let suggestions = suggestions_for("Names", &domains);
    let note = format_decomposition_note(&diagnostic("Names"), &suggestions)
        .expect("two suggestions produce a note");
    assert!(
        note.contains("+1 more methods"),
        "the fourth name is reported truncated: {note}"
    );
}

/// Check the renderer keeps the metric notes independent of the advice note.
#[test]
fn metric_notes_stay_independent_of_advice() {
    let mut builder = TraitMetricsBuilder::new("Wide");
    for index in 0..18 {
        builder.add_required_method(format!("r{index}"));
    }
    builder.add_default_method("d0", 40, false);
    builder.add_associated_type("Output");
    builder.add_associated_const("VERSION");
    let finding = BrainTraitFinding::new(FindingParts {
        handle: 0_u32,
        order: OrderKey::new("demo::Wide", "Wide", SourcePosition::new(1, 1), 0),
        metrics: builder.build(),
        disposition: BrainTraitDisposition::Warn,
        escalations: Vec::new(),
        advice: Advice::Disabled,
    });
    let rendered = render(&finding, &whitaker_common::Localizer::new(None));
    let notes = rendered.notes();
    assert!(
        notes
            .iter()
            .any(|note| note.contains("Total method count measures interface size")),
        "the shipped metric note is present: {notes:?}"
    );
    assert!(
        notes.iter().any(|note| note.contains("21 total items")),
        "the numeric note is present: {notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|note| note.contains("Potential decomposition")),
        "disabled advice adds no decomposition note: {notes:?}"
    );
}
