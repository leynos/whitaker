//! Tests for the advice cap (VP-C).

use std::{io::Write, time::Instant};

use rstest::rstest;
use whitaker_common::decomposition_advice::{
    DecompositionError,
    DecompositionSuggestion,
    MethodProfile,
    MethodProfileBuilder,
};

use super::{Advice, Cluster, ShippedCluster, advice_for};

/// A cluster that counts its calls.
#[derive(Default)]
struct Counting {
    calls: usize,
}

impl Cluster for Counting {
    /// Count the call and return no suggestions.
    fn cluster(
        &mut self,
        _subject: &str,
        _methods: &[MethodProfile],
    ) -> Result<Vec<DecompositionSuggestion>, DecompositionError> {
        self.calls += 1;
        Ok(Vec::new())
    }
}

/// Build `count` distinct method profiles.
fn profiles(count: usize) -> Vec<MethodProfile> {
    (0..count)
        .map(|index| MethodProfileBuilder::new(format!("m{index}")).build())
        .collect()
}

/// Run the advice decision for `count` methods under `cap`, returning the
/// advice and how many times clustering ran.
fn decide(count: usize, cap: usize) -> (Advice, usize) {
    let methods = profiles(count);
    let mut cluster = Counting::default();
    let advice = advice_for("Subject", &methods, cap, &mut cluster);
    (advice, cluster.calls)
}

/// Check advice is computed at or below the cap and omitted above it.
#[rstest]
#[case::cap_minus_one(3, 2, true)]
#[case::at_cap(3, 3, true)]
#[case::cap_plus_one(3, 4, false)]
fn advice_is_computed_at_or_below_the_cap(
    #[case] cap: usize,
    #[case] count: usize,
    #[case] expected_to_cluster: bool,
) {
    let (advice, calls) = decide(count, cap);

    assert_eq!(
        calls,
        usize::from(expected_to_cluster),
        "clustering with {count} methods under cap {cap} should run {expected_to_cluster}"
    );
    assert_eq!(
        matches!(advice, Advice::Suggestions(_)),
        expected_to_cluster,
        "the advice variant must follow the cap decision"
    );
}

/// Check a zero cap disables advice without clustering.
#[test]
fn a_zero_cap_disables_advice_without_clustering() {
    let (advice, calls) = decide(1, 0);
    assert_eq!(advice, Advice::Disabled, "a zero cap means disabled");
    assert_eq!(calls, 0, "clustering never runs when disabled");
}

/// Check a zero cap disables advice even for a huge subject.
#[test]
fn a_zero_cap_disables_even_a_huge_subject() {
    let (advice, calls) = decide(200, 0);
    assert_eq!(
        advice,
        Advice::Disabled,
        "the disabled decision precedes the size check"
    );
    assert_eq!(calls, 0, "clustering never runs when disabled");
}

/// Check an above-cap subject omits advice and names both numbers.
#[test]
fn above_the_cap_omits_and_names_both_numbers() {
    let (advice, calls) = decide(4, 3);
    assert_eq!(
        advice,
        Advice::OmittedTooManyMethods { methods: 4, cap: 3 },
        "the omission carries the count and the cap"
    );
    assert_eq!(calls, 0, "clustering never runs above the cap");
}

/// Check an analysis rejection is reported as unavailable.
#[test]
fn an_analysis_error_is_reported_as_unavailable() {
    struct Failing;
    impl Cluster for Failing {
        /// Reject the input with a missing-feature error.
        fn cluster(
            &mut self,
            _subject: &str,
            methods: &[MethodProfile],
        ) -> Result<Vec<DecompositionSuggestion>, DecompositionError> {
            Err(DecompositionError::MissingFeatureMetadata {
                vector_count: methods.len(),
            })
        }
    }

    let methods = profiles(1);
    let advice = advice_for("Subject", &methods, 8, &mut Failing);
    assert!(
        matches!(advice, Advice::Unavailable(_)),
        "an analysis rejection must not be swallowed"
    );
}

/// Check the shipped clusterer suggests a split for a separable subject.
#[test]
fn the_shipped_cluster_produces_suggestions_for_a_separable_subject() {
    let mut disk = MethodProfileBuilder::new("load");
    disk.record_external_domain("std::fs");
    let mut disk_mate = MethodProfileBuilder::new("save");
    disk_mate.record_external_domain("std::fs");
    let mut json = MethodProfileBuilder::new("encode");
    json.record_external_domain("serde::json");
    let mut json_mate = MethodProfileBuilder::new("decode");
    json_mate.record_external_domain("serde::json");

    let methods = vec![
        disk.build(),
        disk_mate.build(),
        json.build(),
        json_mate.build(),
    ];
    let advice = advice_for("Store", &methods, 8, &mut ShippedCluster);
    let Advice::Suggestions(suggestions) = advice else {
        panic!("a separable subject should yield suggestions, got {advice:?}");
    };
    assert!(
        !suggestions.is_empty(),
        "the two domains should produce two suggestions"
    );
}

/// Measured clusterer runs per shape and size.
const ITERATIONS: usize = 20;
/// Unmeasured calls that warm the allocator and caches.
const WARM_UP: usize = 3;

/// Time the shipped clusterer on the shapes D-8 names.
///
/// Dense: every method accesses one shared field. Oscillating: two equal
/// groups share no field, and the first method of each group accesses a common
/// bridge field. This is recorded evidence, not a gate, because host timings
/// vary; the test is ignored and writes a median table to standard output.
///
/// Run with `cargo test -p brain_type --release --lib timing_probe --
/// --ignored --nocapture`. Each size is measured 20 times after three warm-up
/// calls.
#[test]
#[ignore = "timing probe; run with --release --ignored --nocapture"]
fn timing_probe_for_advice_cap_shapes() {
    for count in [128, 256, 512] {
        report_shape("dense", count, &dense_profiles(count));
        report_shape("oscillating", count, &oscillating_profiles(count));
    }
}

/// Cluster `methods` repeatedly and print the median duration in microseconds.
fn report_shape(shape: &str, count: usize, methods: &[MethodProfile]) {
    let mut cluster = ShippedCluster;
    for _ in 0..WARM_UP {
        let warmed = cluster.cluster("Subject", methods);
        assert!(
            warmed.is_ok(),
            "the shipped clusterer should accept the {shape} fixture"
        );
    }
    let mut timings = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let start = Instant::now();
        let result = cluster.cluster("Subject", methods);
        timings.push(start.elapsed());
        assert!(
            result.is_ok(),
            "the shipped clusterer should accept the {shape} fixture"
        );
    }
    timings.sort_unstable();
    let median = timings
        .get(timings.len().div_euclid(2))
        .copied()
        .unwrap_or_default();
    let mut output = std::io::stdout().lock();
    writeln!(output, "{shape} {count}: {} us", median.as_micros())
        .expect("the probe should write its table");
}

/// D-8's dense input: every method accesses one shared field.
fn dense_profiles(count: usize) -> Vec<MethodProfile> {
    (0..count)
        .map(|index| {
            let mut builder = MethodProfileBuilder::new(format!("m{index}"));
            builder.record_accessed_field("shared");
            builder.build()
        })
        .collect()
}

/// D-8's oscillating input: two groups bridged through their first methods.
fn oscillating_profiles(count: usize) -> Vec<MethodProfile> {
    let half = count.div_euclid(2);
    (0..count)
        .map(|index| {
            let mut builder = MethodProfileBuilder::new(format!("m{index}"));
            let (group, is_first) = if index < half {
                ("a", index == 0)
            } else {
                ("b", index == half)
            };
            builder.record_accessed_field(format!("{group}_shared"));
            if is_first {
                builder.record_accessed_field("bridge");
            }
            builder.build()
        })
        .collect()
}
