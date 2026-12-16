//! Snapshots and semantic assertions for rendered findings.
//!
//! Every snapshot is paired with an assertion that names each measured value,
//! so a snapshot churning on incidental prose cannot hide a lost number
//! (ADR 0015 language rule 5).

use rstest::rstest;
use whitaker_common::{
    Localizer,
    brain_type_metrics::{TypeMetrics, TypeMetricsBuilder, evaluation::BrainTypeDisposition},
    decomposition_advice::{
        DecompositionContext,
        MethodProfileBuilder,
        SubjectKind,
        suggest_decomposition,
    },
};

use super::{advice_note_for, render};
use crate::policy::{Advice, BrainTypeFinding, Escalation, FindingParts, OrderKey, SourcePosition};

/// Build the English localizer used by the assertions.
fn english() -> Localizer { Localizer::new(None) }

/// Build metrics from parallel complexity and line-count slices.
fn metrics(ccs: &[usize], locs: &[usize], lcom4: usize, foreign: usize) -> TypeMetrics {
    let mut builder = TypeMetricsBuilder::new("Parser", 25, 80);
    for (cc, loc) in ccs.iter().zip(locs) {
        builder.add_method("m", *cc, *loc);
    }
    builder.set_lcom4(lcom4);
    builder.set_foreign_reach(foreign);
    builder.build()
}

/// Assemble a finding for the `Parser` fixture at a fixed order key.
fn finding(
    measured: TypeMetrics,
    disposition: BrainTypeDisposition,
    escalations: Vec<Escalation>,
    advice: Advice,
) -> BrainTypeFinding<u32> {
    BrainTypeFinding::new(FindingParts {
        handle: 0,
        order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(1, 12), 0),
        metrics: measured,
        disposition,
        escalations,
        advice,
    })
}

/// Analyse `domains` into decomposition suggestions.
fn suggestions_for(
    domains: &[(&str, &str)],
) -> Vec<whitaker_common::decomposition_advice::DecompositionSuggestion> {
    let context = DecompositionContext::new("Parser", SubjectKind::Type);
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

/// Render the warned `Parser` used by the split assertions below.
fn warned_parser_renders() -> crate::policy::RenderedDiagnostic {
    let suggestions = suggestions_for(&[
        ("load_from_disk", "std::fs"),
        ("save_to_disk", "std::fs"),
        ("parse_nodes", "grammar"),
        ("parse_tokens", "grammar"),
    ]);
    let mut builder = TypeMetricsBuilder::new("Parser", 25, 80);
    builder.add_method("parse_all", 31, 96);
    builder.add_method("emit", 20, 10);
    builder.add_method("reset", 23, 10);
    builder.set_lcom4(2);
    builder.set_foreign_reach(2);
    let measured = builder.build();

    render(
        &finding(
            measured,
            BrainTypeDisposition::Warn,
            Vec::new(),
            Advice::Suggestions(suggestions),
        ),
        &english(),
    )
}

/// Check the primary message names every measured value.
#[test]
fn the_warned_parser_primary_names_every_measured_value() {
    let rendered = warned_parser_renders();
    let primary = rendered.primary();
    for needle in [
        "WMC=74",
        "LCOM4=2",
        "foreign reach=2",
        "`parse_all`",
        "CC=31",
        "LOC=96",
    ] {
        assert!(
            primary.contains(needle),
            "primary should name {needle}, got: {primary}"
        );
    }
}

/// Check the notes carry the decomposition advice and the metric context.
#[test]
fn the_warned_parser_notes_carry_the_advice_and_metric_context() {
    let rendered = warned_parser_renders();
    assert!(
        rendered
            .notes()
            .iter()
            .any(|note| note.contains("Potential decomposition")),
        "the advice note is present, got: {:?}",
        rendered.notes()
    );
    assert!(
        rendered
            .notes()
            .first()
            .is_some_and(|note| note.contains("WMC measures")),
        "the metric note comes first, got: {:?}",
        rendered.notes()
    );
    assert!(
        !rendered.help().is_empty(),
        "the help text is present, got: {:?}",
        rendered.help()
    );
}

/// Check every disposition and advice variant renders the expected note count.
#[rstest]
#[case::warn_no_advice(BrainTypeDisposition::Warn, Advice::Disabled, 1)]
#[case::deny_no_advice(BrainTypeDisposition::Deny, Advice::Disabled, 2)]
#[case::warn_omitted(
    BrainTypeDisposition::Warn,
    Advice::OmittedTooManyMethods { methods: 9, cap: 8 },
    2,
)]
#[case::warn_unavailable(
    BrainTypeDisposition::Warn,
    Advice::Unavailable(
        whitaker_common::decomposition_advice::DecompositionError::MissingFeatureMetadata {
            vector_count: 2,
        },
    ),
    2,
)]
fn every_disposition_and_advice_variant_renders(
    #[case] disposition: BrainTypeDisposition,
    #[case] advice: Advice,
    #[case] expected_notes: usize,
) {
    let measured = metrics(&[31, 20, 23], &[96, 10, 10], 2, 1);
    let escalations = if disposition == BrainTypeDisposition::Deny {
        vec![Escalation::Wmc {
            threshold: 100,
            observed: 74,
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
    // The metric note is always first; a rendering that dropped it would lose
    // the explanation ADR 0015 language rule 5 requires.
    let first_note = rendered.notes().first().map_or("", String::as_str);
    assert!(
        first_note.contains("WMC measures"),
        "the first note is the metric explanation, got: {first_note:?}"
    );
    assert!(
        !rendered.help().is_empty(),
        "every rendered finding carries help text"
    );
}

/// Check a denied finding names each escalation with its value.
#[test]
fn a_denied_finding_names_each_escalation_with_its_value() {
    let measured = metrics(&[30, 30, 30, 30], &[90, 90, 90, 90], 4, 0);
    let escalations = vec![
        Escalation::Wmc {
            threshold: 100,
            observed: 120,
        },
        Escalation::BrainMethods {
            threshold: 2,
            observed: 4,
        },
        Escalation::Lcom4 {
            threshold: 3,
            observed: 4,
        },
    ];
    let rendered = render(
        &finding(
            measured,
            BrainTypeDisposition::Deny,
            escalations,
            Advice::Disabled,
        ),
        &english(),
    );

    let note = rendered
        .notes()
        .iter()
        .find(|note| note.contains("escalation thresholds"))
        .expect("a denied finding names its escalations");
    for expected in [
        "WMC >= 100",
        "measured 120",
        "4 brain methods >= 2",
        "LCOM4 >= 3",
    ] {
        assert!(
            note.contains(expected),
            "the escalation note should contain {expected:?}, got: {note}"
        );
    }
}

/// Check an omitted-advice note names the method count and the cap.
#[test]
fn an_omitted_advice_note_names_the_count_and_the_cap() {
    let measured = metrics(&[31, 20, 23], &[96, 10, 10], 2, 0);
    let note = advice_note_for(
        &measured,
        &Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
        BrainTypeDisposition::Warn,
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
    let measured = metrics(&[31], &[96], 2, 0);
    assert_eq!(
        advice_note_for(&measured, &Advice::Disabled, BrainTypeDisposition::Warn),
        None,
        "a disabled cap adds no note"
    );
}

/// Check the primary message delegates to the shipped formatter.
#[test]
fn fractional_rendering_uses_the_shipped_primary_message() {
    // The shipped formatter is authoritative for the primary message; this test
    // pins the delegation rather than restating the prose.
    let measured = metrics(&[31], &[96], 2, 0);
    let rendered = render(
        &finding(
            measured.clone(),
            BrainTypeDisposition::Warn,
            Vec::new(),
            Advice::Disabled,
        ),
        &english(),
    );
    let diagnostic = whitaker_common::brain_type_metrics::evaluation::BrainTypeDiagnostic::new(
        &measured,
        BrainTypeDisposition::Warn,
    );
    assert_eq!(
        rendered.primary(),
        whitaker_common::brain_type_metrics::evaluation::format_primary_message(&diagnostic),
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

/// Snapshot the warned parser's primary, notes and help.
#[test]
fn warned_parser_rendering_snapshot() {
    insta::assert_snapshot!("warned_parser", rendered_text(&warned_parser_renders()));
}

/// Snapshot a denied finding's escalation note and help.
#[test]
fn denied_finding_rendering_snapshot() {
    let measured = metrics(&[30, 30, 30, 30], &[90, 90, 90, 90], 4, 0);
    let escalations = vec![
        Escalation::Wmc {
            threshold: 100,
            observed: 120,
        },
        Escalation::BrainMethods {
            threshold: 2,
            observed: 4,
        },
        Escalation::Lcom4 {
            threshold: 3,
            observed: 4,
        },
    ];
    let rendered = render(
        &finding(
            measured,
            BrainTypeDisposition::Deny,
            escalations,
            Advice::Disabled,
        ),
        &english(),
    );
    insta::assert_snapshot!("denied_finding", rendered_text(&rendered));
}

/// Snapshot the omitted-advice note, which names the count and cap.
#[test]
fn omitted_advice_rendering_snapshot() {
    let measured = metrics(&[31, 20, 23], &[96, 10, 10], 2, 0);
    let rendered = render(
        &finding(
            measured,
            BrainTypeDisposition::Warn,
            Vec::new(),
            Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
        ),
        &english(),
    );
    insta::assert_snapshot!("omitted_advice", rendered_text(&rendered));
}
