//! The `Then` steps of the `brain_type` policy feature.

use brain_type::policy::{Advice, escalations};
use rstest_bdd_macros::then;
use whitaker_common::brain_type_metrics::evaluation::BrainTypeDisposition;

use super::world::{ExpectedDisposition, FindingView, PolicyWorld, World, unquote};

/// Borrow the finding recorded for `subject`, failing the step when absent.
fn finding_for<'a>(state: &'a PolicyWorld, subject: &str) -> &'a FindingView {
    let Some(finding) = state
        .findings
        .iter()
        .find(|finding| finding.name == subject)
    else {
        panic!("expected a finding for {subject}");
    };
    finding
}

/// Check the recorded finding has the expected disposition.
#[then("the finding for {name} has disposition {disposition}")]
fn then_disposition(world: &World, name: String, disposition: ExpectedDisposition) {
    let subject = unquote(&name);
    let expected = match disposition {
        ExpectedDisposition::Warn => BrainTypeDisposition::Warn,
        ExpectedDisposition::Deny => BrainTypeDisposition::Deny,
    };
    let state = world.borrow();
    let finding = finding_for(&state, &subject);
    assert_eq!(
        finding.disposition, expected,
        "disposition for {name} should be {expected:?}"
    );
}

/// Check the primary message contains the expected text.
#[then("the primary message contains {needle}")]
fn then_primary_contains(world: &World, needle: String) {
    let state = world.borrow();
    let Some(finding) = state.findings.first() else {
        panic!("expected at least one finding");
    };
    let primary = finding.rendered.primary();
    assert!(
        primary.contains(&unquote(&needle)),
        "primary {primary:?} should contain {needle}"
    );
}

/// Check no finding was recorded for the subject.
#[then("no finding is produced for {name}")]
fn then_no_finding(world: &World, name: String) {
    let subject = unquote(&name);
    let state = world.borrow();
    assert!(
        state.findings.iter().all(|finding| finding.name != subject),
        "expected no finding for {name}"
    );
}

/// Check the gate admits the subject.
#[then("the gate admits {name}")]
fn then_gate_admits(world: &World, name: String) {
    let subject = unquote(&name);
    let state = world.borrow();
    assert_eq!(
        state.final_gate,
        Some(true),
        "the gate should admit {subject}"
    );
}

/// Check the gate excludes the subject.
#[then("the gate excludes {name}")]
fn then_gate_excludes(world: &World, name: String) {
    let subject = unquote(&name);
    let state = world.borrow();
    assert_eq!(
        state.final_gate,
        Some(false),
        "the gate should exclude {subject}"
    );
}

/// Check the rendered note names exactly the expected escalation.
#[then("the escalation note names only {condition}")]
fn then_escalation_names_only(world: &World, condition: String) {
    let expected_condition = unquote(&condition);
    let state = world.borrow();
    let Some(finding) = state.findings.first() else {
        panic!("expected a finding to escalate");
    };
    let fired = escalations(&finding.metrics, &state.settings().thresholds);
    let descriptions: Vec<String> = fired
        .iter()
        .map(|escalation| escalation.describe())
        .collect();
    assert_eq!(
        descriptions.len(),
        1,
        "exactly one escalation should have fired, got {descriptions:?}"
    );
    assert!(
        descriptions
            .first()
            .is_some_and(|first| first.contains(&expected_condition)),
        "the escalation should name {expected_condition:?}, got {descriptions:?}"
    );
    // Compare the whole rendered escalation sentence, not just a substring: a
    // renderer that added an extra condition beside the expected one would
    // still pass a `contains` check.
    let expected_note = format!(
        "This type also exceeds the escalation thresholds: {}.",
        descriptions.join("; ")
    );
    // Count every note that opens with the escalation sentence, not just the
    // one expected: a renderer that emitted the right note plus an extra
    // escalation beside it would otherwise still pass. Exactly one note must
    // carry the escalation, and it must equal the expected sentence exactly.
    const PREFIX: &str = "This type also exceeds the escalation thresholds:";
    let escalation_notes: Vec<&String> = finding
        .rendered
        .notes()
        .iter()
        .filter(|note| note.starts_with(PREFIX))
        .collect();
    assert_eq!(
        escalation_notes.len(),
        1,
        "exactly one escalation note should render, got {escalation_notes:?}"
    );
    assert_eq!(
        escalation_notes.first().map(|note| note.as_str()),
        Some(expected_note.as_str()),
        "the rendered note should be {expected_note:?}, got {:?}",
        finding.rendered.notes()
    );
}

/// Check the advice reports the omission and its cap.
#[then("the advice for {name} is omitted with {methods} methods and cap {cap}")]
fn then_advice_omitted(world: &World, name: String, methods: usize, cap: usize) {
    let subject = unquote(&name);
    let state = world.borrow();
    let finding = finding_for(&state, &subject);
    assert_eq!(
        finding.advice,
        Advice::OmittedTooManyMethods { methods, cap },
        "advice should be omitted above the cap"
    );
}

/// Check the advice is disabled by a zero cap.
#[then("the advice for {name} is disabled")]
fn then_advice_disabled(world: &World, name: String) {
    let subject = unquote(&name);
    let state = world.borrow();
    let finding = finding_for(&state, &subject);
    assert_eq!(
        finding.advice,
        Advice::Disabled,
        "a zero cap disables advice"
    );
}

/// Check the findings are emitted in the expected order.
#[then("the findings are ordered {paths}")]
fn then_ordered(world: &World, paths: String) {
    let expected: Vec<String> = unquote(&paths).split(',').map(str::to_owned).collect();
    let state = world.borrow();
    let actual: Vec<&str> = state
        .findings
        .iter()
        .map(|finding| finding.def_path.as_str())
        .collect();
    assert_eq!(
        actual, expected,
        "findings should be ordered by definition path"
    );
}
