//! The VP-4 property: finalization is independent of capture order.

use proptest::prelude::*;

use super::{
    OrderKey,
    PhaseOneMethod,
    Recording,
    SourcePosition,
    SubjectAccumulator,
    low_settings,
};

/// A genuinely shuffled permutation of `0..length`.
///
/// `proptest::sample::subsequence` preserves the input order, so sampling a
/// full-length subsequence only ever returns the identity; sorting a vector by
/// independent random keys is what actually reorders it.
fn permutation(length: usize) -> impl Strategy<Value = Vec<usize>> + Clone {
    prop::collection::vec(any::<u32>(), length).prop_map(move |keys| {
        let mut order: Vec<usize> = (0..length).collect();
        order.sort_by_key(|index| (keys.get(*index).copied().unwrap_or(u32::MAX), *index));
        order
    })
}

/// Build the findings for the given subject and method order.
fn build(
    subject_order: &[usize],
    method_order: &[usize],
) -> Vec<crate::policy::BrainTypeFinding<u32>> {
    let mut accumulator = SubjectAccumulator::new();
    for index in subject_order {
        let name = ["Alpha", "Beta", "Gamma"]
            .get(*index)
            .copied()
            .unwrap_or("Unknown");
        let path = format!("demo::{name}");
        // Two subjects share a source position to exercise the def_index
        // tiebreak.
        let index_u32 = u32::try_from(*index).unwrap_or(u32::MAX);
        accumulator.record(index_u32).declare(
            index_u32,
            OrderKey::new(path, name, SourcePosition::new(1, 1), index_u32),
        );
        for method_index in method_order {
            accumulator
                .record(index_u32)
                .add_method(PhaseOneMethod::new(
                    u32::try_from(*method_index).unwrap_or(u32::MAX),
                    format!("m{method_index}"),
                    96,
                    true,
                ));
        }
    }
    let mut capture = Recording::new(|_| 30);
    accumulator
        .finalize(&low_settings(), &mut capture)
        .findings()
        .to_vec()
}

proptest! {
    /// Finalization is independent of capture order (VP-4).
    ///
    /// The whole finding is compared, not just its name: ordering must not
    /// change the metrics, the rendered diagnostic or the advice either.
    #[test]
    fn finalization_is_independent_of_capture_order(
        subject_order in permutation(3),
        method_order in permutation(4),
    ) {
        let forward_subjects: Vec<usize> = (0..3).collect();
        let forward_methods: Vec<usize> = (0..4).collect();
        let forward = build(&forward_subjects, &forward_methods);
        let shuffled = build(&subject_order, &method_order);
        prop_assert_eq!(forward, shuffled);
    }
}
