//! `L-ADJACENT-IMPLIES-PAIRWISE` for the rewrite edit-plan proof.
//!
//! Checking each adjacent pair of a start-sorted edit list is enough to
//! establish pairwise disjointness, which is the claim the kernel's
//! adjacent-pair check relies on.

use vstd::prelude::*;

verus! {

use super::model::{Edit, adjacent_disjoint, pairwise_disjoint};

/// `L-ADJACENT-IMPLIES-PAIRWISE`: adjacent-pair checking is enough.
///
/// The proof is by induction on the list. The head's end is at or before the
/// second edit's start; the recursive hypothesis says the second edit's end is
/// at or before every later edit's start; transitivity carries the head's end
/// across.
pub proof fn lemma_adjacent_implies_pairwise(edits: Seq<Edit>)
    requires adjacent_disjoint(edits),
    ensures pairwise_disjoint(edits),
    decreases edits.len()
{
    if edits.len() <= 1 {
        assert forall|i: int, j: int| 0 <= i < j < edits.len() implies
            edits[i].start < edits[j].start && edits[i].end <= edits[j].start
        by {
            assert(false);
        }
    } else {
        let first = edits[0];
        let tail = edits.subrange(1, edits.len() as int);
        reveal(adjacent_disjoint);
        assert(adjacent_disjoint(tail));
        assert(tail.len() == edits.len() - 1);
        lemma_adjacent_implies_pairwise(tail);
        assert(tail[0] == edits[1]);
        assert(tail[0].start <= tail[0].end);
        assert forall|i: int, j: int| 0 <= i < j < edits.len() implies
            edits[i].start < edits[j].start && edits[i].end <= edits[j].start
        by {
            if i == 0 {
                if j == 1 {
                    assert(first.start < edits[1].start && first.end <= edits[1].start);
                } else {
                    assert(tail[j - 1] == edits[j]);
                    assert(tail[0].start < tail[j - 1].start
                        && tail[0].end <= tail[j - 1].start);
                    assert(first.start < edits[1].start);
                    assert(first.end <= edits[1].start);
                    assert(edits[1].start <= edits[1].end);
                    assert(edits[1].end <= edits[j].start);
                }
            } else {
                assert(tail[i - 1] == edits[i]);
                assert(tail[j - 1] == edits[j]);
                assert(tail[i - 1].start < tail[j - 1].start
                    && tail[i - 1].end <= tail[j - 1].start);
            }
        }
    }
}


} // verus!
