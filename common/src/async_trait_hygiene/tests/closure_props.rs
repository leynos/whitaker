//! Property and named-case coverage of the closure kernel (P-KERNEL-ORACLE).
//!
//! The property draws graphs of four to twelve nodes with self-loops, cycles,
//! duplicate roots, and out-of-range entries, and compares the kernel with the
//! independent fixpoint oracle. The named cases pin each class the generator
//! is meant to reach.

use std::collections::BTreeSet;

use proptest::prelude::*;
use rstest::rstest;

use super::support::closure_oracle_fn;
use crate::async_trait_hygiene::closure::reachable_from;

/// Builds a graph from per-node successor lists drawn out of `0..=node_count`.
///
/// Values are clamped rather than reduced, so the property still reaches
/// multi-node paths, self-loops, and the one out-of-range entry `node_count`.
fn draw_graph(
    node_count: usize,
    successors: &[Vec<usize>],
    drawn_roots: &[usize],
) -> (Vec<Vec<usize>>, Vec<usize>) {
    let clamp = |raw: usize| raw.min(node_count);
    let adjacency = (0..node_count)
        .map(|node| {
            successors
                .get(node)
                .map(|drawn| drawn.iter().map(|raw| clamp(*raw)).collect())
                .unwrap_or_default()
        })
        .collect();
    (
        adjacency,
        drawn_roots.iter().map(|raw| clamp(*raw)).collect(),
    )
}

proptest! {
    #[test]
    fn kernel_matches_oracle_on_generated_graphs(
        node_count in 4_usize..=12,
        successors in prop::collection::vec(prop::collection::vec(0_usize..16, 0..4), 12..13),
        roots in prop::collection::vec(0_usize..16, 0..5),
    ) {
        let (adjacency, drawn_roots) = draw_graph(node_count, &successors, &roots);
        prop_assert_eq!(
            reachable_from(&adjacency, &drawn_roots),
            closure_oracle_fn(&adjacency, &drawn_roots)
        );
    }

    /// Adding an edge never removes a reachable node.
    #[test]
    fn adding_an_edge_keeps_every_reachable_node(
        node_count in 4_usize..=12,
        successors in prop::collection::vec(prop::collection::vec(0_usize..16, 0..4), 12..13),
        roots in prop::collection::vec(0_usize..16, 0..5),
        extra in 0_usize..16,
    ) {
        let (adjacency, drawn_roots) = draw_graph(node_count, &successors, &roots);
        let visited = reachable_from(&adjacency, &drawn_roots);
        let mut widened = adjacency.clone();
        if let Some(first) = widened.first_mut() {
            first.push(extra.min(node_count));
        }
        let grown = reachable_from(&widened, &drawn_roots);
        for (before, after) in visited.iter().zip(&grown) {
            prop_assert!(!*before || *after, "adding an edge removed a reachable node");
        }
    }

    #[test]
    fn result_contains_roots_stays_closed_and_grows_monotonically(
        node_count in 4_usize..=12,
        successors in prop::collection::vec(prop::collection::vec(0_usize..16, 0..4), 12..13),
        roots in prop::collection::vec(0_usize..16, 0..5),
    ) {
        let (adjacency, drawn_roots) = draw_graph(node_count, &successors, &roots);
        let visited = reachable_from(&adjacency, &drawn_roots);
        for &root in &drawn_roots {
            if let Some(flag) = visited.get(root) {
                prop_assert!(*flag, "root {} must be reachable", root);
            }
        }
        for (node, reached) in visited.iter().enumerate() {
            if !reached {
                continue;
            }
            if let Some(out) = adjacency.get(node) {
                for successor in out {
                    // The kernel skips out-of-range successors, so only the
                    // in-range ones must have been visited.
                    if let Some(flag) = visited.get(*successor) {
                        prop_assert!(*flag, "edge {}->{} leaves the set", node, successor);
                    }
                }
            }
        }
        let mut more_roots = drawn_roots.clone();
        more_roots.push(0);
        let grown = reachable_from(&adjacency, &more_roots);
        for (before, after) in visited.iter().zip(&grown) {
            prop_assert!(!*before || *after, "adding a root removed a reachable node");
        }
    }
}

#[rstest]
#[case::empty_graph(0, vec![], vec![])]
#[case::empty_roots(3, vec![vec![1], vec![2], vec![]], vec![])]
#[case::self_loop(3, vec![vec![0], vec![0], vec![]], vec![2])]
#[case::two_cycle(2, vec![vec![1], vec![0]], vec![0])]
#[case::diamond(4, vec![vec![1, 2], vec![3], vec![3], vec![]], vec![0])]
#[case::disconnected(4, vec![vec![1], vec![], vec![3], vec![]], vec![0])]
#[case::all_roots(3, vec![vec![1], vec![2], vec![]], vec![0, 1, 2])]
#[case::out_of_range_successor(2, vec![vec![1, 9], vec![]], vec![0])]
fn named_graph_classes_match_oracle(
    #[case] node_count: usize,
    #[case] adjacency: Vec<Vec<usize>>,
    #[case] roots: Vec<usize>,
) {
    let expected = closure_oracle_fn(&adjacency, &roots);
    assert_eq!(reachable_from(&adjacency, &roots), expected);
    assert_eq!(reachable_from(&adjacency, &roots).len(), node_count);
}

#[rstest]
fn out_of_range_roots_and_successors_are_ignored() {
    let adjacency = vec![vec![1], vec![]];
    let visited = reachable_from(&adjacency, &[0, 5]);
    assert_eq!(visited, vec![true, true]);
    assert_eq!(visited.iter().filter(|flag| **flag).count(), 2);
    let empty = reachable_from(&[], &[3]);
    let expected: BTreeSet<usize> = BTreeSet::new();
    assert!(empty.is_empty());
    assert_eq!(empty.len(), expected.len());
}
