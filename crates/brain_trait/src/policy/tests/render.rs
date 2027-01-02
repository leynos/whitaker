//! Snapshots and semantic assertions for rendered findings.

use rstest::rstest;
use whitaker_common::{
    Localizer,
    brain_trait_metrics::{TraitMetrics, TraitMetricsBuilder, evaluation::BrainTraitDisposition},
    decomposition_advice::{
        DecompositionContext,
        DecompositionSuggestion,
        MethodProfileBuilder,
        SubjectKind,
        suggest_decomposition,
    },
};

use super::{advice_note_for, render};
use crate::policy::{
    Advice,
    BrainTraitFinding,
    Escalation,
    FindingParts,
    OrderKey,
    SourcePosition,
};

/// Build the English localizer used by the assertions.
fn english() -> Localizer { Localizer::new(None) }

/// Build mixed metrics: `required` required methods and `defaults` default
/// methods with total default CC `cc_total`, carried by the first default.
fn metrics(required: usize, defaults: usize, cc_total: usize) -> TraitMetrics {
    let mut builder = TraitMetricsBuilder::new("Parser");
    for index in 0..required {
        builder.add_required_method(format!("r{index}"));
    }
    for index in 0..defaults {
        let cc = if index == 0 { cc_total } else { 0 };
        builder.add_default_method(format!("d{index}"), cc, false);
    }
    builder.add_associated_type("Output");
    builder.add_associated_const("VERSION");
    builder.build()
}

/// Assemble a finding for the `Parser` fixture at a fixed order key.
fn finding(
    measured: TraitMetrics,
    disposition: BrainTraitDisposition,
    escalations: Vec<Escalation>,
    advice: Advice,
) -> BrainTraitFinding<u32> {
    BrainTraitFinding::new(FindingParts {
        handle: 0,
        order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(1, 12), 0),
        metrics: measured,
        disposition,
        escalations,
        advice,
    })
}

/// Analyse `domains` into decomposition suggestions.
fn suggestions_for(domains: &[(&str, &str)]) -> Vec<DecompositionSuggestion> {
    let context = DecompositionContext::new("Parser", SubjectKind::Trait);
    let methods: Vec<_> = domains
        .iter()
        .map(|(name, domain)| {
            let mut builder = MethodProfileBuilder::new(*name);
            builder.record_external_domain(*domain);
            builder.build()
        })
        .collect();
    suggest_decomposition(&context, &methods).expect("well-formed profiles analyse")
}

/// Render the warned parser used by the split assertions below.
fn warned_parser_renders() -> crate::policy::RenderedDiagnostic {
    let suggestions = suggestions_for(&[
        ("load_from_disk", "std::fs"),
        ("save_to_disk", "std::fs"),
        ("parse_nodes", "grammar"),
        ("parse_tokens", "grammar"),
    ]);
    let measured = metrics(18, 2, 40);
    render(
        &finding(
            measured,
            BrainTraitDisposition::Warn,
            Vec::new(),
            Advice::Suggestions(suggestions),
        ),
        &english(),
    )
}

/// Check the primary message names every measured value.
#[test]
fn the_warned_parser_primary_names_methods_and_cc() {
    let rendered = warned_parser_renders();
    let primary = rendered.primary();
    for needle in ["20 methods", "18 required", "2 default", "CC=40"] {
        assert!(
            primary.contains(needle),
            "primary should name {needle}, got: {primary}"
        );
    }
}

/// Check the numeric note adds total items and implementor burden.
#[test]
fn the_numeric_note_names_items_and_burden() {
    let rendered = warned_parser_renders();
    let numeric = rendered
        .notes()
        .iter()
        .find(|note| note.contains("total items"))
        .expect("a numeric note names the item count");
    for needle in [
        "22 total items",
        "implementor burden of 18 required methods",
    ] {
        assert!(
            numeric.contains(needle),
            "numeric note should contain {needle:?}, got: {numeric}"
        );
    }
}

/// Check the all-default finding includes the omitted zero CC in the note.
#[test]
fn the_all_default_note_names_zero_cc_and_zero_burden() {
    let measured = metrics(0, 30, 0);
    let rendered = render(
        &finding(
            measured,
            BrainTraitDisposition::Deny,
            vec![Escalation::Methods {
                threshold: 30,
                observed: 30,
            }],
            Advice::Disabled,
        ),
        &english(),
    );
    let numeric = rendered
        .notes()
        .iter()
        .find(|note| note.contains("total items"))
        .expect("a numeric note is present");
    assert!(
        numeric.contains("implementor burden of 0 required methods"),
        "numeric note must include zero burden, got: {numeric}"
    );
    assert!(
        numeric.contains("CC=0"),
        "numeric note must include the zero CC the primary omits, got: {numeric}"
    );
    assert!(
        !rendered.primary().contains("CC="),
        "the primary omits zero CC, got: {}",
        rendered.primary()
    );
}

/// Check the all-required finding names the burden and the escalation.
#[test]
fn the_all_required_finding_names_burden_and_escalation() {
    let measured = metrics(30, 0, 0);
    let rendered = render(
        &finding(
            measured,
            BrainTraitDisposition::Deny,
            vec![Escalation::Methods {
                threshold: 30,
                observed: 30,
            }],
            Advice::Disabled,
        ),
        &english(),
    );
    let notes = rendered.notes();
    assert!(
        notes
            .iter()
            .any(|note| note.contains("implementor burden of 30 required methods")),
        "burden is named, got: {notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.contains("30 methods >= 30") && note.contains("methods_deny")),
        "the escalation names the reached `methods_deny` limit, got: {notes:?}"
    );
}

/// Check the shipped metric note comes first.
#[test]
fn the_shipped_metric_note_comes_first() {
    let rendered = warned_parser_renders();
    assert!(
        rendered
            .notes()
            .first()
            .is_some_and(|note| note.contains("Total method count measures interface size")),
        "the metric explanation comes first, got: {:?}",
        rendered.notes()
    );
}

/// Check the noted advice renders the decomposition note.
#[test]
fn the_advice_note_names_the_suggested_sub_traits() {
    let rendered = warned_parser_renders();
    let advice = rendered
        .notes()
        .iter()
        .find(|note| note.contains("Potential decomposition"))
        .expect("an advice note is present");
    assert!(
        advice.contains("sub-trait"),
        "a trait decomposition suggests sub-traits, got: {advice}"
    );
}

/// Check every disposition and advice variant renders the expected note count.
#[rstest]
#[case::warn_no_advice(BrainTraitDisposition::Warn, Advice::Disabled, 2)]
#[case::deny_no_advice(BrainTraitDisposition::Deny, Advice::Disabled, 3)]
#[case::warn_omitted(
    BrainTraitDisposition::Warn,
    Advice::OmittedTooManyMethods { methods: 9, cap: 8 },
    3,
)]
#[case::warn_unavailable(
    BrainTraitDisposition::Warn,
    Advice::Unavailable(
        whitaker_common::decomposition_advice::DecompositionError::MissingFeatureMetadata {
            vector_count: 2,
        },
    ),
    3,
)]
fn every_disposition_and_advice_variant_renders(
    #[case] disposition: BrainTraitDisposition,
    #[case] advice: Advice,
    #[case] expected_notes: usize,
) {
    let measured = metrics(18, 2, 40);
    let escalations = if disposition == BrainTraitDisposition::Deny {
        vec![Escalation::Methods {
            threshold: 30,
            observed: 20,
        }]
    } else {
        Vec::new()
    };
    let rendered = render(
        &finding(measured, disposition, escalations, advice),
        &english(),
    );

    assert_eq!(
        rendered.notes().len(),
        expected_notes,
        "note count for {disposition:?}"
    );
    assert!(
        !rendered.help().is_empty(),
        "every rendered finding carries help text"
    );
}

/// Check an omitted-advice note names the method count and the cap.
#[test]
fn an_omitted_advice_note_names_the_count_and_the_cap() {
    let measured = metrics(18, 2, 40);
    let note = advice_note_for(
        &measured,
        &Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
        BrainTraitDisposition::Warn,
    )
    .expect("an omission always produces a note");
    assert!(note.contains("4 methods"), "names the count, got: {note}");
    assert!(
        note.contains("(3)"),
        "names the cap in parentheses, got: {note}"
    );
}

/// Check disabled advice produces no note.
#[test]
fn disabled_advice_produces_no_note() {
    let measured = metrics(18, 2, 40);
    assert_eq!(
        advice_note_for(&measured, &Advice::Disabled, BrainTraitDisposition::Warn),
        None,
        "a disabled cap adds no note"
    );
}

/// Check the primary message delegates to the shipped formatter.
#[test]
fn primary_rendering_uses_the_shipped_primary_message() {
    let measured = metrics(18, 2, 40);
    let rendered = render(
        &finding(
            measured.clone(),
            BrainTraitDisposition::Warn,
            Vec::new(),
            Advice::Disabled,
        ),
        &english(),
    );
    let diagnostic = whitaker_common::brain_trait_metrics::evaluation::BrainTraitDiagnostic::new(
        &measured,
        BrainTraitDisposition::Warn,
    );
    assert_eq!(
        rendered.primary(),
        whitaker_common::brain_trait_metrics::evaluation::format_primary_message(&diagnostic),
        "the primary message is the shipped formatter's output"
    );
}

/// Compose the full rendered diagnostic for a stable snapshot.
fn rendered_text(rendered: &crate::policy::RenderedDiagnostic) -> String {
    let mut text = String::from(rendered.primary());
    for note in rendered.notes() {
        text.push_str("\nnote: ");
        text.push_str(note);
    }
    text.push_str("\nhelp: ");
    text.push_str(rendered.help());
    text
}

/// Snapshot the warned mixed trait's primary, notes and help.
#[test]
fn warned_parser_rendering_snapshot() {
    insta::assert_snapshot!("warned_trait", rendered_text(&warned_parser_renders()));
}

/// Snapshot an all-required denied trait.
#[test]
fn all_required_denied_rendering_snapshot() {
    let measured = metrics(30, 0, 0);
    let rendered = render(
        &finding(
            measured,
            BrainTraitDisposition::Deny,
            vec![Escalation::Methods {
                threshold: 30,
                observed: 30,
            }],
            Advice::Disabled,
        ),
        &english(),
    );
    insta::assert_snapshot!("all_required_denied", rendered_text(&rendered));
}

/// Snapshot an all-default denied trait with zero CC.
#[test]
fn all_default_denied_rendering_snapshot() {
    let measured = metrics(0, 30, 0);
    let rendered = render(
        &finding(
            measured,
            BrainTraitDisposition::Deny,
            vec![Escalation::Methods {
                threshold: 30,
                observed: 30,
            }],
            Advice::Disabled,
        ),
        &english(),
    );
    insta::assert_snapshot!("all_default_denied", rendered_text(&rendered));
}
