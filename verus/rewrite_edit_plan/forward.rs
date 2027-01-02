//! `L-FORWARD-EQUALS-SPEC` and the forward-application lemmas.
//!
//! The forward-cursor application, which the kernel's `apply_file` mirrors,
//! equals the last-edit-first specification. The lemmas here peel the final
//! edit from the cursor shape and replay earlier edits over the body prefix
//! they act on, so the induction hypothesis applies.

use vstd::prelude::*;

verus! {

use super::model::{
    Edit, edits_before_last, forward_apply, forward_apply_all, forward_range, last_edit,
    prefix_before, slice_of, spec_apply, suffix_after, total_shift, well_formed,
};
use super::model::shift_for;
use super::wellformed::{
    lemma_earlier_tail, lemma_forward_range_prefix, lemma_forward_range_snoc, lemma_tail_len,
    lemma_well_formed_before_last, lemma_well_formed_subrange,
};

/// `L-FORWARD-EQUALS-SPEC`: the cursor shape equals the specification.
///
/// The recursion is on the edit list from the back, in step with `spec_apply`.
/// `lemma_forward_range_snoc` peels the final edit from the cursor shape, and
/// `lemma_forward_range_prefix` replays the earlier edits over the body prefix
/// they act on so the induction hypothesis applies to them.
pub proof fn lemma_forward_equals_spec(body: Seq<u8>, edits: Seq<Edit>)
    requires well_formed(body, edits),
    ensures forward_apply_all(body, edits) =~= spec_apply(body, edits),
    decreases edits.len()
{
    if edits.len() == 0 {
        assert(forward_apply_all(body, edits)
            =~= body.subrange(0, body.len() as int));
    } else {
        let last = last_edit(edits);
        let earlier = edits_before_last(edits);
        let body_prefix = prefix_before(body, last);
        assert(body_prefix == body.subrange(0, last.start as int));
        assert(body_prefix.len() == last.start as int);
        lemma_tail_len(edits);
        assert forall|index: int| 0 <= index < earlier.len() implies
            earlier[index].end <= last.start
        by {
            assert(earlier[index] == edits[index]);
            assert(0 <= index < edits.len() - 1);
            assert(index < edits.len() - 1);
        }
        assert forall|index: int| 0 <= index < earlier.len() implies
            0 <= earlier[index].start
        by {
        }
        lemma_well_formed_before_last(body, edits);
        lemma_forward_equals_spec(body_prefix, earlier);
        lemma_forward_range_snoc(body, edits, 0, body.len());
        lemma_forward_range_prefix(body, earlier, 0, last.start);
        assert(forward_range(body, earlier, 0, last.start) =~= forward_range(
            body_prefix,
            earlier,
            0,
            last.start,
        ));
        assert(forward_range(body_prefix, earlier, 0, last.start)
            =~= forward_apply_all(body_prefix, earlier));
        assert(forward_apply_all(body, edits) =~= spec_apply(body_prefix, earlier)
            + last.replacement + suffix_after(body, last));
    }
}

/// The length of the forward application in terms of the body length and the
/// total displacement of the edits.
pub proof fn lemma_forward_length(body: Seq<u8>, edits: Seq<Edit>, cursor: nat)
    requires
        well_formed(body, edits),
        cursor <= body.len(),
        forall|index: int| 0 <= index < edits.len() ==> cursor <= edits[index].start,
    ensures
        forward_apply(body, edits, cursor).len()
            == body.len() - cursor + total_shift(edits),
    decreases edits.len()
{
    if edits.len() == 0 {
        assert(forward_apply(body, edits, cursor).len() == body.len() - cursor);
        assert(total_shift(edits) == 0);
    } else {
        let first = edits[0];
        let rest = edits.subrange(1, edits.len() as int);
        lemma_tail_len(edits);
        lemma_well_formed_subrange(body, edits, 1, edits.len() as int);
        assert forall|index: int| 0 <= index < rest.len() implies
            first.end <= rest[index].start
        by {
            assert(rest[index] == edits[index + 1]);
            assert(0 < index + 1 < edits.len());
        }
        lemma_forward_length(body, rest, first.end);
        assert(forward_apply(body, edits, cursor).len()
            == slice_of(body, cursor, first.start).len()
                + first.replacement.len()
                + forward_apply(body, rest, first.end).len());
        assert(forward_apply(body, rest, first.end).len()
            == body.len() - first.end + total_shift(rest));
        assert(slice_of(body, cursor, first.start).len() == first.start - cursor);
        assert(total_shift(edits) == shift_for(first) + total_shift(rest));
    }
}


} // verus!
