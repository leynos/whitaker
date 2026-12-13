//! Rendering a finding into diagnostic text.
//!
//! The primary message, the metric note and the help text are the shipped
//! `format_*` functions in `whitaker-common`, reached through the shared Fluent
//! loader so a translation, once it exists, wins and English is the fallback.
//! Two notes are this lint's own: the decomposition advice and the escalation
//! list. Rendering stays in the policy layer so a snapshot test can pin it
//! without a compiler.
//!
//! Fluent keys are reserved now (`brain_type` with `.note` and `.help`) so
//! roadmap item 6.6.2 only has to add catalogues.

use whitaker_common::{
    Localizer,
    MessageResolution,
    brain_type_metrics::{
        TypeMetrics,
        evaluation::{
            BrainTypeDiagnostic,
            format_decomposition_note,
            format_help,
            format_note,
            format_primary_message,
        },
    },
    i18n::{DiagnosticMessageSet, MessageKey},
    noop_reporter,
    safe_resolve_message_set,
};

use crate::policy::{Advice, BrainTypeFinding, Escalation};

/// The lint's name, used for Fluent lookups and log targets.
pub const LINT_NAME: &str = "brain_type";

/// The Fluent message key whose primary, note and help texts are resolved.
pub const MESSAGE_KEY: MessageKey<'static> = MessageKey::new(LINT_NAME);

/// Everything one emission needs, already rendered.
///
/// # Examples
///
/// ```
/// use brain_type::policy::{
///     Advice,
///     BrainTypeFinding,
///     FindingParts,
///     OrderKey,
///     SourcePosition,
///     render,
/// };
/// use whitaker_common::{
///     Localizer,
///     brain_type_metrics::{TypeMetricsBuilder, evaluation::BrainTypeDisposition},
/// };
///
/// let mut builder = TypeMetricsBuilder::new("Parser", 25, 80);
/// builder.add_method("parse_all", 31, 96);
/// builder.set_lcom4(2);
/// builder.set_foreign_reach(0);
/// let finding = BrainTypeFinding::new(FindingParts {
///     handle: 0_u32,
///     order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(1, 1), 0),
///     metrics: builder.build(),
///     disposition: BrainTypeDisposition::Warn,
///     escalations: Vec::new(),
///     advice: Advice::Disabled,
/// });
///
/// let rendered = render(&finding, &Localizer::new(None));
/// assert!(
///     rendered.primary().contains("WMC=31"),
///     "the primary message names the measured WMC"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderedDiagnostic {
    primary: String,
    notes: Vec<String>,
    help: String,
}

impl RenderedDiagnostic {
    /// Return the primary message.
    #[must_use]
    pub fn primary(&self) -> &str { &self.primary }

    /// Return the notes in emission order.
    #[must_use]
    pub fn notes(&self) -> &[String] { &self.notes }

    /// Return the help text.
    #[must_use]
    pub fn help(&self) -> &str { &self.help }
}

/// Render one finding into its primary message, notes and help text.
///
/// The notes are: the metric explanation, the decomposition advice (or the
/// reason there is none), and — for a denied finding — the escalation list.
/// A passing finding never reaches this function: `finalize` reports only
/// reportable subjects.
///
/// # Examples
///
/// ```
/// use brain_type::policy::{
///     Advice,
///     BrainTypeFinding,
///     Escalation,
///     FindingParts,
///     OrderKey,
///     SourcePosition,
///     render,
/// };
/// use whitaker_common::{
///     Localizer,
///     brain_type_metrics::{TypeMetricsBuilder, evaluation::BrainTypeDisposition},
/// };
///
/// let mut builder = TypeMetricsBuilder::new("Hub", 25, 80);
/// for _ in 0..12 {
///     builder.add_method("step", 9, 10);
/// }
/// builder.set_lcom4(1);
/// builder.set_foreign_reach(0);
/// let finding = BrainTypeFinding::new(FindingParts {
///     handle: 0_u32,
///     order: OrderKey::new("demo::Hub", "Hub", SourcePosition::new(1, 1), 0),
///     metrics: builder.build(),
///     disposition: BrainTypeDisposition::Deny,
///     escalations: vec![Escalation::Wmc {
///         threshold: 100,
///         observed: 108,
///     }],
///     advice: Advice::Disabled,
/// });
///
/// let rendered = render(&finding, &Localizer::new(None));
/// let escalation = rendered
///     .notes()
///     .iter()
///     .find(|note| note.contains("WMC >= 100"))
///     .expect("denied findings name their escalation");
/// assert!(
///     escalation.contains("108"),
///     "the escalation note names the observed WMC"
/// );
/// ```
#[must_use]
pub fn render<H>(finding: &BrainTypeFinding<H>, localizer: &Localizer) -> RenderedDiagnostic {
    let diagnostic = BrainTypeDiagnostic::new(&finding.metrics, finding.disposition);
    let messages = resolve_messages(&diagnostic, localizer);

    let mut notes = vec![messages.note().to_owned()];
    if let Some(advice) = advice_note(&diagnostic, &finding.advice) {
        notes.push(advice);
    }
    if !finding.escalations.is_empty() {
        notes.push(escalation_note(&finding.escalations));
    }

    RenderedDiagnostic {
        primary: messages.primary().to_owned(),
        notes,
        help: messages.help().to_owned(),
    }
}

/// Resolve the primary, note and help texts, falling back to the shipped prose.
fn resolve_messages(
    diagnostic: &BrainTypeDiagnostic,
    localizer: &Localizer,
) -> DiagnosticMessageSet {
    let args = whitaker_common::Arguments::default();
    let resolution = MessageResolution {
        lint_name: LINT_NAME,
        key: MESSAGE_KEY,
        args: &args,
    };

    safe_resolve_message_set(localizer, resolution, noop_reporter, || {
        DiagnosticMessageSet::new(
            format_primary_message(diagnostic),
            format_note(diagnostic),
            format_help(diagnostic),
        )
    })
}

/// Build the decomposition note for one advice value.
fn advice_note(diagnostic: &BrainTypeDiagnostic, advice: &Advice) -> Option<String> {
    match advice {
        Advice::Suggestions(suggestions) => format_decomposition_note(diagnostic, suggestions),
        Advice::OmittedTooManyMethods { methods, cap } => Some(format!(
            "Decomposition advice omitted: `{}` has {methods} methods, more than \
             `max_methods_for_advice` ({cap}).",
            diagnostic.type_name(),
        )),
        Advice::Unavailable(error) => Some(format!(
            "Decomposition advice unavailable: {error}. Please report this as a bug."
        )),
        Advice::Disabled => None,
    }
}

/// Build the escalation note naming each deny condition that fired.
fn escalation_note(escalations: &[Escalation]) -> String {
    let conditions: Vec<String> = escalations.iter().map(|e| e.describe()).collect();
    format!(
        "This type also exceeds the escalation thresholds: {}.",
        conditions.join("; "),
    )
}

/// Render the decomposition note for a finding, if any.
///
/// Exposed so a snapshot test can assert the note's exact text without
/// repeating the fallback logic.
///
/// # Examples
///
/// ```
/// use brain_type::policy::Advice;
/// use whitaker_common::brain_type_metrics::{
///     TypeMetricsBuilder,
///     evaluation::BrainTypeDisposition,
/// };
///
/// let mut builder = TypeMetricsBuilder::new("Wide", 25, 80);
/// builder.add_method("a", 1, 1);
/// let metrics = builder.build();
///
/// let note = brain_type::policy::advice_note_for(
///     &metrics,
///     &Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
///     BrainTypeDisposition::Warn,
/// );
/// assert!(
///     note.expect("an omitted cap has a note")
///         .contains("4 methods"),
///     "the note names the method count"
/// );
/// ```
#[must_use]
pub fn advice_note_for(
    metrics: &TypeMetrics,
    advice: &Advice,
    disposition: whitaker_common::brain_type_metrics::evaluation::BrainTypeDisposition,
) -> Option<String> {
    let diagnostic = BrainTypeDiagnostic::new(metrics, disposition);
    advice_note(&diagnostic, advice)
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
