//! Verus model for the async-trait family dyn-required closure.
//!
//! `dyn_required` is the least set of local traits that contains every trait
//! used behind `dyn` and is closed under supertrait edges. The kernel in
//! `common/src/async_trait_hygiene/closure.rs` computes that set with a
//! worklist over dense indices. This file proves, for every finite graph, that
//! the worklist returns the least closed superset of the roots: it contains
//! every root, it is closed under edges, and it is a subset of every set with
//! those two properties. For a finite graph exactly one set has them, the
//! reachable nodes, which is design §5.2.2's `dyn_required = dyn_used ∪
//! supertraits_transitive(dyn_used)`.
//!
//! The model is handwritten: the kernel reads through `.get()` because the
//! workspace denies `indexing_slicing`, so the two cannot be textually
//! identical. `scripts/check-verus-async-trait-mirror.sh` fingerprints the
//! kernel between its `verus-mirror` markers and fails when it changes without
//! the recorded digest. `verus/async_trait_family_closure_witness.rs` supplies
//! the concrete witness and the seeded-fault refutations; the exhaustive and
//! property tests compare the real kernel with an independent oracle.
//!
//! Not covered: the key-to-index mapping, deduplication of edges and roots,
//! out-of-range successors (the kernel skips them; this model requires them in
//! bounds), and HIR extraction (roadmap item 10.1.2).

use vstd::prelude::*;

verus! {

// production-kernel-sha256: 6f56d0a2e3c07548bc0e733eb1b6cb4712bc10af80202d0498bc20ebd229ce68

/// Reports whether the sequence `a` holds the node `y`.
pub open spec fn seq_contains(a: Seq<usize>, y: int) -> bool {
    exists|q: int| 0 <= q < a.len() && #[trigger] a[q] as int == y
}

/// Reports whether `y` is a successor of `x` in `adj`.
pub open spec fn edge(adj: Seq<Vec<usize>>, x: int, y: int) -> bool {
    0 <= x < adj.len() && seq_contains(adj[x]@, y)
}

/// Returns the node set a visited bitmap denotes.
pub open spec fn nodes(visited: Seq<bool>) -> Set<int> {
    Set::new(|i: int| 0 <= i < visited.len() && visited[i])
}

/// Reports whether the node set `s` holds every root.
pub open spec fn contains_roots(roots: Seq<usize>, s: Set<int>) -> bool {
    forall|i: int| #[trigger] seq_contains(roots, i) ==> s.contains(i)
}

/// Reports whether the node set `s` is closed under the edges of `adj`.
pub open spec fn closed(adj: Seq<Vec<usize>>, s: Set<int>) -> bool {
    forall|x: int, y: int|
        #![trigger s.contains(x), edge(adj, x, y)]
        s.contains(x) && edge(adj, x, y) ==> s.contains(y)
}

/// Reports whether `s` is the least closed superset of `roots`.
pub open spec fn least_closed(adj: Seq<Vec<usize>>, roots: Seq<usize>, s: Set<int>) -> bool {
    contains_roots(roots, s) && closed(adj, s) && forall|t: Set<int>| contains_roots(roots, t)
        && closed(adj, t) ==> forall|y: int| s.contains(y) ==> t.contains(y)
}

/// The index bounds the kernel relies on.
pub open spec fn in_bounds(adj: Seq<Vec<usize>>, roots: Seq<usize>) -> bool {
    (forall|x: int, j: int| #![trigger adj[x]@[j]]
        0 <= x < adj.len() && 0 <= j < adj[x]@.len() ==> adj[x]@[j] < adj.len()) && (forall|i: int|
        #![trigger roots[i]]
        0 <= i < roots.len() ==> roots[i] < adj.len())
}

/// Every visited node lies in every closed superset of the roots.
pub open spec fn visited_in_closed(adj: Seq<Vec<usize>>, roots: Seq<usize>, visited: Seq<bool>) -> bool {
    forall|t: Set<int>| contains_roots(roots, t) && closed(adj, t) ==> forall|y: int|
        0 <= y < visited.len() && visited[y] ==> t.contains(y)
}

/// Expanded nodes are visited, and so are their successors except `excluded`.
///
/// The kernel marks a node expanded when it pops it, then visits that node's
/// successors, so it excludes the node in flight from the second half.
pub open spec fn expanded_ok(adj: Seq<Vec<usize>>, visited: Seq<bool>, expanded: Seq<bool>, excluded: int) -> bool {
    forall|j: int| 0 <= j < expanded.len() && expanded[j] ==> visited[j] && (j == excluded
        || forall|y: int| edge(adj, j, y) ==> visited[y])
}

/// Every visited, unexpanded node is queued, and the queue holds only visited
/// nodes.
pub open spec fn queue_ok(visited: Seq<bool>, expanded: Seq<bool>, queue: Seq<usize>) -> bool {
    (forall|y: int| 0 <= y < visited.len() && visited[y] && !expanded[y] ==> (exists|p: int|
        0 <= p < queue.len() && #[trigger] queue[p] as int == y)) && (forall|p: int|
        #![trigger queue[p]]
        0 <= p < queue.len() ==> {
            let member = queue[p] as int;
            0 <= member && member < visited.len() && visited[member] && !expanded[member]
        }) && (forall|p1: int, p2: int| 0 <= p1 < p2 < queue.len() ==> queue[p1] != queue[p2])
}

/// The successors of `node` below `upto` are in bounds and visited.
pub open spec fn successors_visited(adj: Seq<Vec<usize>>, visited: Seq<bool>, node: int, upto: int) -> bool {
    forall|q: int| 0 <= q < upto ==> #[trigger] adj[node]@[q] < visited.len()
        && visited[adj[node]@[q] as int]
}

/// Every root is visited.
pub open spec fn roots_visited(roots: Seq<usize>, visited: Seq<bool>) -> bool {
    forall|y: int| #[trigger] seq_contains(roots, y) ==> visited[y]
}

/// Counts the `false` entries of `s` from index `i` onwards.
pub open spec fn count_false_from(s: Seq<bool>, i: int) -> nat
    decreases s.len() - i
{
    if i >= s.len() { 0 } else {
        (if s[i] { 0nat } else { 1nat }) + count_false_from(s, i + 1)
    }
}

/// Counts the `false` entries of `s`.
pub open spec fn count_false(s: Seq<bool>) -> nat { count_false_from(s, 0) }

/// L-COUNT, part one: an update strictly below `i` cannot change the count.
proof fn lemma_count_false_from_update_above(s: Seq<bool>, j: int, i: int)
    requires
        0 <= j < i <= s.len(),
    ensures
        count_false_from(s.update(j, true), i) == count_false_from(s, i),
    decreases s.len() - i
{
    reveal_with_fuel(count_false_from, 2);
    assert(s.update(j, true).len() == s.len());
    if i < s.len() {
        assert(s.update(j, true)[i] == s[i]);
        lemma_count_false_from_update_above(s, j, i + 1);
    }
}

/// L-COUNT, part two: clearing one `false` entry lowers the count by one.
proof fn lemma_count_false_from_update(s: Seq<bool>, j: int, i: int)
    requires
        0 <= i <= j < s.len(),
        !s[j],
    ensures
        count_false_from(s.update(j, true), i) == count_false_from(s, i) - 1,
    decreases s.len() - i
{
    reveal_with_fuel(count_false_from, 2);
    assert(s.update(j, true).len() == s.len());
    if i == j {
        assert(s.update(j, true)[j]);
        lemma_count_false_from_update_above(s, j, j + 1);
    } else {
        assert(s.update(j, true)[i] == s[i]);
        lemma_count_false_from_update(s, j, i + 1);
    }
    reveal_with_fuel(count_false_from, 2);
}

/// Returns the nodes reachable from `roots` through `adj`.
///
/// Every successor and root must be in bounds. The kernel tolerates
/// out-of-range successors by skipping them; that tolerance is exercised by
/// the property tests rather than modelled here.
fn reachable_from(adj: &Vec<Vec<usize>>, roots: &Vec<usize>) -> (visited: Vec<bool>)
    requires
        in_bounds(adj@, roots@),
    ensures
        visited@.len() == adj@.len(),
        least_closed(adj@, roots@, nodes(visited@)),
{
    broadcast use vstd::std_specs::vec::group_vec_axioms;
    broadcast use vstd::seq::group_seq_axioms;
    let n = adj.len();
    assert(n == adj@.len());
    let mut visited: Vec<bool> = Vec::new();
    visited.resize(n, false);
    proof {
        assert(visited@.len() == n) by {
            broadcast use vstd::std_specs::vec::group_vec_axioms;
        };
    }

    let ghost mut expanded: Seq<bool> = Seq::new(n as nat, |_j: int| false);
    let mut worklist: Vec<usize> = Vec::new();

    let mut r: usize = 0;
    while r < roots.len()
        invariant
            r <= roots@.len(),
            n == adj@.len(),
            in_bounds(adj@, roots@),
            visited@.len() == n,
            expanded.len() == n as nat,
            forall|q: int| #![trigger roots@[q]] 0 <= q < r ==> visited@[roots@[q] as int],
            expanded_ok(adj@, visited@, expanded, -1),
            visited_in_closed(adj@, roots@, visited@),
            queue_ok(visited@, expanded, worklist@),
        decreases roots.len() - r
    {
        let root = roots[r];
        let ghost visited_before = visited@;
        let ghost worklist_before = worklist@;
        if !visited[root] {
            proof {
            }
            visited.set(root, true);
            worklist.push(root);
            proof {
                assert(seq_contains(roots@, root as int));
                assert forall|y: int| 0 <= y < n && visited@[y] && !expanded[y] implies (exists|
                    p: int,
                |
                    0 <= p < worklist@.len() && #[trigger] worklist@[p] as int == y) by {
                    if y == root as int {
                        assert(worklist@[worklist_before.len() as int] as int == y);
                    } else {
                        assert(visited_before[y]);
                        let p = choose|p: int|
                            0 <= p < worklist_before.len()
                                && #[trigger] worklist_before[p] as int == y;
                        assert(worklist@[p] as int == y);
                    }
                };
            }
        }
        r = r + 1;
    }


    while worklist.len() > 0
        invariant
            n == adj@.len(),
            in_bounds(adj@, roots@),
            visited@.len() == n,
            expanded.len() == n as nat,
            roots_visited(roots@, visited@),
            expanded_ok(adj@, visited@, expanded, -1),
            visited_in_closed(adj@, roots@, visited@),
            queue_ok(visited@, expanded, worklist@),
        decreases count_false(expanded)
    {
        let ghost expanded_before = expanded;
        let ghost worklist_before = worklist@;
        let node = worklist.pop().unwrap();
        proof {
            expanded = expanded.update(node as int, true);
            assert(expanded == expanded_before.update(node as int, true));
            lemma_count_false_from_update(expanded_before, node as int, 0);
            assert forall|y: int| 0 <= y < n && visited@[y] && !expanded[y] implies (exists|p:
                int|
                0 <= p < worklist@.len() && #[trigger] worklist@[p] as int == y) by {
                assert(!expanded_before[y]);
                let p = choose|p: int|
                    0 <= p < worklist_before.len()
                        && #[trigger] worklist_before[p] as int == y;
                assert(worklist@[p] as int == y);
            };
        }

        let mut j: usize = 0;
        while j < adj[node].len()
            invariant
                n == adj@.len(),
                in_bounds(adj@, roots@),
                j <= adj@[node as int]@.len(),
                0 <= node < n,
                visited@.len() == n,
                expanded.len() == n as nat,
                visited@[node as int],
                expanded[node as int],
                roots_visited(roots@, visited@),
                successors_visited(adj@, visited@, node as int, j as int),
                expanded_ok(adj@, visited@, expanded, node as int),
                visited_in_closed(adj@, roots@, visited@),
                queue_ok(visited@, expanded, worklist@),
            decreases adj@[node as int]@.len() - j
        {
            let successor = adj[node][j];
            let ghost visited_before = visited@;
            let ghost worklist_before = worklist@;
            if !visited[successor] {
                proof {
                    assert(seq_contains(adj@[node as int]@, successor as int)) by {
                        assert(adj@[node as int]@[j as int] as int == successor as int);
                    }
                    assert(edge(adj@, node as int, successor as int)) by {
                        assert(0 <= node < n);
                    }
                    assert(!visited_before[successor as int]);
                }
                visited.set(successor, true);
                worklist.push(successor);
                proof {
                    lemma_count_false_from_update(visited_before, successor as int, 0);
                    assert forall|y: int| 0 <= y < n && visited@[y] && !expanded[y]
                        implies (exists|p: int|
                        0 <= p < worklist@.len() && #[trigger] worklist@[p] as int == y) by {
                        if y == successor as int {
                            assert(worklist@[worklist_before.len() as int] as int == y);
                        } else {
                            assert(visited_before[y]);
                            let p = choose|p: int|
                                0 <= p < worklist_before.len()
                                    && #[trigger] worklist_before[p] as int == y;
                            assert(worklist@[p] as int == y);
                        }
                    };
                }
            }
            j = j + 1;
        }

    }

    proof {
        let visited_set = nodes(visited@);
        assert forall|y: int| 0 <= y < n && #[trigger] visited@[y] implies expanded[y] by {
            assert(!expanded[y] ==> (exists|p: int|
                0 <= p < worklist@.len() && #[trigger] worklist@[p] as int == y));
        };
        assert(contains_roots(roots@, visited_set)) by {
            assert forall|i: int| #[trigger] seq_contains(roots@, i)
                implies visited_set.contains(i) by {
                assert(visited@[i]);
            };
        };
        assert(closed(adj@, visited_set)) by {
            assert forall|x: int, y: int|
                visited_set.contains(x) && edge(adj@, x, y) implies visited_set.contains(y) by {
                assert(0 <= x < n && visited@[x]);
                assert(expanded[x]);
                let q = choose|q: int|
                    0 <= q < adj@[x]@.len() && #[trigger] adj@[x]@[q] as int == y;
                assert(adj@[x]@[q] as int == y);
                assert(adj@[x]@[q] < n);
                assert(visited@[y]);
            };
        };
        assert forall|t: Set<int>| contains_roots(roots@, t) && closed(adj@, t)
            implies forall|y: int| visited_set.contains(y) ==> t.contains(y) by {
            assert forall|y: int| visited_set.contains(y) implies t.contains(y) by {
                assert(visited@[y]);
            };
        };
    }

    visited
}

/// Executes the kernel on the witness graph and pins the result.
///
/// The chain `0 -> 1 -> 2` forces nodes `1` and `2` into any closed superset of
/// the root, and `{0, 1, 2}` is closed and omits the isolated node `3`, so the
/// kernel's answer is exactly `{0, 1, 2}`.
fn exec_witness() {
    broadcast use vstd::std_specs::vec::group_vec_axioms;
    broadcast use vstd::seq::group_seq_axioms;
    let adjacency: Vec<Vec<usize>> = vec![vec![1], vec![2], vec![], vec![]];
    let roots: Vec<usize> = vec![0];
    let visited = reachable_from(&adjacency, &roots);
    proof {
        let reached = nodes(visited@);
        let chain = Set::new(|i: int| i == 0 || i == 1 || i == 2);
        assert(visited@.len() == 4);
        assert(seq_contains(roots@, 0int)) by {
            assert(roots@[0] == 0usize);
        };
        assert(seq_contains(seq![1usize], 1int)) by {
            assert(seq![1usize][0] == 1usize);
        };
        assert(seq_contains(seq![2usize], 2int)) by {
            assert(seq![2usize][0] == 2usize);
        };
        assert(edge(adjacency@, 0int, 1int));
        assert(edge(adjacency@, 1int, 2int));
        assert(reached.contains(0int));
        assert(reached.contains(1int));
        assert(reached.contains(2int));
        assert(contains_roots(roots@, chain));
        assert(!chain.contains(3int));
        assert(!reached.contains(3int));
    }
    assert(visited@[2int]);
    assert(!visited@[3int]);
}

fn main() {
}

} // verus!