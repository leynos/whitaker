//! The behaviour-test world, the recording capture fake, and text helpers.
//!
//! The world holds the configuration and subjects a scenario describes; the
//! fake supplies the per-method complexities and cohesion groups the scenario
//! asked for, so every assertion runs the real policy core.

use std::{cell::RefCell, collections::BTreeSet};

use brain_type::policy::{
    Advice,
    BrainTypeConfig,
    BrainTypeSettings,
    CapturedMethod,
    DeepCapture,
    PhaseOneMethod,
    RenderedDiagnostic,
};
use whitaker_common::{
    brain_type_metrics::{ForeignReferenceSet, TypeMetrics, evaluation::BrainTypeDisposition},
    decomposition_advice::MethodProfileBuilder,
    lcom4::MethodInfo,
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

/// One method the scenario describes.
#[derive(Clone, Debug)]
pub(crate) struct MethodSpec {
    pub(crate) name: String,
    pub(crate) complexity: usize,
    pub(crate) lines: usize,
}

/// A subject the scenario asks to be captured and finalized.
#[derive(Clone, Debug)]
pub(crate) struct SubjectSpec {
    pub(crate) def_path: String,
    pub(crate) name: String,
    pub(crate) methods: Vec<MethodSpec>,
}

/// One finding as the assertions see it.
#[derive(Clone, Debug)]
pub(crate) struct FindingView {
    pub(crate) name: String,
    pub(crate) def_path: String,
    pub(crate) disposition: BrainTypeDisposition,
    pub(crate) metrics: TypeMetrics,
    pub(crate) rendered: RenderedDiagnostic,
    pub(crate) advice: Advice,
}

/// The world one scenario mutates.
#[derive(Default)]
pub(crate) struct PolicyWorld {
    pub(crate) settings: Option<BrainTypeSettings>,
    pub(crate) subjects: Vec<SubjectSpec>,
    pub(crate) lcom4: usize,
    pub(crate) findings: Vec<FindingView>,
    pub(crate) final_gate: Option<bool>,
}

impl PolicyWorld {
    /// Borrow the established settings.
    pub(crate) fn settings(&self) -> &BrainTypeSettings {
        let Some(settings) = self.settings.as_ref() else {
            panic!("a configuration should be established before finalizing")
        };
        settings
    }

    /// Install a configuration built from the shipped defaults.
    pub(crate) fn set_settings(&mut self, configure: impl FnOnce(&mut BrainTypeConfig)) {
        let mut config = BrainTypeConfig::default();
        configure(&mut config);
        self.settings = Some(config.into_settings());
    }

    /// Start (or restart) the single primary subject.
    pub(crate) fn begin_subject(&mut self, name: &str) {
        self.subjects.clear();
        self.subjects.push(SubjectSpec {
            def_path: format!("demo::{name}"),
            name: name.to_owned(),
            methods: Vec::new(),
        });
    }

    /// Borrow the primary subject, which must exist.
    pub(crate) fn primary(&mut self) -> &mut SubjectSpec {
        let Some(subject) = self.subjects.last_mut() else {
            panic!("a subject should have been established")
        };
        subject
    }

    /// Replace the primary subject's methods.
    pub(crate) fn set_methods(&mut self, methods: Vec<MethodSpec>) {
        self.primary().methods = methods;
    }
}

/// The shared behaviour-test world handle.
pub(crate) type World = RefCell<PolicyWorld>;

/// The capture fake: it reports the scenario's complexity for each method and
/// groups methods into the requested number of cohesion components.
pub(crate) struct ScenarioCapture {
    pub(crate) complexities: Vec<(String, usize)>,
    pub(crate) components: usize,
}

impl DeepCapture<u32> for ScenarioCapture {
    /// Capture one method with the scenario's complexity and cohesion group.
    fn capture_method(
        &mut self,
        _subject: &u32,
        method: &PhaseOneMethod,
        _foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod {
        let complexity = self
            .complexities
            .iter()
            .find(|(name, _)| *name == method.name)
            .map_or(0, |(_, cc)| *cc);
        // Disjoint field names per method force exactly `components` LCOM4
        // components; each method joins the group its index selects.
        let group_count = self.components.max(1);
        let group = u32::try_from(group_count).unwrap_or(u32::MAX);
        let slot = method.def_index.checked_rem(group).unwrap_or(0);
        let field = format!("field_{slot}");
        let mut fields = BTreeSet::new();
        fields.insert(field.clone());
        let info = MethodInfo::new(method.name.clone(), fields, BTreeSet::new());
        let mut profile = MethodProfileBuilder::new(method.name.clone());
        profile.record_accessed_field(field);
        CapturedMethod::new(complexity, info, profile.build())
    }
}

/// Strip the surrounding double quotes a Gherkin string parameter carries.
pub(crate) fn unquote(text: &str) -> String {
    // Gherkin splits a list on literal separators, so each piece can carry the
    // space that followed the separator. Trim it before stripping quotes, or
    // `"a", "b"` yields a method literally named ` "b`.
    text.trim().trim_matches('"').trim().to_owned()
}

/// Return the last `::`-separated segment of a definition path.
pub(crate) fn last_segment(path: &str) -> String {
    path.rsplit("::").next().unwrap_or(path).to_owned()
}

/// Split a comma-and-`and` separated list of quoted names.
pub(crate) fn split_names(text: &str) -> Vec<String> {
    text.split(',')
        .flat_map(|part| part.split(" and "))
        .map(unquote)
        .filter(|name| !name.is_empty())
        .collect()
}

/// Read the integers out of a comma-and-`and` separated list.
pub(crate) fn numbers(text: &str) -> Vec<usize> {
    text.split(',')
        .flat_map(|part| part.split(" and "))
        .filter_map(|part| part.trim().trim_matches('"').parse().ok())
        .collect()
}
