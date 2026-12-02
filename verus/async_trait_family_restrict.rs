//! Verus proof of local restriction for the async-trait family closure.
//!
//! The 10.1.2 extractor records only local traits as keys and drops foreign
//! traits from supertrait bounds and dyn-use sites. This file proves that the
//! loss is harmless for local nodes. Given a graph whose local-to-local edges
//! and local roots are exactly those of the restricted graph, and given that
//! no edge enters a local node from a non-local one, a local node lies in the
//! least closed superset of the roots in the full graph exactly when it lies in
//! the least closed superset in the restricted graph.
//!
//! The no-foreign-to-local-edge premise is axiom A-CRATE-DAG: a trait in crate
//! `C` can name only traits from `C` or from crates `C` depends on, and crate
//! dependencies are acyclic, so no foreign trait has a local supertrait. The
//! counterexample below shows the premise cannot be dropped.
//!
//! The specification block is restated from
//! `verus/async_trait_family_closure.rs` rather than shared, because each Verus
//! file is verified on its own. Keep the two in step.

use vstd::prelude::*;

verus! {

/// Reports whether the sequence `a` holds the node `y`.
pub open spec fn seq_contains(a: Seq<usize>, y: int) -> bool {
    exists|q: int| 0 <= q < a.len() && #[trigger] a[q] as int == y
}

/// Reports whether `y` is a successor of `x` in `adj`.
pub open spec fn edge(adj: Seq<Seq<usize>>, x: int, y: int) -> bool {
    0 <= x < adj.len() && seq_contains(adj[x], y)
}

/// Reports whether the node set `s` holds every root.
pub open spec fn contains_roots(roots: Seq<usize>, s: Set<int>) -> bool {
    forall|i: int| #[trigger] seq_contains(roots, i) ==> s.contains(i)
}

/// Reports whether the node set `s` is closed under the edges of `adj`.
pub open spec fn closed(adj: Seq<Seq<usize>>, s: Set<int>) -> bool {
    forall|x: int, y: int|
        #![trigger s.contains(x), edge(adj, x, y)]
        s.contains(x) && edge(adj, x, y) ==> s.contains(y)
}

/// Reports whether `y` lies in the least closed superset of `roots`.
pub open spec fn reachable(adj: Seq<Seq<usize>>, roots: Seq<usize>, y: int) -> bool {
    forall|s: Set<int>| contains_roots(roots, s) && closed(adj, s) ==> s.contains(y)
}

/// Reports whether `adj_l`/`roots_l` are the restriction of `adj`/`roots` to
/// the local nodes.
pub open spec fn is_local_restriction(
    adj: Seq<Seq<usize>>,
    roots: Seq<usize>,
    local: Set<int>,
    adj_l: Seq<Seq<usize>>,
    roots_l: Seq<usize>,
) -> bool {
    (forall|x: int, y: int| edge(adj_l, x, y) <==> local.contains(x) && local.contains(y)
        && edge(adj, x, y)) && (forall|y: int| seq_contains(roots_l, y) <==> local.contains(y)
        && seq_contains(roots, y)) && (forall|x: int, y: int| edge(adj, x, y)
        && local.contains(y) ==> local.contains(x))
}

/// V-RESTRICT: local nodes keep their reachability under restriction.
///
/// The forward direction extends any closed superset of the restricted roots
/// with every non-local node; the no-foreign-to-local-edge premise keeps that
/// set closed. The backward direction intersects a closed superset of the full
/// roots with the local nodes.
proof fn lemma_restriction_preserves(
    adj: Seq<Seq<usize>>,
    roots: Seq<usize>,
    local: Set<int>,
    adj_l: Seq<Seq<usize>>,
    roots_l: Seq<usize>,
    y: int,
)
    requires
        is_local_restriction(adj, roots, local, adj_l, roots_l),
        local.contains(y),
    ensures
        reachable(adj, roots, y) <==> reachable(adj_l, roots_l, y),
{
    broadcast use vstd::set::group_set_axioms;
    if reachable(adj, roots, y) {
        assert forall|s_l: Set<int>| contains_roots(roots_l, s_l) && closed(adj_l, s_l) implies
            s_l.contains(y) by {
            let s = s_l.union(Set::new(|x: int| !local.contains(x)));
            assert(contains_roots(roots, s)) by {
                assert forall|i: int| seq_contains(roots, i) implies s.contains(i) by {
                    if local.contains(i) {
                        assert(seq_contains(roots_l, i));
                        assert(s_l.contains(i));
                    } else {
                        assert(s.contains(i));
                    }
                };
            };
            assert(closed(adj, s)) by {
                assert forall|x: int, z: int| s.contains(x) && edge(adj, x, z) implies
                    s.contains(z) by {
                    if local.contains(x) {
                        assert(s_l.contains(x));
                        if local.contains(z) {
                            assert(edge(adj_l, x, z));
                            assert(s_l.contains(z));
                        }
                    } else {
                        assert(s.contains(z));
                    }
                };
            };
            assert(s.contains(y));
            assert(s_l.contains(y));
        };
    }
    if reachable(adj_l, roots_l, y) {
        assert forall|s: Set<int>| contains_roots(roots, s) && closed(adj, s) implies
            s.contains(y) by {
            let s_l = s.intersect(local);
            assert(contains_roots(roots_l, s_l)) by {
                assert forall|i: int| seq_contains(roots_l, i) implies s_l.contains(i) by {
                    assert(local.contains(i) && seq_contains(roots, i));
                    assert(s.contains(i));
                };
            };
            assert(closed(adj_l, s_l)) by {
                assert forall|x: int, z: int| s_l.contains(x) && edge(adj_l, x, z) implies
                    s_l.contains(z) by {
                    assert(s.contains(x) && local.contains(x));
                    assert(local.contains(z) && edge(adj, x, z));
                    assert(s.contains(z));
                };
            };
            assert(s_l.contains(y));
            assert(s.contains(y));
        };
    }
}

/// Reports whether a node is a member of the local node set used below.
pub open spec fn is_local_node(i: int) -> bool {
    i == 0 || i == 1
}

/// The local nodes `{0, 1}`.
pub open spec fn example_local() -> Set<int> {
    Set::new(|i: int| is_local_node(i))
}

/// The full example graph: `0 -> 1` is local, `0 -> 2` leaves the crate.
pub open spec fn example_adj() -> Seq<Seq<usize>> {
    seq![seq![1usize, 2usize], seq![], seq![]]
}

/// The full example graph with the foreign entry `2 -> 1`.
pub open spec fn example_adj_entry() -> Seq<Seq<usize>> {
    seq![seq![1usize, 2usize], seq![], seq![1usize]]
}

/// The restricted example graph keeps only the local edge `0 -> 1`.
pub open spec fn example_adj_local() -> Seq<Seq<usize>> {
    seq![seq![1usize], seq![], seq![]]
}

/// Reports whether `y` occurs in the sequence `[v]`.
proof fn lemma_singleton_member(v: usize, y: int)
    ensures
        seq_contains(seq![v], y) <==> y == v as int,
{
    if y == v as int {
        assert(seq![v][0] == v);
    } else {
        assert(!seq_contains(seq![v], y));
    }
}

/// Reports whether `y` occurs in the sequence `[a, b]`.
proof fn lemma_pair_member(a: usize, b: usize, y: int)
    ensures
        seq_contains(seq![a, b], y) <==> (y == a as int || y == b as int),
{
    if y == a as int || y == b as int {
        if y == a as int {
            assert(seq![a, b][0] == a);
        } else {
            assert(seq![a, b][1] == b);
        }
    } else {
        assert(!seq_contains(seq![a, b], y));
    }
}

/// A successor of a root lies in every closed superset of the roots.
proof fn lemma_root_successor(
    adj: Seq<Seq<usize>>,
    roots: Seq<usize>,
    s: Set<int>,
    r: int,
    y: int,
)
    requires
        contains_roots(roots, s),
        closed(adj, s),
        seq_contains(roots, r),
        edge(adj, r, y),
    ensures
        s.contains(y),
{
    assert(s.contains(r));
}

/// A closed superset of the roots that omits `y` refutes `y`'s reachability.
proof fn lemma_unreachable(
    adj: Seq<Seq<usize>>,
    roots: Seq<usize>,
    y: int,
    s: Set<int>,
)
    requires
        contains_roots(roots, s),
        closed(adj, s),
        !s.contains(y),
    ensures
        !reachable(adj, roots, y),
{
}

/// `{0, 1}` is closed under the restricted graph, holds the root, and omits
/// the foreign node `2`.
proof fn lemma_local_only_closed_set()
    ensures
        contains_roots(seq![0usize], example_local()),
        closed(example_adj_local(), example_local()),
        !example_local().contains(2int),
{
    lemma_singleton_member(1usize, 1int);
    lemma_singleton_member(1usize, 0int);
    lemma_singleton_member(1usize, 2int);
    assert forall|x: int, y: int| example_local().contains(x) && edge(
        example_adj_local(),
        x,
        y,
    ) implies example_local().contains(y) by {
        lemma_singleton_member(1usize, y);
    };
}

/// Non-vacuity: the premises hold with a non-empty foreign part.
///
/// The root reaches the foreign node `2` in the full graph, so the foreign
/// part is non-empty and genuinely reachable; the restricted graph drops it
/// while keeping the local nodes' reachability unchanged.
proof fn lemma_example_premises()
    ensures
        is_local_restriction(
            example_adj(),
            seq![0usize],
            example_local(),
            example_adj_local(),
            seq![0usize],
        ),
        reachable(example_adj(), seq![0usize], 1int),
        reachable(example_adj_local(), seq![0usize], 1int),
        reachable(example_adj(), seq![0usize], 2int),
        !reachable(example_adj_local(), seq![0usize], 2int),
{
    lemma_singleton_member(0usize, 0int);
    lemma_local_only_closed_set();
    assert(is_local_restriction(
        example_adj(),
        seq![0usize],
        example_local(),
        example_adj_local(),
        seq![0usize],
    )) by {
        assert forall|x: int, y: int| edge(example_adj_local(), x, y) <==> is_local_node(
            x,
        ) && is_local_node(y) && edge(example_adj(), x, y) by {
            lemma_singleton_member(1usize, y);
            if x == 0 {
                lemma_pair_member(1usize, 2usize, y);
            }
        };
        assert forall|y: int| seq_contains(seq![0usize], y) <==> is_local_node(y)
            && seq_contains(seq![0usize], y) by {
        };
        assert forall|x: int, y: int| edge(example_adj(), x, y) && is_local_node(y) ==>
            is_local_node(x) by {
            lemma_pair_member(1usize, 2usize, y);
        };
    };
    assert(reachable(example_adj(), seq![0usize], 1int)) by {
        assert forall|s: Set<int>| contains_roots(seq![0usize], s) && closed(
            example_adj(),
            s,
        ) implies s.contains(1int) by {
            lemma_root_successor(example_adj(), seq![0usize], s, 0int, 1int);
        };
    };
    assert(reachable(example_adj_local(), seq![0usize], 1int)) by {
        assert forall|s: Set<int>| contains_roots(seq![0usize], s) && closed(
            example_adj_local(),
            s,
        ) implies s.contains(1int) by {
            lemma_root_successor(example_adj_local(), seq![0usize], s, 0int, 1int);
        };
    };
    assert(reachable(example_adj(), seq![0usize], 2int)) by {
        assert forall|s: Set<int>| contains_roots(seq![0usize], s) && closed(
            example_adj(),
            s,
        ) implies s.contains(2int) by {
            lemma_root_successor(example_adj(), seq![0usize], s, 0int, 2int);
        };
    };
    lemma_unreachable(example_adj_local(), seq![0usize], 2int, example_local());
}

/// Counterexample: without the no-foreign-to-local-edge premise the lemma
/// fails.
///
/// With the foreign edge `2 -> 1`, the full graph reaches `1` from the root
/// `2`. The restricted graph keeps only the local edge `0 -> 1` and drops the
/// root, so with no roots at all `1` is not reachable there.
proof fn lemma_foreign_entry_breaks_restriction()
    ensures
        reachable(example_adj_entry(), seq![2usize], 1int),
        !reachable(example_adj_local(), Seq::<usize>::empty(), 1int),
{
    lemma_singleton_member(1usize, 1int);
    lemma_singleton_member(2usize, 2int);
    assert(reachable(example_adj_entry(), seq![2usize], 1int)) by {
        assert forall|s: Set<int>| contains_roots(seq![2usize], s) && closed(
            example_adj_entry(),
            s,
        ) implies s.contains(1int) by {
            lemma_root_successor(example_adj_entry(), seq![2usize], s, 2int, 1int);
        };
    };
    lemma_unreachable(
        example_adj_local(),
        Seq::<usize>::empty(),
        1int,
        Set::<int>::empty(),
    );
}

fn main() {
}

} // verus!