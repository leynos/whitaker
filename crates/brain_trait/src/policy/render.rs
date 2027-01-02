//! Rendering a finding into diagnostic text.
//!
//! The primary message, the metric note and the help text are the shipped
//! `format_*` functions in `whitaker-common`, reached through the shared Fluent
//! loader so a translation, once it exists, wins and English is the fallback.
//! Three notes are this lint's own: the numeric summary, the decomposition
//! advice and the escalation list. Rendering stays in the policy layer so a
//! snapshot test can pin it without a compiler.
//!
//! Fluent keys are reserved now (`brain_trait` with `.note` and `.help`) so
//! roadmap item 6.6.2 only has to add catalogues.

use whitaker_common::{
    Localizer,
    MessageResolution,
    brain_trait_metrics::{
        TraitMetrics,
        evaluation::{
            BrainTraitDiagnostic,
            BrainTraitDisposition,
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

use crate::policy::{Advice, BrainTraitFinding, Escalation};

/// The lint's name, used for Fluent lookups and log targets.
pub const LINT_NAME: &str = "brain_trait";

/// The Fluent message key whose primary, note and help texts are resolved.
pub const MESSAGE_KEY: MessageKey<'static> = MessageKey::new(LINT_NAME);

/// Everything one emission needs, already rendered.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{
///     Advice,
///     BrainTraitFinding,
///     FindingParts,
///     OrderKey,
///     SourcePosition,
///     render,
/// };
/// use whitaker_common::{
///     Localizer,
///     brain_trait_metrics::{TraitMetricsBuilder, evaluation::BrainTraitDisposition},
/// };
///
/// let mut builder = TraitMetricsBuilder::new("Parser");
/// for index in 0..18 {
///     builder.add_required_method(format!("method_{index}"));
/// }
/// builder.add_default_method("parse_all", 40, false);
/// let finding = BrainTraitFinding::new(FindingParts {
///     handle: 0_u32,
///     order: OrderKey::new("demo::Parser", "Parser", SourcePosition::new(1, 1), 0),
///     metrics: builder.build(),
///     disposition: BrainTraitDisposition::Warn,
///     escalations: Vec::new(),
///     advice: Advice::Disabled,
/// });
///
/// let rendered = render(&finding, &Localizer::new(None));
/// assert!(
///     rendered.primary().contains("CC=40"),
///     "the primary message names the measured CC"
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
/// The notes are: the metric explanation, the numeric summary (total items,
/// implementor burden and the CC when the primary omitted it), the
/// decomposition advice (or the reason there is none), and — for a denied
/// finding — the escalation threshold. A passing finding never reaches this
/// function: `finalize` reports only reportable subjects.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{
///     Advice,
///     BrainTraitFinding,
///     Escalation,
///     FindingParts,
///     OrderKey,
///     SourcePosition,
///     render,
/// };
/// use whitaker_common::{
///     Localizer,
///     brain_trait_metrics::{TraitMetricsBuilder, evaluation::BrainTraitDisposition},
/// };
///
/// let mut builder = TraitMetricsBuilder::new("Hub");
/// for index in 0..30 {
///     builder.add_required_method(format!("method_{index}"));
/// }
/// let finding = BrainTraitFinding::new(FindingParts {
///     handle: 0_u32,
///     order: OrderKey::new("demo::Hub", "Hub", SourcePosition::new(1, 1), 0),
///     metrics: builder.build(),
///     disposition: BrainTraitDisposition::Deny,
///     escalations: vec![Escalation::Methods {
///         threshold: 30,
///         observed: 30,
///     }],
///     advice: Advice::Disabled,
/// });
///
/// let rendered = render(&finding, &Localizer::new(None));
/// let escalation = rendered
///     .notes()
///     .iter()
///     .find(|note| note.contains("methods_deny"))
///     .expect("denied findings name their escalation");
/// assert!(
///     escalation.contains("30 methods >= 30"),
///     "the escalation note names the observed count and the threshold"
/// );
/// ```
#[must_use]
pub fn render<H>(finding: &BrainTraitFinding<H>, localizer: &Localizer) -> RenderedDiagnostic {
    let diagnostic = BrainTraitDiagnostic::new(&finding.metrics, finding.disposition);
    let messages = resolve_messages(&diagnostic, localizer);

    let mut notes = vec![messages.note().to_owned(), numeric_note(&diagnostic)];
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
    diagnostic: &BrainTraitDiagnostic,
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

/// Build the numeric summary note.
///
/// The shipped primary omits the default-method CC sum when it is zero and
/// never names the total item count; the shipped note omits the burden when
/// there are no required methods and gives no numbers. This note supplies
/// those values so every finding names the full measurement.
fn numeric_note(diagnostic: &BrainTraitDiagnostic) -> String {
    let items = diagnostic.total_item_count();
    let burden = diagnostic.implementor_burden();
    if diagnostic.default_method_cc_sum() > 0 {
        format!(
            "This trait has {items} total items and an implementor burden of {burden} required \
             methods."
        )
    } else {
        format!(
            "This trait has {items} total items, an implementor burden of {burden} required \
             methods, and default method complexity CC=0."
        )
    }
}

/// Build the decomposition note for one advice value.
fn advice_note(diagnostic: &BrainTraitDiagnostic, advice: &Advice) -> Option<String> {
    match advice {
        Advice::Suggestions(suggestions) => format_decomposition_note(diagnostic, suggestions),
        Advice::OmittedTooManyMethods { methods, cap } => Some(format!(
            "Decomposition advice omitted: `{}` has {methods} methods, more than \
             `max_methods_for_advice` ({cap}).",
            diagnostic.trait_name(),
        )),
        Advice::Unavailable(error) => Some(format!(
            "Decomposition advice unavailable: {error}. Please report this as a bug."
        )),
        Advice::Disabled => None,
    }
}

/// Build the escalation note naming the reached `methods_deny` limit.
fn escalation_note(escalations: &[Escalation]) -> String {
    let conditions: Vec<String> = escalations.iter().map(|e| e.describe()).collect();
    format!(
        "This trait also reaches the escalation threshold: {} (`methods_deny`).",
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
/// use brain_trait::policy::Advice;
/// use whitaker_common::brain_trait_metrics::{
///     TraitMetricsBuilder,
///     evaluation::BrainTraitDisposition,
/// };
///
/// let mut builder = TraitMetricsBuilder::new("Wide");
/// builder.add_default_method("a", 1, false);
/// let metrics = builder.build();
///
/// let note = brain_trait::policy::advice_note_for(
///     &metrics,
///     &Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
///     BrainTraitDisposition::Warn,
/// );
/// assert!(
///     note.expect("an omitted cap has a note")
///         .contains("4 methods"),
///     "the note names the method count"
/// );
/// ```
#[must_use]
pub fn advice_note_for(
    metrics: &TraitMetrics,
    advice: &Advice,
    disposition: BrainTraitDisposition,
) -> Option<String> {
    let diagnostic = BrainTraitDiagnostic::new(metrics, disposition);
    advice_note(&diagnostic, advice)
}

#[cfg(test)]
#[path = "tests/render.rs"]
mod tests;
