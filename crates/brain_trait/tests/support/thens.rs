//! The `Then` steps of the `brain_trait` policy feature.

use brain_trait::policy::{Advice, escalations};
use rstest_bdd_macros::then;
use whitaker_common::brain_trait_metrics::evaluation::BrainTraitDisposition;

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

/// Borrow the numeric summary note of a finding, failing the step when absent.
fn numeric_note(finding: &FindingView) -> &str {
    let Some(note) = finding
        .rendered
        .notes()
        .iter()
        .find(|note| note.starts_with("This trait has "))
    else {
        panic!(
            "expected a numeric summary note, got {:?}",
            finding.rendered.notes()
        );
    };
    note
}

/// Check the recorded finding has the expected disposition.
#[then("the finding for {name} has disposition {disposition}")]
fn then_disposition(world: &World, name: String, disposition: ExpectedDisposition) {
    let subject = unquote(&name);
    let expected = match disposition {
        ExpectedDisposition::Warn => BrainTraitDisposition::Warn,
        ExpectedDisposition::Deny => BrainTraitDisposition::Deny,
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

/// Check the numeric note names the total item count and burden.
#[then("the numeric note for {name} names {items} total items and implementor burden {burden}")]
fn then_numeric_note_for_burden(world: &World, name: String, items: usize, burden: usize) {
    let subject = unquote(&name);
    let state = world.borrow();
    let finding = finding_for(&state, &subject);
    let note = numeric_note(finding);
    let items_needle = format!("{items} total items");
    let burden_needle = format!("implementor burden of {burden} required methods");
    assert!(
        note.contains(&items_needle),
        "numeric note {note:?} should contain {items_needle:?}"
    );
    assert!(
        note.contains(&burden_needle),
        "numeric note {note:?} should contain {burden_needle:?}"
    );
}

/// Check the numeric note names the burden and the zero CC sum.
#[then(
    "the numeric note for {name} names {required} required methods and default method complexity \
     CC={cc}"
)]
fn then_numeric_note_for_burden_and_zero_cc(
    world: &World,
    name: String,
    required: usize,
    cc: usize,
) {
    let subject = unquote(&name);
    let state = world.borrow();
    let finding = finding_for(&state, &subject);
    let note = numeric_note(finding);
    let burden_needle = format!("{required} required methods");
    let cc_needle = format!("CC={cc}");
    assert!(
        note.contains(&burden_needle),
        "numeric note {note:?} should contain {burden_needle:?}"
    );
    assert!(
        note.contains(&cc_needle),
        "numeric note {note:?} should contain {cc_needle:?}"
    );
    assert!(
        note.contains("default method complexity CC="),
        "numeric note {note:?} should state the zero default complexity"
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

/// Check the gate excludes the subject.
#[then("the gate excludes {name}")]
fn then_gate_excludes(world: &World, name: String) {
    let subject = unquote(&name);
    let state = world.borrow();
    assert!(
        !state.gate_for(&subject),
        "the gate should exclude {subject}"
    );
}

/// Check the capture port was never called.
#[then("the capture port recorded no calls")]
fn then_capture_recorded_no_calls(world: &World) {
    let state = world.borrow();
    assert_eq!(
        state.capture_calls, 0,
        "an excluded trait should never reach the capture port"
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
        "This trait also reaches the escalation threshold: {} (`methods_deny`).",
        descriptions.join("; ")
    );
    // Count every note that opens with the escalation sentence so an extra
    // rendered escalation cannot hide beside the expected one.
    const PREFIX: &str = "This trait also reaches the escalation threshold:";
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
