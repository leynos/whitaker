//! Bounded operational metrics for AST-pass feature consumption.
//!
//! `lower_span` owns lowering latency, outcome and parser-recovery metrics.
//! This module adds only what the 7.3.2 boundary itself consumes: how many
//! feature vectors were built and how each physical pair was classified. Every
//! label is drawn from a closed vocabulary, so no path, span or source text
//! can reach a metric.

use super::{outcome::PairClassification, refinement::Refinement};

/// Total AST feature vectors built by the refinement boundary.
pub(crate) const FEATURE_VECTOR_TOTAL: &str = "whitaker_clones.ast.feature_vector.total";

/// Total physical pairs classified, labelled by outcome.
pub(crate) const PAIR_TOTAL: &str = "whitaker_clones.run1.pair.total";

/// Label key for the pair classification.
pub(crate) const CLASSIFICATION_LABEL: &str = "classification";

/// A token-pass result was carried forward unchanged.
pub(crate) const CARRIED: &str = "carried";

/// A token-pass result was reclassified as a near-miss.
pub(crate) const RECLASSIFIED: &str = "reclassified";

/// The AST pass added a result.
pub(crate) const ADDED: &str = "added";

/// A candidate pair was reported by neither pass.
pub(crate) const REJECTED: &str = "rejected";

/// The evidence was inconclusive, so the token verdict stands.
pub(crate) const INCONCLUSIVE: &str = "inconclusive";

/// Record one pair classification under its bounded label.
pub(crate) fn record_pair_classification(classification: &'static str) {
    describe_metrics();
    metrics::counter!(PAIR_TOTAL, CLASSIFICATION_LABEL => classification).increment(1);
}

/// Return the bounded label for one pair classification.
pub(crate) const fn label(classification: PairClassification) -> &'static str {
    match classification {
        PairClassification::Carried => CARRIED,
        PairClassification::Reclassified => RECLASSIFIED,
        PairClassification::Added => ADDED,
        PairClassification::Rejected => REJECTED,
        PairClassification::Inconclusive => INCONCLUSIVE,
    }
}

/// Record the whole refinement's operational counts.
///
/// The refinement pass itself records nothing: it returns its counts as data,
/// and this function is the boundary that turns them into metrics. Keeping the
/// write here means the query has no hidden side effect and a caller can see,
/// from the signature, that reporting is a separate step.
pub(crate) fn record_refinement(refinement: &Refinement) {
    let lowered = refinement.lowered_fragment_count();
    if lowered > 0 {
        describe_metrics();
        metrics::counter!(FEATURE_VECTOR_TOTAL).increment(lowered as u64);
    }
    for classification in refinement.classifications() {
        record_pair_classification(label(*classification));
    }
}

/// Describe the run-1 metrics to the active recorder.
fn describe_metrics() {
    // Descriptions belong to the active recorder; a process-wide guard could
    // register them only with a no-op or test-local recorder.
    metrics::describe_counter!(
        FEATURE_VECTOR_TOTAL,
        "AST feature vectors built by the Type-3 refinement boundary"
    );
    metrics::describe_counter!(
        PAIR_TOTAL,
        "Physical fragment pairs classified by the AST pass, by outcome"
    );
}

#[cfg(test)]
mod tests {
    //! Metric-name and emission tests against a debugging recorder.

    use metrics_util::debugging::{DebugValue, DebuggingRecorder};

    use super::*;

    /// Check that the metric names keep their documented spelling.
    #[test]
    fn metric_names_are_stable() {
        assert_eq!(
            FEATURE_VECTOR_TOTAL, "whitaker_clones.ast.feature_vector.total",
            "the feature-vector metric name is part of the operational contract"
        );
        assert_eq!(
            PAIR_TOTAL, "whitaker_clones.run1.pair.total",
            "the pair metric name is part of the operational contract"
        );
    }

    /// Check that every classification label is distinct and bounded.
    #[test]
    fn classification_labels_are_distinct() {
        let labels = [CARRIED, RECLASSIFIED, ADDED, REJECTED, INCONCLUSIVE];
        let unique = labels
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();

        assert_eq!(
            unique.len(),
            labels.len(),
            "classification labels must be distinct, got {labels:?}"
        );
    }

    /// Build a refinement with the given counts, for the recorder tests.
    fn refinement(lowered: usize, classifications: &[PairClassification]) -> Refinement {
        Refinement {
            pairs: Vec::new(),
            classifications: classifications.to_vec(),
            lowered_fragments: lowered,
        }
    }

    /// Check that reporting a refinement reaches the active recorder.
    ///
    /// Both counters must be exact: one feature-vector event with the pass's
    /// own count, and one pair event per classification. A second writer
    /// anywhere in the refinement path would show up here as an inflated
    /// total, which is why this asserts counts rather than presence.
    #[test]
    fn reporting_a_refinement_reaches_the_active_recorder() {
        let recorder = DebuggingRecorder::new();
        let snapshotter = recorder.snapshotter();
        let reported = refinement(3, &[PairClassification::Added, PairClassification::Carried]);
        metrics::with_local_recorder(&recorder, || record_refinement(&reported));

        let snapshot = snapshotter.snapshot().into_vec();
        let feature_vectors = snapshot
            .iter()
            .filter(|(key, ..)| key.key().name() == FEATURE_VECTOR_TOTAL)
            .map(|(_, _, _, value)| match value {
                DebugValue::Counter(count) => *count,
                _ => 0,
            })
            .sum::<u64>();
        assert_eq!(
            feature_vectors, 3,
            "the feature-vector counter must carry the pass's own count once"
        );

        let mut pairs = snapshot
            .iter()
            .filter(|(key, ..)| key.key().name() == PAIR_TOTAL)
            .filter_map(|(key, _, _, value)| {
                let DebugValue::Counter(count) = value else {
                    return None;
                };
                let label = key
                    .key()
                    .labels()
                    .find(|label| label.key() == CLASSIFICATION_LABEL)?
                    .value()
                    .to_owned();
                Some((label, *count))
            })
            .collect::<Vec<_>>();
        pairs.sort();
        assert_eq!(
            pairs,
            vec![(ADDED.to_owned(), 1), (CARRIED.to_owned(), 1),],
            "one pair event must be recorded per classification"
        );
    }
}
