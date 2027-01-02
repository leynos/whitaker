//! The VP-4 property: finalization is independent of capture order.

use proptest::prelude::*;

use super::{OrderKey, PhaseOneItem, Recording, SourcePosition, SubjectAccumulator, low_settings};

/// A genuinely shuffled permutation of `0..length`.
fn permutation(length: usize) -> impl Strategy<Value = Vec<usize>> + Clone {
    prop::collection::vec(any::<u32>(), length).prop_map(move |keys| {
        let mut order: Vec<usize> = (0..length).collect();
        order.sort_by_key(|index| (keys.get(*index).copied().unwrap_or(u32::MAX), *index));
        order
    })
}

/// Build the findings for the given subject and item order.
fn build(
    subject_order: &[usize],
    item_order: &[usize],
) -> Vec<crate::policy::BrainTraitFinding<u32>> {
    let mut accumulator = SubjectAccumulator::new();
    for index in subject_order {
        let name = ["Alpha", "Beta", "Gamma"]
            .get(*index)
            .copied()
            .unwrap_or("Unknown");
        let path = format!("demo::{name}");
        let index_u32 = u32::try_from(*index).unwrap_or(u32::MAX);
        accumulator.record(index_u32).declare(
            index_u32,
            OrderKey::new(path, name, SourcePosition::new(1, 1), index_u32),
        );
        for item_index in item_order {
            accumulator
                .record(index_u32)
                .add_item(PhaseOneItem::default_method(
                    u32::try_from(*item_index).unwrap_or(u32::MAX),
                    format!("m{item_index}"),
                    2,
                ));
        }
    }
    let mut capture = Recording::new(|_| 10);
    accumulator
        .finalize(&low_settings(), &mut capture)
        .findings()
        .to_vec()
}

proptest! {
    /// Finalization is independent of capture order (VP-4).
    #[test]
    fn finalization_is_independent_of_capture_order(
        subject_order in permutation(3),
        item_order in permutation(4),
    ) {
        let forward_subjects: Vec<usize> = (0..3).collect();
        let forward_items: Vec<usize> = (0..4).collect();
        let forward = build(&forward_subjects, &forward_items);
        let shuffled = build(&subject_order, &item_order);
        prop_assert_eq!(forward, shuffled);
    }
}
