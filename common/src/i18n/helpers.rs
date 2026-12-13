//! Helper functions for localization workflows.
//!
//! This module provides high-level conveniences for constructing localizers,
//! rendering locale-aware phrases, and safely resolving diagnostic messages and
//! labels with fallback support.

use std::env;

use log::debug;

use super::{
    Arguments,
    AttrKey,
    BundleLookup,
    DiagnosticMessageSet,
    Localizer,
    MessageKey,
    normalize_fluent_output,
    reporting::{ObservedLookup, failed_resolution_report, masked_failure_report},
    resolve_localizer,
    resolve_message_set,
};

/// Construct a [`Localizer`] for `lint_name` using workspace configuration.
///
/// The helper inspects `DYLINT_LOCALE` and the optional configuration locale,
/// logging the chosen source before returning the resolved [`Localizer`].
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::get_localizer_for_lint;
///
/// let localizer = get_localizer_for_lint("demo-lint", None);
/// assert_eq!(localizer.locale(), "en-GB");
/// ```
#[must_use]
pub fn get_localizer_for_lint(lint_name: &str, configuration_locale: Option<&str>) -> Localizer {
    let environment_locale =
        env::var_os("DYLINT_LOCALE").and_then(|value| value.into_string().ok());
    get_localizer_for_lint_with_environment(lint_name, configuration_locale, environment_locale)
}

/// Construct a [`Localizer`] given the `DYLINT_LOCALE` value the caller read.
///
/// This is [`get_localizer_for_lint`] with the environment lookup done by the
/// caller, so tests can exercise every precedence case without changing the
/// process environment. Production code should call
/// [`get_localizer_for_lint`].
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::get_localizer_for_lint_with_environment;
///
/// let localizer =
///     get_localizer_for_lint_with_environment("demo-lint", None, Some("cy".to_owned()));
/// assert_eq!(localizer.locale(), "cy");
/// ```
#[must_use]
pub fn get_localizer_for_lint_with_environment(
    lint_name: &str,
    configuration_locale: Option<&str>,
    environment_locale: Option<String>,
) -> Localizer {
    let selection = resolve_localizer(None, environment_locale, configuration_locale);

    selection.log_outcome(lint_name);
    selection.into_localizer()
}

/// Render a locale-aware description of the number of predicate branches.
///
/// Welsh and Scottish Gaelic require bespoke noun mutations, so the helper
/// centralizes those rules for reuse across diagnostics, UI tests, and
/// localization suites.
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::branch_phrase;
///
/// assert_eq!(branch_phrase("en-GB", 2), "2 branches");
/// assert_eq!(branch_phrase("cy", 3), "tair cangen");
/// assert_eq!(branch_phrase("gd", 1), "1 meur");
/// ```
#[must_use]
pub fn branch_phrase(locale: &str, branches: usize) -> String {
    match locale.split_once('-').map_or(locale, |(lang, _)| lang) {
        "cy" => welsh_branch_phrase(branches),
        "gd" => gaelic_branch_phrase(branches),
        _ => english_branch_phrase(branches),
    }
}

fn english_branch_phrase(branches: usize) -> String {
    match branches {
        1 => String::from("1 branch"),
        _ => format!("{branches} branches"),
    }
}

fn gaelic_branch_phrase(branches: usize) -> String {
    match branches {
        1 => String::from("1 meur"),
        _ => format!("{branches} meuran"),
    }
}

fn welsh_branch_phrase(branches: usize) -> String {
    match branches {
        0 => String::from("dim canghennau"),
        1 => String::from("un gangen"),
        2 => String::from("dwy gangen"),
        3 => String::from("tair cangen"),
        6 => String::from("chwe changen"),
        4 | 5 => format!("{branches} cangen"),
        _ => format!("{branches} canghennau"),
    }
}

/// Report localization failures by discarding the message.
///
/// Use this helper with [`safe_resolve_message_set`] when a lint only needs
/// deterministic fallback strings and does not want to surface missing
/// localization details as bug reports.
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::{
///     Arguments,
///     DiagnosticMessageSet,
///     Localizer,
///     MessageKey,
///     MessageResolution,
///     noop_reporter,
///     safe_resolve_message_set,
/// };
///
/// let localizer = Localizer::new(Some("en-GB"));
/// let args: Arguments<'static> = Arguments::default();
/// let resolution = MessageResolution {
///     lint_name: "demo-lint",
///     key: MessageKey::new("missing-key"),
///     args: &args,
/// };
/// let fallback = DiagnosticMessageSet::new(
///     "Fallback primary".into(),
///     "Fallback note".into(),
///     "Fallback help".into(),
/// );
///
/// let messages = safe_resolve_message_set(&localizer, resolution, noop_reporter, || fallback);
/// assert_eq!(messages.primary(), "Fallback primary");
/// ```
pub fn noop_reporter(_message: String) {}

/// Resolve a diagnostic message set while logging localization failures.
///
/// When lookups fail the helper invokes the supplied bug reporter, records the
/// failure in the lint's debug log, and returns deterministic fallback
/// messages. A formatting failure that a later locale or attribute masks is
/// reported once even when the localized text is returned unchanged. When
/// resolution ultimately fails, the single report includes the terminal error
/// and every formatting failure collected before it.
///
/// # Examples
///
/// ```
/// use std::borrow::Cow;
///
/// use whitaker_common::i18n::{
///     Arguments,
///     DiagnosticMessageSet,
///     FluentValue,
///     Localizer,
///     MessageKey,
///     MessageResolution,
///     safe_resolve_message_set,
///     testing::RecordingEmitter,
/// };
///
/// let mut args: Arguments<'static> = Arguments::default();
/// args.insert(Cow::Borrowed("subject"), FluentValue::from("demo"));
///
/// let resolution = MessageResolution {
///     lint_name: "demo-lint",
///     key: MessageKey::new("missing-key"),
///     args: &args,
/// };
/// let fallback = DiagnosticMessageSet::new(
///     "Fallback primary".into(),
///     "Fallback note".into(),
///     "Fallback help".into(),
/// );
/// let localizer = Localizer::new(Some("en-GB"));
/// let emitter = RecordingEmitter::default();
///
/// let messages = safe_resolve_message_set(
///     &localizer,
///     resolution,
///     |message| emitter.record(message),
///     || fallback.clone(),
/// );
///
/// assert_eq!(messages.primary(), "Fallback primary");
/// let recorded = emitter.recorded_messages();
/// assert!(recorded[0].contains("missing-key"));
/// ```
#[must_use]
pub fn safe_resolve_message_set(
    localizer: &Localizer,
    resolution: MessageResolution<'_>,
    report_bug: impl FnOnce(String),
    fallback: impl FnOnce() -> DiagnosticMessageSet,
) -> DiagnosticMessageSet {
    let lookup = ObservedLookup::new(localizer);
    let outcome = resolve_message_set(&lookup, resolution.key, resolution.args);
    let failures = lookup.into_masked_report();

    match outcome {
        Ok(messages) => {
            if !failures.is_empty() {
                report_bug(masked_failure_report(
                    resolution.lint_name,
                    resolution.key.as_ref(),
                    &failures,
                ));
            }
            messages.strip_isolating_marks()
        }
        Err(error) => {
            debug!(
                target: resolution.lint_name,
                "localization error for key `{}` in locale `{}`: {error}; using fallback",
                resolution.key,
                localizer.locale(),
            );

            report_bug(failed_resolution_report(
                resolution.lint_name,
                resolution.key.as_ref(),
                &error.to_string(),
                &failures,
            ));

            fallback().strip_isolating_marks()
        }
    }
}

/// Resolve one localized diagnostic attribute with deterministic fallback.
///
/// A lookup failure is logged and passed to `report_bug`; a formatting failure
/// masked by the `en-GB` fallback is reported once while the localized label is
/// returned. A terminal failure's report also includes any formatting failures
/// collected before it. The fallback is normalized using the same Fluent output
/// policy as a successful result. The lint supplies its own fallback wording
/// because that text belongs to the diagnostic it owns.
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::{
///     Arguments,
///     AttrKey,
///     LabelResolution,
///     Localizer,
///     MessageKey,
///     MessageResolution,
///     noop_reporter,
///     safe_resolve_label,
/// };
///
/// let args: Arguments<'static> = Arguments::default();
/// let resolution = MessageResolution {
///     lint_name: "demo-lint",
///     key: MessageKey::new("missing-key"),
///     args: &args,
/// };
/// let label = safe_resolve_label(
///     &Localizer::new(Some("en-GB")),
///     LabelResolution {
///         message: resolution,
///         attribute: AttrKey::new("label"),
///     },
///     noop_reporter,
///     || String::from("Fallback label"),
/// );
/// assert_eq!(label, "Fallback label");
/// ```
#[must_use]
pub fn safe_resolve_label(
    localizer: &Localizer,
    resolution: LabelResolution<'_>,
    report_bug: impl FnOnce(String),
    fallback: impl FnOnce() -> String,
) -> String {
    let message = resolution.message;
    let attribute = resolution.attribute;
    let lookup_key = format!("{}.{}", message.key, attribute);
    let lookup = ObservedLookup::new(localizer);
    let outcome = BundleLookup::attribute(&lookup, message.key, attribute, message.args);
    let failures = lookup.into_masked_report();

    match outcome {
        Ok(label) => {
            if !failures.is_empty() {
                report_bug(masked_failure_report(
                    message.lint_name,
                    &lookup_key,
                    &failures,
                ));
            }
            normalize_fluent_output(label)
        }
        Err(error) => {
            debug!(
                target: message.lint_name,
                "localization error for key `{}` attribute `{}` in locale `{}`: {error}; using fallback",
                message.key,
                attribute,
                localizer.locale(),
            );

            report_bug(failed_resolution_report(
                message.lint_name,
                &lookup_key,
                &error.to_string(),
                &failures,
            ));

            normalize_fluent_output(fallback())
        }
    }
}

/// Parameters supplied to [`safe_resolve_message_set`] and [`LabelResolution`].
#[derive(Clone, Copy)]
pub struct MessageResolution<'a> {
    /// Target lint identifier used for logging and error context.
    pub lint_name: &'a str,
    /// Fluent message key describing the diagnostic entry point.
    pub key: MessageKey<'a>,
    /// Fluent argument map supplied to the lookup.
    pub args: &'a Arguments<'a>,
}

/// Message context and attribute to resolve for one diagnostic label.
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::{
///     Arguments,
///     AttrKey,
///     LabelResolution,
///     MessageKey,
///     MessageResolution,
/// };
/// let args = Arguments::default();
/// let label = LabelResolution {
///     message: MessageResolution {
///         lint_name: "demo",
///         key: MessageKey::new("demo"),
///         args: &args,
///     },
///     attribute: AttrKey::new("label"),
/// };
/// assert_eq!(label.attribute.as_ref(), "label");
/// ```
#[derive(Clone, Copy)]
pub struct LabelResolution<'a> {
    /// Lint identity, message key, and interpolation arguments.
    pub message: MessageResolution<'a>,
    /// Attribute containing the label text.
    pub attribute: AttrKey<'a>,
}
