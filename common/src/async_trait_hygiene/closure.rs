//! The dyn-required closure kernel.
//!
//! `dyn_required` is the least set of local traits that contains every trait
//! used behind `dyn` and is closed under supertrait edges: a `dyn A` object can
//! call the methods of every supertrait of `A`, so every such supertrait must
//! stay dyn-compatible too.
//!
//! The kernel works on dense indices so that `verus/async_trait_family_closure.rs`
//! can prove its closure property for every finite graph. The text between the
//! `verus-mirror` markers below is fingerprinted by
//! `scripts/check-verus-async-trait-mirror.sh`, which fails whenever it changes
//! without the recorded digest being revisited. The kernel reads through
//! `.get()` because the workspace denies `indexing_slicing`, so it can never be
//! textually identical to the model.

use std::collections::{BTreeMap, BTreeSet};

// verus-mirror: begin
/// Returns the nodes reachable from `roots` through `adjacency`.
///
/// The result is dense: index `i` is true exactly when node `i` is reachable.
/// Out-of-range roots and successors are skipped rather than rejected, because
/// an extractor that observes a malformed edge should degrade rather than
/// abort a whole lint pass.
pub(crate) fn reachable_from(adjacency: &[Vec<usize>], roots: &[usize]) -> Vec<bool> {
    let mut visited = vec![false; adjacency.len()];
    let mut worklist: Vec<usize> = Vec::new();
    enqueue_unvisited(&mut visited, &mut worklist, roots);
    while let Some(node) = worklist.pop() {
        let successors = adjacency.get(node).map_or(&[][..], Vec::as_slice);
        enqueue_unvisited(&mut visited, &mut worklist, successors);
    }
    visited
}

/// Queues every node that was not already visited.
fn enqueue_unvisited(visited: &mut [bool], worklist: &mut Vec<usize>, nodes: &[usize]) {
    for &node in nodes {
        if mark_visited(visited, node) {
            worklist.push(node);
        }
    }
}

/// Marks `index` visited, reporting whether it was unvisited beforehand.
fn mark_visited(visited: &mut [bool], index: usize) -> bool {
    match visited.get_mut(index) {
        Some(slot) if !*slot => {
            *slot = true;
            true
        }
        _ => false,
    }
}
// verus-mirror: end

/// Computes the dyn-required closure over the recorded traits.
///
/// Keys become dense indices by rank in `trait_keys`, so the result depends
/// only on the facts and never on insertion order.
pub(crate) fn dyn_required_closure<K>(
    trait_keys: &BTreeSet<K>,
    roots: &BTreeSet<K>,
    supertraits: &BTreeMap<K, BTreeSet<K>>,
) -> BTreeSet<K>
where
    K: Ord + Copy,
{
    let index_of: BTreeMap<K, usize> = trait_keys
        .iter()
        .enumerate()
        .map(|(rank, &key)| (key, rank))
        .collect();
    let adjacency: Vec<Vec<usize>> = trait_keys
        .iter()
        .map(|key| successors_of(supertraits, &index_of, key))
        .collect();
    let root_indices: Vec<usize> = roots
        .iter()
        .filter_map(|root| index_of.get(root).copied())
        .collect();
    let visited = reachable_from(&adjacency, &root_indices);
    trait_keys
        .iter()
        .zip(visited)
        .filter_map(|(&key, reached)| reached.then_some(key))
        .collect()
}

/// Returns one trait's supertraits as dense indices.
fn successors_of<K>(
    supertraits: &BTreeMap<K, BTreeSet<K>>,
    index_of: &BTreeMap<K, usize>,
    key: &K,
) -> Vec<usize>
where
    K: Ord,
{
    supertraits.get(key).map_or_else(Vec::new, |edges| {
        edges
            .iter()
            .filter_map(|edge| index_of.get(edge).copied())
            .collect()
    })
}
