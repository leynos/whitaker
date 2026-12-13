//! Safe-helper and warning coverage for the error-aware localizer.
//!
//! These cases drive the collecting observer and the masked-failure report
//! through an in-memory registry, so a broken translation can be simulated
//! without touching the shipped catalogues.

use std::borrow::Cow;

use super::{
    Arguments,
    DiagnosticMessageSet,
    FluentValue,
    Localizer,
    MessageKey,
    MessageResolution,
    registry::BundleRegistry,
    safe_resolve_message_set,
    testing::RecordingEmitter,
};

/// Leak an in-memory registry so a test localizer can borrow it.
fn fixture_registry(entries: &[(&str, &str)]) -> &'static BundleRegistry {
    Box::leak(Box::new(BundleRegistry::from_ftl_files(entries)))
}

/// Build a localizer over an in-memory registry.
fn fixture_localizer(locale: &str, entries: &[(&str, &str)]) -> Localizer {
    Localizer::for_fixture(locale, fixture_registry(entries))
}

/// Arguments that satisfy the in-memory English fixture.
fn callsite_arguments() -> Arguments<'static> {
    let mut args = Arguments::default();
    args.insert(Cow::Borrowed("callsite_count"), FluentValue::from(3_i64));
    args
}

const CY_BROKEN: &str = "probe = Welsh { $callsite }";
const EN_CLEAN: &str = "probe = English { $callsite_count }";
const CY_ALL_BROKEN: &str = concat!(
    "probe = Welsh { $callsite }\n",
    "    .note = Welsh note { $callsite }\n",
    "    .help = Welsh help { $callsite }",
);
const EN_ALL_CLEAN: &str = concat!(
    "probe = English { $callsite_count }\n",
    "    .note = English note { $callsite_count }\n",
    "    .help = English help { $callsite_count }",
);

#[test]
fn safe_message_set_reports_one_masked_failure() {
    let localizer = fixture_localizer("cy", &[("cy", CY_ALL_BROKEN), ("en-GB", EN_ALL_CLEAN)]);
    let args = callsite_arguments();
    let emitter = RecordingEmitter::default();
    let fallback = DiagnosticMessageSet::new(
        String::from("Fallback primary"),
        String::from("Fallback note"),
        String::from("Fallback help"),
    );

    let messages = safe_resolve_message_set(
        &localizer,
        MessageResolution {
            lint_name: "probe-lint",
            key: MessageKey::new("probe"),
            args: &args,
        },
        |message| emitter.record(message),
        || fallback.clone(),
    );

    assert_eq!(
        messages.primary(),
        "English 3",
        "the fallback locale should supply the primary message"
    );
    assert_eq!(
        messages.note(),
        "English note 3",
        "the fallback locale should supply the note"
    );
    assert_eq!(
        messages.help(),
        "English help 3",
        "the fallback locale should supply the help"
    );

    let reports = emitter.recorded_messages();
    assert_eq!(
        reports.len(),
        1,
        "the masked failure should be reported once"
    );
    let report = reports
        .first()
        .expect("the masked failure should be reported");
    assert!(
        report.contains("probe-lint"),
        "the report should name the lint: {report}"
    );
    assert!(
        report.contains("`cy`"),
        "the report should name the failed locale: {report}"
    );
    assert!(
        report.contains("Unknown variable: $callsite"),
        "the report should name the failed variable: {report}"
    );
}

#[test]
fn masked_failure_warns_even_with_the_noop_reporter() {
    let mut logger = logtest::Logger::start();
    let localizer = fixture_localizer("cy", &[("cy", CY_ALL_BROKEN), ("en-GB", EN_ALL_CLEAN)]);
    let args = callsite_arguments();
    let fallback = DiagnosticMessageSet::new(
        String::from("Fallback primary"),
        String::from("Fallback note"),
        String::from("Fallback help"),
    );

    let messages = safe_resolve_message_set(
        &localizer,
        MessageResolution {
            lint_name: "probe-lint",
            key: MessageKey::new("probe"),
            args: &args,
        },
        crate::i18n::noop_reporter,
        || fallback.clone(),
    );

    assert_eq!(
        messages.primary(),
        "English 3",
        "the fallback locale should still supply usable text"
    );
    let warned = std::iter::from_fn(|| logger.pop()).any(|record| {
        record.level() <= log::Level::Warn
            && record.args().contains("probe")
            && record.args().contains("cy")
            && record.args().contains("$callsite")
    });
    assert!(
        warned,
        "a masked failure must warn even when the caller passes `noop_reporter`"
    );
}

#[test]
fn safe_message_set_reports_masked_failure_beside_terminal_error() {
    let localizer = fixture_localizer("cy", &[("cy", CY_BROKEN), ("en-GB", EN_CLEAN)]);
    let args = callsite_arguments();
    let emitter = RecordingEmitter::default();
    let fallback = DiagnosticMessageSet::new(
        String::from("Fallback primary"),
        String::from("Fallback note"),
        String::from("Fallback help"),
    );

    let messages = safe_resolve_message_set(
        &localizer,
        MessageResolution {
            lint_name: "probe-lint",
            key: MessageKey::new("probe"),
            args: &args,
        },
        |message| emitter.record(message),
        || fallback.clone(),
    );

    assert_eq!(
        messages.primary(),
        "Fallback primary",
        "the missing note should select the caller's fallback"
    );

    let reports = emitter.recorded_messages();
    assert_eq!(
        reports.len(),
        1,
        "the terminal error and the masked failure share one report"
    );
    let report = reports
        .first()
        .expect("the failed resolution should be reported");
    assert!(
        report.contains("missing for locale"),
        "the report should retain the terminal error: {report}"
    );
    assert!(
        report.contains("Unknown variable: $callsite"),
        "the report should retain the earlier masked failure: {report}"
    );
}
