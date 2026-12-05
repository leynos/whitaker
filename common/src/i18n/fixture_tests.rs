//! Fixture-driven policy tests for the error-aware localizer.
//!
//! Each case builds a two-locale in-memory registry so the candidate chain and
//! terminal precedence can be exercised without changing the shipped
//! catalogues.

use std::borrow::Cow;

use super::{
    Arguments,
    DiagnosticMessageSet,
    FluentValue,
    I18nError,
    Localizer,
    MessageKey,
    MessageResolution,
    lookup::LookupTarget,
    normalize_fluent_output,
    registry::BundleRegistry,
    safe_resolve_message_set,
    testing::{RecordingEmitter, render_without_fallback},
};

/// Leak an in-memory registry so a test localizer can borrow it.
fn fixture_registry(entries: &[(&str, &str)]) -> &'static BundleRegistry {
    Box::leak(Box::new(BundleRegistry::from_ftl_files(entries)))
}

/// Build a localizer over an in-memory registry.
fn fixture_localizer(locale: &str, entries: &[(&str, &str)]) -> Localizer {
    Localizer::for_fixture(locale, fixture_registry(entries))
}

/// One observer event captured during a fixture lookup.
#[derive(Debug, PartialEq, Eq)]
struct ObservedFailure {
    key: String,
    locale: String,
    errors: Vec<String>,
}

/// Capture the observer events from a message lookup.
fn message_with_observer(
    localizer: &Localizer,
    key: &str,
    args: &Arguments<'_>,
) -> (Result<String, I18nError>, Vec<ObservedFailure>) {
    let mut observed = Vec::new();
    let result = localizer.message_with_args_observed(key, args, &mut |failure| {
        observed.push(ObservedFailure {
            key: failure.key.to_owned(),
            locale: failure.locale.to_owned(),
            errors: failure.errors.to_vec(),
        });
    });
    (result, observed)
}

/// Arguments that satisfy the in-memory English fixture.
fn callsite_arguments() -> Arguments<'static> {
    let mut args = Arguments::default();
    args.insert(Cow::Borrowed("callsite_count"), FluentValue::from(3_i64));
    args
}

const CY_BROKEN: &str = "probe = Welsh { $callsite }";
const CY_CLEAN: &str = "probe = Welsh { $callsite_count }";
const EN_CLEAN: &str = "probe = English { $callsite_count }";

#[test]
fn masked_secondary_formatting_failure_is_observable() {
    let localizer = fixture_localizer("cy", &[("cy", CY_BROKEN), ("en-GB", EN_CLEAN)]);
    let args = callsite_arguments();

    let (result, observed) = message_with_observer(&localizer, "probe", &args);
    let rendered = result.expect("the en-GB fallback should render");

    assert_eq!(
        normalize_fluent_output(rendered),
        "English 3",
        "the fallback text should render unchanged"
    );
    assert_eq!(
        observed.len(),
        1,
        "the Welsh failure should be observed once"
    );
    let failure = observed
        .first()
        .expect("the Welsh failure should be observed");
    assert_eq!(failure.key, "probe", "the event should name the key");
    assert_eq!(failure.locale, "cy", "the event should name the locale");
    assert!(
        failure
            .errors
            .iter()
            .any(|error| error.contains("Unknown variable: $callsite")),
        "the event should name `$callsite`, found {:?}",
        failure.errors
    );
}

#[test]
fn clean_secondary_locale_records_no_failure() {
    let localizer = fixture_localizer("cy", &[("cy", CY_CLEAN), ("en-GB", EN_CLEAN)]);
    let args = callsite_arguments();

    let (result, observed) = message_with_observer(&localizer, "probe", &args);
    let rendered = result.expect("the Welsh pattern should render");

    assert_eq!(
        normalize_fluent_output(rendered),
        "Welsh 3",
        "the requested locale should win"
    );
    assert!(
        observed.is_empty(),
        "a clean locale should not notify the observer"
    );
}

#[test]
fn missing_secondary_message_falls_back_without_an_event() {
    let localizer = fixture_localizer("cy", &[("cy", "other = Welsh"), ("en-GB", EN_CLEAN)]);
    let args = callsite_arguments();

    let (result, observed) = message_with_observer(&localizer, "probe", &args);

    assert_eq!(
        normalize_fluent_output(result.expect("the fallback should render")),
        "English 3",
        "the fallback text should render"
    );
    assert!(
        observed.is_empty(),
        "a missing message is not a formatting failure"
    );
}

#[test]
fn missing_secondary_attribute_falls_back_without_an_event() {
    let english =
        "probe = English { $callsite_count }\n    .note = English note { $callsite_count }";
    let localizer = fixture_localizer("cy", &[("cy", CY_CLEAN), ("en-GB", english)]);
    let args = callsite_arguments();
    let mut observed = Vec::new();

    let result = localizer.attribute_with_args_observed(
        LookupTarget::attribute("probe", "note"),
        &args,
        &mut |failure| {
            observed.push(failure.locale.to_owned());
        },
    );

    assert_eq!(
        normalize_fluent_output(result.expect("the fallback attribute should render")),
        "English note 3",
        "the fallback attribute should render"
    );
    assert!(
        observed.is_empty(),
        "a missing attribute is not a formatting failure"
    );
}

#[test]
fn formatting_failures_in_both_locales_report_the_requested_locale() {
    let english = "probe = English { $other }";
    let localizer = fixture_localizer("cy", &[("cy", CY_BROKEN), ("en-GB", english)]);

    let (result, observed) = message_with_observer(&localizer, "probe", &Arguments::default());

    match result.expect_err("both locales should fail to format") {
        I18nError::Format {
            key,
            locale,
            errors,
        } => {
            assert_eq!(key, "probe", "the error should name the key");
            assert_eq!(locale, "cy", "the first failure should win");
            assert!(
                errors
                    .iter()
                    .any(|error| error.contains("Unknown variable: $callsite")),
                "the error should name `$callsite`, found {errors:?}"
            );
        }
        other @ I18nError::MissingMessage { .. } => {
            panic!("expected a formatting error, found {other:?}")
        }
    }
    assert_eq!(observed.len(), 2, "both failures should be observed");
}

#[test]
fn formatting_failure_beside_an_absent_fallback_reports_format() {
    let localizer = fixture_localizer("cy", &[("cy", CY_BROKEN), ("en-GB", "other = English")]);

    let (result, _) = message_with_observer(&localizer, "probe", &Arguments::default());

    match result.expect_err("the Welsh pattern should fail to format") {
        I18nError::Format { locale, errors, .. } => {
            assert_eq!(locale, "cy", "the failure should name the Welsh locale");
            assert!(
                !errors.is_empty(),
                "the error should retain Fluent's explanation"
            );
        }
        other @ I18nError::MissingMessage { .. } => {
            panic!("expected a formatting error, found {other:?}")
        }
    }
}

#[test]
fn absence_everywhere_reports_a_missing_message() {
    let localizer = fixture_localizer(
        "cy",
        &[("cy", "other = Welsh"), ("en-GB", "other = English")],
    );

    let (result, _) = message_with_observer(&localizer, "probe", &Arguments::default());

    match result.expect_err("the key is absent from both locales") {
        I18nError::MissingMessage { key, locale } => {
            assert_eq!(key, "probe", "the error should name the key");
            assert_eq!(locale, "cy", "the error should name the requested locale");
        }
        other @ I18nError::Format { .. } => {
            panic!("expected a missing message error, found {other:?}")
        }
    }
}

#[test]
fn render_without_fallback_does_not_use_english() {
    let localizer = fixture_localizer("cy", &[("cy", "other = Welsh"), ("en-GB", EN_CLEAN)]);

    let error = render_without_fallback(&localizer, "probe", None)
        .expect_err("the Welsh locale does not define `probe`");

    assert!(
        matches!(error, I18nError::MissingMessage { .. }),
        "the helper must not fall back to en-GB, found {error:?}"
    );
}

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
