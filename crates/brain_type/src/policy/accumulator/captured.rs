//! Deep-capture state for one admitted subject.
//!
//! The accumulator admits a subject and then hands it to this type, which
//! drives the [`DeepCapture`] port once per method and folds the results into
//! the aggregate metrics. The split keeps `accumulator.rs` within the suite's
//! own module-size limit and gives the port usage a single owner.

use whitaker_common::{
    brain_type_metrics::{ForeignReferenceSet, TypeMetrics, TypeMetricsBuilder},
    decomposition_advice::MethodProfile,
    lcom4::{MethodInfo, cohesion_components},
};

use crate::policy::{BrainTypeSettings, DeepCapture, PhaseOneMethod};

/// The deep data one subject's methods produced.
pub(super) struct CapturedSubject {
    builder: TypeMetricsBuilder,
    infos: Vec<MethodInfo>,
    /// Per-method profiles, read by the decomposition advice after capture.
    pub(super) profiles: Vec<MethodProfile>,
    foreign: ForeignReferenceSet,
}

impl CapturedSubject {
    /// Start a capture for `subject_name` under the configured brain thresholds.
    pub(super) fn new(subject_name: &str, settings: &BrainTypeSettings) -> Self {
        Self {
            builder: TypeMetricsBuilder::new(
                subject_name,
                settings.brain_method_min_cc,
                settings.brain_method_min_lines,
            ),
            infos: Vec::new(),
            profiles: Vec::new(),
            foreign: ForeignReferenceSet::new(),
        }
    }

    /// Drive the port once per method, accumulating the three sinks.
    pub(super) fn capture<H>(
        &mut self,
        deep: &mut impl DeepCapture<H>,
        handle: &H,
        methods: &[PhaseOneMethod],
    ) {
        for method in methods {
            let captured = deep.capture_method(handle, method, &mut self.foreign);
            self.builder.add_method(
                method.name.clone(),
                captured.cognitive_complexity,
                method.line_count,
            );
            // D-11: associated functions without a receiver are not LCOM4
            // nodes, though they still contribute to WMC through `add_method`.
            if method.has_self_receiver {
                self.infos.push(captured.info);
            }
            self.profiles.push(captured.profile);
        }
    }

    /// Build the aggregate metrics, always setting LCOM4 and foreign reach.
    ///
    /// `TypeMetricsBuilder::build` silently defaults both to zero when unset,
    /// so the policy core — not the adapter — has to set them.
    pub(super) fn metrics(&self) -> TypeMetrics {
        let mut builder = self.builder.clone();
        builder.set_lcom4(cohesion_components(&self.infos));
        builder.set_foreign_reach(self.foreign.count());
        builder.build()
    }
}
