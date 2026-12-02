//! Verus witness for the async-trait family closure characterization.
//!
//! `verus/async_trait_family_closure.rs` proves that the worklist kernel
//! returns a set with three properties: it contains the roots, it is closed
//! under edges, and it is a subset of every set with those two properties.
//! Exactly one set has those properties, so the kernel's result is pinned only
//! if such a set exists and is determined. This file supplies the concrete
//! witness the closure proof cannot: on the graph `0 -> 1 -> 2` with the
//! isolated node `3` and the single root `0`, the least closed superset is
//! `{0, 1, 2}`.
//!
//! The specification block is restated here rather than shared, because each
//! Verus file is verified on its own. Keep it in step with
//! `verus/async_trait_family_closure.rs`; the two are compared by review, and
//! the closure file owns the kernel mirror digest.

use vstd::prelude::*;

verus! {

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

/// The witness closed set `{0, 1, 2}`.
pub open spec fn chain_closed_set() -> Set<int> {
    Set::new(|i: int| i == 0 || i == 1 || i == 2)
}

/// The witness graph `0 -> 1 -> 2` with the isolated node `3` and root `0`.
pub open spec fn is_chain_graph(adj: Seq<Vec<usize>>, roots: Seq<usize>) -> bool {
    adj.len() == 4 && adj[0]@ == seq![1usize] && adj[1]@ == seq![2usize] && adj[2]@ =~= Seq::<
        usize,
    >::empty() && adj[3]@ =~= Seq::<usize>::empty() && roots.len() == 1 && roots[0] == 0usize
}

/// A singleton sequence holds its own element.
proof fn lemma_singleton_contains(v: usize)
    ensures
        seq_contains(seq![v], v as int),
{
    assert(seq![v][0] == v);
}

/// Non-vacuity: `{0, 1, 2}` is the least closed superset of `{0}`.
///
/// The first two conjuncts show that `{0, 1, 2}` qualifies. The third shows
/// that every closed superset of the roots contains `1` and `2`, so the
/// closure cannot be smaller; the last shows that `3` is not forced, so it
/// cannot be larger. Together with the uniqueness lemma in
/// `async_trait_family_closure.rs`, which turns the characterization into a
/// single set, this pins the kernel's answer on the witness graph.
proof fn lemma_chain_closed_and_isolated(adj: Seq<Vec<usize>>, roots: Seq<usize>, s: Set<int>)
    requires
        is_chain_graph(adj, roots),
        s == chain_closed_set(),
    ensures
        least_closed(adj, roots, s),
        !s.contains(3int),
{
    assert forall|i: int| seq_contains(roots, i) implies s.contains(i) by {
        let q = choose|q: int|
            0 <= q < roots.len() && #[trigger] roots[q] as int == i;
        assert(roots[q] == 0usize);
    };
    assert(closed(adj, s)) by {
        assert forall|x: int, y: int| s.contains(x) && edge(adj, x, y) implies s.contains(y) by {
            assert(0 <= x < 4);
            assert(seq_contains(adj[x]@, y));
            if x == 0 || x == 1 {
            } else if x == 2 || x == 3 {
                assert(!seq_contains(adj[x]@, y));
            }
        };
    };
    assert forall|t: Set<int>| contains_roots(roots, t) && closed(adj, t) implies t.contains(
        2int,
    ) && t.contains(1int) by {
        lemma_singleton_contains(1usize);
        lemma_singleton_contains(2usize);
        assert(edge(adj, 0int, 1int)) by {
            assert(adj[0]@ == seq![1usize]);
        };
        assert(edge(adj, 1int, 2int)) by {
            assert(adj[1]@ == seq![2usize]);
        };
        assert(seq_contains(roots, 0int)) by {
            assert(roots[0] == 0usize);
        };
    };
    assert(!s.contains(3int));
}

/// The least closed superset is unique, so the characterization pins one set.
proof fn lemma_least_closed_unique(
    adj: Seq<Vec<usize>>,
    roots: Seq<usize>,
    a: Set<int>,
    b: Set<int>,
)
    requires
        least_closed(adj, roots, a),
        least_closed(adj, roots, b),
    ensures
        a == b,
{
    broadcast use vstd::set::group_set_axioms;
    assert(a.subset_of(b));
    assert(b.subset_of(a));
    assert(a =~= b);
}

/// Reports whether `y` lies in the least closed superset of `roots`.
pub open spec fn reachable(adj: Seq<Vec<usize>>, roots: Seq<usize>, y: int) -> bool {
    forall|s: Set<int>| contains_roots(roots, s) && closed(adj, s) ==> s.contains(y)
}

/// Reports that a closed superset of the roots omits `y`, refuting `y`.
proof fn lemma_not_reachable(adj: Seq<Vec<usize>>, roots: Seq<usize>, y: int, s: Set<int>)
    requires
        contains_roots(roots, s),
        closed(adj, s),
        !s.contains(y),
    ensures
        !reachable(adj, roots, y),
{
}

/// Seeded fault: a kernel that never queued a newly visited node returns `{0}`
/// on the witness graph, and one that queued only the roots but merely marked
/// their successors returns `{0, 1}`. Both are wrong, because node `2` is
/// forced by the closure and is not a root.
proof fn lemma_chain_refutes_roots_only()
    ensures
        forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
            ==> reachable(adj, roots, 2int) && !seq_contains(roots, 2int),
{
    assert forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
        implies reachable(adj, roots, 2int) && !seq_contains(roots, 2int) by {
        lemma_chain_closed_and_isolated(adj, roots, chain_closed_set());
        assert forall|s: Set<int>| contains_roots(roots, s) && closed(adj, s) implies
            s.contains(2int) by {
        };
        assert(!seq_contains(roots, 2int)) by {
            if seq_contains(roots, 2int) {
                let q = choose|q: int|
                    0 <= q < roots.len() && #[trigger] roots[q] as int == 2int;
                assert(roots[q] == 0usize);
            }
        };
    };
}

/// Seeded fault: a kernel that seeded `visited` with every node returns
/// `{0, 1, 2, 3}`. The witness graph refutes that too, because `{0, 1, 2}` is
/// closed and omits `3`.
proof fn lemma_chain_refutes_mark_all()
    ensures
        forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
            ==> !reachable(adj, roots, 3int),
{
    assert forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
        implies !reachable(adj, roots, 3int) by {
        lemma_chain_closed_and_isolated(adj, roots, chain_closed_set());
        lemma_not_reachable(adj, roots, 3int, chain_closed_set());
    };
}

/// Reports that the witness set is the least closed superset of the roots.
proof fn lemma_chain_is_least()
    ensures
        forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
            ==> least_closed(adj, roots, chain_closed_set()),
{
    assert forall|adj: Seq<Vec<usize>>, roots: Seq<usize>| #[trigger] is_chain_graph(adj, roots)
        implies least_closed(adj, roots, chain_closed_set()) by {
        lemma_chain_closed_and_isolated(adj, roots, chain_closed_set());
    };
}

/// Reports that the witness set denotes the bitmap `{true, true, true, false}`.
fn exec_witness() {
    broadcast use vstd::std_specs::vec::group_vec_axioms;
    broadcast use vstd::seq::group_seq_axioms;
    let visited: Vec<bool> = vec![true, true, true, false];
    let roots: Vec<usize> = vec![0];
    proof {
        assert(nodes(visited@) == chain_closed_set());
        lemma_chain_is_least();
    }
    assert(nodes(visited@).contains(2int));
    assert(!nodes(visited@).contains(3int));
}

fn main() {
}

} // verus!
