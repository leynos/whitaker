//! Deep-capture state for one admitted trait.
//!
//! The accumulator admits a trait and then hands it to this type, which drives
//! the [`DeepCapture`] port once per eligible method and folds the results into
//! `TraitMetricsBuilder` and the profile list. The split keeps `accumulator.rs`
//! within the suite's own module-size limit and gives the port usage a single
//! owner.

use whitaker_common::{
    brain_trait_metrics::{TraitMetrics, TraitMetricsBuilder},
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfile,
};

use crate::policy::{DeepCapture, ItemKind, PhaseOneItem};

/// The deep data one trait's items produced.
pub(super) struct CapturedTrait {
    builder: TraitMetricsBuilder,
    /// Per-method profiles, read by the decomposition advice after capture.
    pub(super) profiles: Vec<MethodProfile>,
    /// Trait metrics do not consume foreign reach, but the shared port still
    /// records into a subject-level set, which is discarded after capture.
    foreign: ForeignReferenceSet,
}

impl CapturedTrait {
    /// Start a capture for `subject_name`.
    pub(super) fn new(subject_name: &str) -> Self {
        Self {
            builder: TraitMetricsBuilder::new(subject_name),
            profiles: Vec::new(),
            foreign: ForeignReferenceSet::new(),
        }
    }

    /// Drive the port once per eligible method, accumulating metrics.
    ///
    /// The port is called only for non-generated methods. Generated methods
    /// are passed to the default builder as generated so the shared provenance
    /// decision is applied through the builder's own filtering argument, which
    /// keeps the interface size, default complexity and burden all free of
    /// compiler output. Associated types and constants never reach the port.
    pub(super) fn capture<H>(
        &mut self,
        deep: &mut impl DeepCapture<H>,
        handle: &H,
        items: &[PhaseOneItem],
    ) {
        for item in items {
            self.capture_item(deep, handle, item);
        }
    }

    /// Fold one phase-one item into the builder and the profile list.
    fn capture_item<H>(&mut self, deep: &mut impl DeepCapture<H>, handle: &H, item: &PhaseOneItem) {
        match item.kind {
            ItemKind::RequiredMethod => self.capture_required(deep, handle, item),
            ItemKind::DefaultMethod => self.capture_default(deep, handle, item),
            ItemKind::AssociatedType => self.record_associated_type(item),
            ItemKind::AssociatedConst => self.record_associated_const(item),
        }
    }

    /// Capture a required method's profile, contributing zero complexity.
    fn capture_required<H>(
        &mut self,
        deep: &mut impl DeepCapture<H>,
        handle: &H,
        item: &PhaseOneItem,
    ) {
        if item.is_generated {
            return;
        }
        // A required method has no body; capture its profile for decomposition
        // advice, but its complexity contribution is fixed at zero regardless
        // of the adapter's payload.
        let captured = deep.capture_method(handle, item, &mut self.foreign);
        self.builder.add_required_method(item.name.clone());
        self.profiles.push(captured.profile);
    }

    /// Capture a default method's complexity and profile.
    fn capture_default<H>(
        &mut self,
        deep: &mut impl DeepCapture<H>,
        handle: &H,
        item: &PhaseOneItem,
    ) {
        if item.is_generated {
            // The builder discards a generated default method from every
            // metric; hand it through so the shared provenance decision stays
            // the builder's.
            self.builder.add_default_method(item.name.clone(), 0, true);
            return;
        }
        let captured = deep.capture_method(handle, item, &mut self.foreign);
        self.builder
            .add_default_method(item.name.clone(), captured.cognitive_complexity, false);
        self.profiles.push(captured.profile);
    }

    /// Record an authored associated type.
    fn record_associated_type(&mut self, item: &PhaseOneItem) {
        if !item.is_generated {
            self.builder.add_associated_type(item.name.clone());
        }
    }

    /// Record an authored associated constant.
    fn record_associated_const(&mut self, item: &PhaseOneItem) {
        if !item.is_generated {
            self.builder.add_associated_const(item.name.clone());
        }
    }

    /// Build the aggregate metrics.
    pub(super) fn metrics(&self) -> TraitMetrics { self.builder.clone().build() }
}
