//! Well-formedness helpers for the rewrite edit-plan proof.
//!
//! These lemmas show that well-formedness passes to a subrange of the edit
//! list and to the edits before the last over the body prefix they act on.

use vstd::prelude::*;

verus! {

use super::model::{
    Edit, edits_before_last, forward_range, last_edit, pairwise_disjoint, prefix_before,
    slice_of, well_formed,
};

/// Well-formedness restricted to a subrange of the edit list.
pub proof fn lemma_well_formed_subrange(
    body: Seq<u8>,
    edits: Seq<Edit>,
    lo: int,
    hi: int,
)
    requires
        well_formed(body, edits),
        0 <= lo <= hi <= edits.len(),
    ensures
        well_formed(body, edits.subrange(lo, hi)),
{
    let sub = edits.subrange(lo, hi);
    assert forall|index: int| 0 <= index < sub.len() implies
        sub[index].start <= sub[index].end
            && sub[index].end <= body.len()
            && slice_of(body, sub[index].start, sub[index].end) != sub[index].replacement
    by {
        assert(sub[index] == edits[index + lo]);
    }
    assert forall|i: int, j: int| 0 <= i < j < sub.len() implies
        sub[i].start < sub[j].start && sub[i].end <= sub[j].start
    by {
        assert(sub[i] == edits[i + lo]);
        assert(sub[j] == edits[j + lo]);
        assert(0 <= i + lo < j + lo < edits.len());
    }
}

/// Well-formedness of the edits before the last, over the body prefix they act
/// on.
pub proof fn lemma_well_formed_before_last(body: Seq<u8>, edits: Seq<Edit>)
    requires
        well_formed(body, edits),
        edits.len() >= 1,
    ensures
        well_formed(prefix_before(body, last_edit(edits)), edits_before_last(edits)),
{
    let last = last_edit(edits);
    let earlier = edits_before_last(edits);
    let body_prefix = prefix_before(body, last);
    assert(body_prefix.len() == last.start as int);
    assert(earlier.len() == edits.len() - 1);
    assert forall|index: int| 0 <= index < earlier.len() implies
        earlier[index].start <= earlier[index].end
            && earlier[index].end <= body_prefix.len()
            && slice_of(
                body_prefix,
                earlier[index].start,
                earlier[index].end,
            ) != earlier[index].replacement
    by {
        assert(earlier[index] == edits[index]);
        assert(edits[index].end <= last.start);
        assert(slice_of(
            body_prefix,
            earlier[index].start,
            earlier[index].end,
        ) =~= slice_of(body, earlier[index].start, earlier[index].end))
        by {
            body.lemma_slice_of_slice(
                0,
                last.start as int,
                earlier[index].start as int,
                earlier[index].end as int,
            );
        }
    }
    assert forall|i: int, j: int| 0 <= i < j < earlier.len() implies
        earlier[i].start < earlier[j].start && earlier[i].end <= earlier[j].start
    by {
        assert(earlier[i] == edits[i]);
        assert(earlier[j] == edits[j]);
        assert(0 <= i < j < edits.len());
    }
}

/// The forward-cursor application over a bounded slice agrees with the same
/// application over the body's prefix of that length.
pub proof fn lemma_forward_range_prefix(
    body: Seq<u8>,
    edits: Seq<Edit>,
    cursor: nat,
    bound: nat,
)
    requires
        well_formed(body, edits),
        bound <= body.len(),
        forall|index: int| 0 <= index < edits.len() ==> edits[index].end <= bound,
        cursor <= bound,
        forall|index: int| 0 <= index < edits.len() ==> cursor <= edits[index].start,
    ensures
        forward_range(body, edits, cursor, bound) =~= forward_range(
            body.subrange(0, bound as int),
            edits,
            cursor,
            bound,
        ),
    decreases edits.len()
{
    let prefix = body.subrange(0, bound as int);
    if edits.len() == 0 {
        body.lemma_slice_of_slice(0, bound as int, cursor as int, bound as int);
        assert(forward_range(body, edits, cursor, bound)
            =~= body.subrange(cursor as int, bound as int));
        assert(forward_range(prefix, edits, cursor, bound)
            =~= prefix.subrange(cursor as int, bound as int));
    } else if edits.len() == 1 {
        let first = edits[0];
        let rest = edits.subrange(1, edits.len() as int);
        assert(rest.len() == 0);
        body.lemma_slice_of_slice(
            0,
            bound as int,
            cursor as int,
            first.start as int,
        );
        body.lemma_slice_of_slice(
            0,
            bound as int,
            first.end as int,
            bound as int,
        );
        assert(slice_of(body, cursor, first.start) =~= slice_of(
            prefix,
            cursor,
            first.start,
        ));
        assert(forward_range(body, rest, first.end, bound) =~= body.subrange(
            first.end as int,
            bound as int,
        ));
        assert(forward_range(prefix, rest, first.end, bound) =~= prefix.subrange(
            first.end as int,
            bound as int,
        ));
        assert(prefix.subrange(first.end as int, bound as int)
            =~= body.subrange(first.end as int, bound as int));
    } else {
        let first = edits[0];
        let rest = edits.subrange(1, edits.len() as int);
        lemma_tail_len(edits);
        lemma_well_formed_subrange(body, edits, 1, edits.len() as int);
        assert(rest[0] == edits[1]);
        assert forall|index: int| 0 <= index < rest.len() implies
            first.end <= rest[index].start
        by {
            assert(rest[index] == edits[index + 1]);
            assert(0 < index + 1 < edits.len());
        }
        assert forall|index: int| 0 <= index < rest.len() implies
            rest[index].end <= bound
        by {
            assert(rest[index] == edits[index + 1]);
        }
        assert forall|index: int| 0 <= index < rest.len() implies
            first.end <= rest[index].start
        by {
            assert(rest[index] == edits[index + 1]);
            assert(0 < index + 1 < edits.len());
        }
        lemma_forward_range_prefix(body, rest, first.end, bound);
        body.lemma_slice_of_slice(
            0,
            bound as int,
            cursor as int,
            first.start as int,
        );
        assert(slice_of(body, cursor, first.start) =~= slice_of(
            prefix,
            cursor,
            first.start,
        ));
    }
}

/// Give the solver the sequence-length decrease of a one-element-shorter
/// suffix, which keeps the recursive lemmas in the well-founded fragment.
pub proof fn lemma_tail_len(edits: Seq<Edit>)
    requires edits.len() >= 1,
    ensures edits.subrange(1, edits.len() as int).len() == edits.len() - 1,
{
}

/// Give the solver the equality of the earlier-edit tail of input and output
/// lists: `edits_before_last(edits[1..]) == edits_before_last(edits)[1..]`.
pub proof fn lemma_earlier_tail(edits: Seq<Edit>)
    requires edits.len() >= 2,
    ensures
        edits_before_last(edits.subrange(1, edits.len() as int))
            =~= edits_before_last(edits).subrange(1, edits_before_last(edits).len() as int),
{
    let len = edits.len() as int;
    let rest = edits.subrange(1, len);
    let earlier = edits_before_last(edits);
    assert(rest.len() == len - 1);
    assert(earlier.len() == len - 1);
    assert(rest.subrange(0, (rest.len() - 1) as int)
        =~= edits.subrange(1, len - 1));
    assert(earlier.subrange(1, earlier.len() as int)
        =~= edits.subrange(1, len - 1));
}

/// Appending a final edit to a well-formed list appends its replacement and the
/// trailing bytes to the forward application.
pub proof fn lemma_forward_range_snoc(
    body: Seq<u8>,
    edits: Seq<Edit>,
    cursor: nat,
    stop: nat,
)
    requires
        well_formed(body, edits),
        edits.len() >= 1,
        stop <= body.len(),
        forall|index: int| 0 <= index < edits.len() ==> edits[index].end <= stop,
        forall|index: int| 0 <= index < edits.len() ==> cursor <= edits[index].start,
    ensures
        forward_range(body, edits, cursor, stop) =~= forward_range(
            body,
            edits_before_last(edits),
            cursor,
            last_edit(edits).start,
        ) + last_edit(edits).replacement + body.subrange(
            last_edit(edits).end as int,
            stop as int,
        ),
    decreases edits.len()
{
    let last = last_edit(edits);
    let earlier = edits_before_last(edits);
    let len = edits.len() as int;
    if edits.len() == 1 {
        assert(last == edits[0]);
        assert(earlier.len() == 0);
        reveal_with_fuel(forward_range, 2);
        reveal_with_fuel(last_edit, 1);
        reveal_with_fuel(edits_before_last, 1);
        reveal_with_fuel(slice_of, 1);
        assert(forward_range(body, edits, cursor, stop) =~= slice_of(
            body,
            cursor,
            edits[0].start,
        ) + edits[0].replacement + body.subrange(
            edits[0].end as int,
            stop as int,
        ));
        assert(forward_range(body, edits, cursor, stop) =~= slice_of(
            body,
            cursor,
            last.start,
        ) + last.replacement + body.subrange(last.end as int, stop as int));
        assert(forward_range(body, earlier, cursor, last.start)
            =~= body.subrange(cursor as int, last.start as int));
        assert(slice_of(body, cursor, last.start)
            =~= body.subrange(cursor as int, last.start as int));
    } else {
        let first = edits[0];
        let rest = edits.subrange(1, len);
        lemma_tail_len(edits);
        lemma_well_formed_subrange(body, edits, 1, len);
        lemma_earlier_tail(edits);
        assert(rest.len() == len - 1);
        assert(rest.len() >= 1);
        assert(rest[rest.len() - 1] == edits[len - 1]);
        assert(last == rest[rest.len() - 1]);
        assert forall|index: int| 0 <= index < rest.len() implies
            first.end <= rest[index].start
        by {
            assert(rest[index] == edits[index + 1]);
            assert(0 < index + 1 < len);
        }
        assert forall|index: int| 0 <= index < rest.len() implies
            rest[index].end <= stop
        by {
            assert(rest[index] == edits[index + 1]);
        }
        lemma_forward_range_snoc(body, rest, first.end, stop);
        assert(forward_range(body, edits, cursor, stop) =~= slice_of(
            body,
            cursor,
            first.start,
        ) + first.replacement + forward_range(body, rest, first.end, stop));
        assert(forward_range(body, edits_before_last(edits), cursor, last.start)
            =~= slice_of(body, cursor, first.start) + first.replacement
                + forward_range(
                    body,
                    edits_before_last(edits).subrange(
                        1,
                        edits_before_last(edits).len() as int,
                    ),
                    first.end,
                    last.start,
                ));
        assert(forward_range(body, rest, first.end, stop) =~= forward_range(
            body,
            edits_before_last(rest),
            first.end,
            last.start,
        ) + last.replacement + body.subrange(last.end as int, stop as int));
    }
}


} // verus!
