//! Exhaustive small-scope check of the closure kernel (T-KERNEL-EXHAUSTIVE).
//!
//! Every directed graph with at most three nodes, every root set, and every
//! combination of self-loops is enumerated and compared with an independent
//! set fixpoint. This is bounded completeness without a model checker.

use rstest::rstest;

use super::support::closure_oracle_fn;
use crate::async_trait_hygiene::closure::reachable_from;

/// Builds the adjacency list one edge bitmask denotes.
fn adjacency_of(node_count: usize, edges: u32) -> Vec<Vec<usize>> {
    let mut adjacency: Vec<Vec<usize>> = (0..node_count).map(|_| Vec::new()).collect();
    let mut bit = 0;
    for from in 0..node_count {
        for to in 0..node_count {
            if edges & (1 << bit) != 0
                && let Some(successors) = adjacency.get_mut(from)
            {
                successors.push(to);
            }
            bit += 1;
        }
    }
    adjacency
}

/// Returns the roots a bitmask denotes.
fn roots_of(node_count: usize, mask: u32) -> Vec<usize> {
    (0..node_count)
        .filter(|node| mask & (1 << node) != 0)
        .collect()
}

#[rstest]
fn kernel_matches_oracle_for_every_small_graph() {
    for node_count in 0..=3_usize {
        let edge_sets = 1_u32 << (node_count * node_count);
        for edges in 0..edge_sets {
            let adjacency = adjacency_of(node_count, edges);
            for root_mask in 0..(1_u32 << node_count) {
                let roots = roots_of(node_count, root_mask);
                assert_eq!(
                    reachable_from(&adjacency, &roots),
                    closure_oracle_fn(&adjacency, &roots),
                    "graph with {node_count} nodes, edges {edges:#b}, roots {root_mask:#b}"
                );
            }
        }
    }
}
