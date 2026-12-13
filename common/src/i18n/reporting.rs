//! Collect masked formatting failures for the safe localization helpers.
//!
//! The safe helpers must keep returning usable fallback text, yet a translation
//! that fails to format but is rescued by `en-GB` must not disappear. This
//! adapter implements [`BundleLookup`] over a [`Localizer`], logs and records
//! every formatting failure it observes, and renders one bounded report for the
//! caller's bug reporter.

use std::{cell::RefCell, collections::BTreeSet};

use super::{
    Arguments,
    AttrKey,
    BundleLookup,
    I18nError,
    Localizer,
    MessageKey,
    lookup::{FormattingFailure, LookupTarget, log_formatting_failure},
};

/// Maximum number of distinct Fluent errors named in one report.
const MAX_REPORTED_ERRORS: usize = 4;

/// One formatting failure captured during a safe resolution.
#[derive(Clone, Debug)]
pub(crate) struct ReportedFailure {
    locale: String,
    errors: Vec<String>,
}

impl ReportedFailure {
    /// Capture an observer event before its borrowed strings expire.
    fn from_failure(event: &FormattingFailure<'_>) -> Self {
        Self {
            locale: event.locale.to_owned(),
            errors: event.errors.to_vec(),
        }
    }
}

/// Lookup adapter that records formatting failures while resolving.
///
/// Only *formatting* failures reach the observer; an absent key never does. A
/// masked failure therefore means a catalogue entry exists but cannot format,
/// which is exactly the case the warning and report exist for.
pub(crate) struct ObservedLookup<'a> {
    localizer: &'a Localizer,
    failures: RefCell<Vec<ReportedFailure>>,
}

impl<'a> ObservedLookup<'a> {
    /// Wrap `localizer` so every observed formatting failure is retained.
    pub(crate) const fn new(localizer: &'a Localizer) -> Self {
        Self {
            localizer,
            failures: RefCell::new(Vec::new()),
        }
    }

    /// Consume the adapter, yielding the failures it recorded.
    ///
    /// Each failure was already logged as it was observed, so this only hands
    /// the reports to the caller.
    pub(crate) fn into_masked_report(self) -> Vec<ReportedFailure> { self.failures.into_inner() }

    /// Record one observer event and log it immediately.
    ///
    /// The safe helpers replace the localizer's default logging observer with
    /// this collector, so the warning must be emitted here as well; otherwise
    /// a production caller that passes `noop_reporter` would see neither the
    /// warning nor a report.
    fn record(&self, event: &FormattingFailure<'_>) {
        log_formatting_failure(event);
        self.failures
            .borrow_mut()
            .push(ReportedFailure::from_failure(event));
    }
}

impl BundleLookup for ObservedLookup<'_> {
    fn message(&self, key: MessageKey<'_>, args: &Arguments<'_>) -> Result<String, I18nError> {
        self.localizer
            .message_with_args_observed(key.as_ref(), args, &mut |failure| self.record(failure))
    }

    fn attribute(
        &self,
        key: MessageKey<'_>,
        attribute: AttrKey<'_>,
        args: &Arguments<'_>,
    ) -> Result<String, I18nError> {
        self.localizer.attribute_with_args_observed(
            LookupTarget::attribute(key.as_ref(), attribute.as_ref()),
            args,
            &mut |failure| self.record(failure),
        )
    }
}

/// Render one bounded report naming the key, failed locales, and Fluent errors.
pub(crate) fn masked_failure_report(
    lint_name: &str,
    key: &str,
    failures: &[ReportedFailure],
) -> String {
    let locales = distinct_locales(failures);
    let errors = bounded_errors(failures);

    format!(
        "Localization formatting error for `{lint_name}` key `{key}` in locale(s) {locales}: \
         {errors}"
    )
}

/// Render one report for a failed resolution, keeping masked failures.
///
/// A lookup can format the primary message with errors, then fail on a later
/// attribute. Reporting only the terminal error would hide the formatting
/// failure the collector already saw, so both causes travel together.
pub(crate) fn failed_resolution_report(
    lint_name: &str,
    key: &str,
    terminal: &str,
    failures: &[ReportedFailure],
) -> String {
    let mut report = format!("Localization error for `{lint_name}` key `{key}`: {terminal}");

    if !failures.is_empty() {
        report.push_str("; ");
        report.push_str(&masked_failure_report(lint_name, key, failures));
    }

    report
}

/// Return the distinct failed locales, sorted and quoted for a report.
fn distinct_locales(failures: &[ReportedFailure]) -> String {
    let locales: BTreeSet<&str> = failures.iter().map(|event| event.locale.as_str()).collect();

    locales
        .into_iter()
        .map(|locale| format!("`{locale}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Return up to [`MAX_REPORTED_ERRORS`] distinct errors with an ellipsis.
fn bounded_errors(failures: &[ReportedFailure]) -> String {
    let mut errors: BTreeSet<&str> = BTreeSet::new();
    for event in failures {
        errors.extend(event.errors.iter().map(String::as_str));
    }

    let total = errors.len();
    let mut reported: Vec<&str> = errors.into_iter().take(MAX_REPORTED_ERRORS).collect();
    if total > reported.len() {
        reported.push("...");
    }

    reported.join("; ")
}
