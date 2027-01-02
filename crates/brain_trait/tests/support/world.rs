//! The behaviour-test world, the recording capture fake, and text helpers.
//!
//! The world holds the configuration and subjects a scenario describes; the
//! fake supplies the per-default complexity the scenario asked for, so every
//! assertion runs the real policy core with an injected capture port.

use std::cell::RefCell;

use brain_trait::policy::{
    Advice,
    BrainTraitConfig,
    BrainTraitSettings,
    CapturedMethod,
    DeepCapture,
    PhaseOneItem,
    RenderedDiagnostic,
};
use whitaker_common::{
    brain_trait_metrics::{TraitMetrics, evaluation::BrainTraitDisposition},
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfileBuilder,
};

/// The disposition a scenario expects, parsed from the feature text.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ExpectedDisposition {
    Warn,
    Deny,
}

impl std::str::FromStr for ExpectedDisposition {
    type Err = String;

    /// Parse the expected disposition from the feature text.
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim_matches('"') {
            "warn" => Ok(Self::Warn),
            "deny" => Ok(Self::Deny),
            other => Err(format!("unknown disposition {other}")),
        }
    }
}

/// One default method the scenario describes.
#[derive(Clone, Debug)]
pub(crate) struct DefaultSpec {
    pub(crate) name: String,
    pub(crate) complexity: usize,
    pub(crate) generated: bool,
}

/// A trait the scenario asks to be captured and finalized.
#[derive(Clone, Debug)]
pub(crate) struct SubjectSpec {
    pub(crate) def_path: String,
    pub(crate) crate_name: String,
    pub(crate) name: String,
    pub(crate) required: usize,
    pub(crate) defaults: Vec<DefaultSpec>,
    pub(crate) associated_types: usize,
    pub(crate) associated_consts: usize,
}

impl SubjectSpec {
    /// Count the eligible methods: non-generated required and default methods.
    pub(crate) fn eligible_method_count(&self) -> usize {
        self.required
            + self
                .defaults
                .iter()
                .filter(|method| !method.generated)
                .count()
    }
}

/// One finding as the assertions see it.
#[derive(Clone, Debug)]
pub(crate) struct FindingView {
    pub(crate) name: String,
    pub(crate) def_path: String,
    pub(crate) disposition: BrainTraitDisposition,
    pub(crate) metrics: TraitMetrics,
    pub(crate) rendered: RenderedDiagnostic,
    pub(crate) advice: Advice,
}

/// The world one scenario mutates.
#[derive(Default)]
pub(crate) struct PolicyWorld {
    pub(crate) settings: Option<BrainTraitSettings>,
    pub(crate) subjects: Vec<SubjectSpec>,
    pub(crate) findings: Vec<FindingView>,
    pub(crate) gate_results: Vec<(String, bool)>,
    pub(crate) capture_calls: usize,
}

impl PolicyWorld {
    /// Borrow the established settings.
    pub(crate) fn settings(&self) -> &BrainTraitSettings {
        let Some(settings) = self.settings.as_ref() else {
            panic!("a configuration should be established before finalizing")
        };
        settings
    }

    /// Install a configuration built from the shipped defaults.
    pub(crate) fn set_settings(&mut self, configure: impl FnOnce(&mut BrainTraitConfig)) {
        let mut config = BrainTraitConfig::default();
        configure(&mut config);
        self.settings = Some(config.into_settings());
    }

    /// Push a subject and return its index.
    pub(crate) fn push_subject(&mut self, subject: SubjectSpec) -> usize {
        self.subjects.push(subject);
        self.subjects.len().saturating_sub(1)
    }

    /// Borrow the subject named `name`, failing when absent.
    pub(crate) fn subject_mut(&mut self, name: &str) -> &mut SubjectSpec {
        let Some(subject) = self
            .subjects
            .iter_mut()
            .find(|subject| subject.name == name)
        else {
            panic!("a subject named {name} should have been established");
        };
        subject
    }

    /// Return the recorded gate outcome for `name`, failing when absent.
    pub(crate) fn gate_for(&self, name: &str) -> bool {
        self.gate_results
            .iter()
            .find(|(subject, _)| subject == name)
            .map_or_else(
                || panic!("no gate outcome was recorded for {name}"),
                |(_, admitted)| *admitted,
            )
    }
}

/// The shared behaviour-test world handle.
pub(crate) type World = RefCell<PolicyWorld>;

/// The capture fake: reports each default method's configured complexity.
pub(crate) struct ScenarioCapture {
    pub(crate) complexities: Vec<(String, usize)>,
    pub(crate) calls: usize,
}

impl DeepCapture<u32> for ScenarioCapture {
    /// Capture one method with the scenario's complexity, or zero.
    fn capture_method(
        &mut self,
        _subject: &u32,
        item: &PhaseOneItem,
        _foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        self.calls = self.calls.saturating_add(1);
        let complexity = self
            .complexities
            .iter()
            .find(|(name, _)| *name == item.name)
            .map_or(0, |(_, cc)| *cc);
        let mut profile = MethodProfileBuilder::new(item.name.clone());
        profile.record_accessed_field(item.name.clone());
        CapturedMethod::new(complexity, profile.build())
    }
}

/// Strip the surrounding double quotes a Gherkin string parameter carries.
pub(crate) fn unquote(text: &str) -> String { text.trim().trim_matches('"').trim().to_owned() }

/// Return the last `::`-separated segment of a definition path.
pub(crate) fn last_segment(path: &str) -> String {
    path.rsplit("::").next().unwrap_or(path).to_owned()
}

/// Split a list on commas, trimming whitespace around each part.
pub(crate) fn split_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}
