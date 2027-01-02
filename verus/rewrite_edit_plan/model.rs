//! Data model and specification functions for the rewrite edit-plan proof.
//!
//! These definitions are the independent sequence model the three lemmas in
//! the sibling modules are stated over: the edit structure, the last-edit-first
//! specification, the forward-cursor application, and the displacement
//! functions. Every item is public so the lemma modules can share one model.

use vstd::prelude::*;

verus! {

/// One edit: replace `[start, end)` with `replacement`.
pub struct Edit {
    pub start: nat,
    pub end: nat,
    pub replacement: Seq<u8>,
}

/// The last edit of a non-empty list.
pub open spec fn last_edit(edits: Seq<Edit>) -> Edit {
    edits[edits.len() - 1]
}

/// Every edit but the last.
pub open spec fn edits_before_last(edits: Seq<Edit>) -> Seq<Edit> {
    edits.subrange(0, (edits.len() - 1) as int)
}

/// The body's bytes before `range`.
pub open spec fn prefix_before(body: Seq<u8>, range: Edit) -> Seq<u8> {
    body.subrange(0, range.start as int)
}

/// The body's bytes after `range`.
pub open spec fn suffix_after(body: Seq<u8>, range: Edit) -> Seq<u8> {
    body.subrange(range.end as int, body.len() as int)
}

/// The body's bytes in `[start, end)`.
pub open spec fn slice_of(body: Seq<u8>, start: nat, end: nat) -> Seq<u8> {
    body.subrange(start as int, end as int)
}

/// Adjacent-pair validity: each edit has `start <= end`, starts strictly
/// increase, and each edit ends at or before the next one starts.
///
/// The per-edit `start <= end` check is what the kernel performs alongside the
/// adjacent-pair check; without it, `e_i <= s_{i+1}` does not chain across an
/// inverted edit.
pub open spec fn adjacent_disjoint(edits: Seq<Edit>) -> bool
    decreases edits.len()
{
    if edits.len() == 0 {
        true
    } else if edits.len() == 1 {
        edits[0].start <= edits[0].end
    } else {
        let first = edits[0];
        let second = edits[1];
        first.start <= first.end
            && first.start < second.start
            && first.end <= second.start
            && adjacent_disjoint(edits.subrange(1, edits.len() as int))
    }
}

/// Pairwise disjointness: every earlier edit ends at or before every later one
/// starts, and starts are strictly increasing.
pub open spec fn pairwise_disjoint(edits: Seq<Edit>) -> bool {
    forall|i: int, j: int|
        0 <= i < j < edits.len() ==> edits[i].start < edits[j].start
            && edits[i].end <= edits[j].start
}

/// Well-formedness of an edit list over `body`.
///
/// Every edit is in bounds and changes something, and the list is pairwise
/// disjoint. This is `WF(B, E)` from the plan, written declaratively so both
/// the last-edit-first specification and the forward-cursor algorithm can
/// instantiate its conjuncts at any index.
pub open spec fn well_formed(body: Seq<u8>, edits: Seq<Edit>) -> bool {
    (forall|index: int|
        0 <= index < edits.len() ==> edits[index].start <= edits[index].end
            && edits[index].end <= body.len()
            && slice_of(body, edits[index].start, edits[index].end)
                != edits[index].replacement)
        && pairwise_disjoint(edits)
}

/// The last-edit-first specification of application.
pub open spec fn spec_apply(body: Seq<u8>, edits: Seq<Edit>) -> Seq<u8>
    decreases edits.len()
{
    if edits.len() == 0 {
        body
    } else {
        let edit = last_edit(edits);
        spec_apply(prefix_before(body, edit), edits_before_last(edits))
            + edit.replacement
            + suffix_after(body, edit)
    }
}

/// The forward-cursor application over `[cursor, stop)`: append each gap and
/// replacement in order, then the remaining bytes up to `stop`.
///
/// Keeping `stop` as a parameter lets the proof peel edits from the back while
/// still describing a partial application over the body prefix it consumes.
pub open spec fn forward_range(
    body: Seq<u8>,
    edits: Seq<Edit>,
    cursor: nat,
    stop: nat,
) -> Seq<u8>
    decreases edits.len()
{
    if edits.len() == 0 {
        body.subrange(cursor as int, stop as int)
    } else {
        let edit = edits[0];
        slice_of(body, cursor, edit.start)
            + edit.replacement
            + forward_range(
                body,
                edits.subrange(1, edits.len() as int),
                edit.end,
                stop,
            )
    }
}

/// The forward-cursor application over the whole body from `cursor`.
pub open spec fn forward_apply(body: Seq<u8>, edits: Seq<Edit>, cursor: nat) -> Seq<u8> {
    forward_range(body, edits, cursor, body.len())
}

/// Check the forward application over the whole body from offset zero.
pub open spec fn forward_apply_all(body: Seq<u8>, edits: Seq<Edit>) -> Seq<u8> {
    forward_apply(body, edits, 0)
}

/// The displacement one edit contributes to the bytes after it.
pub open spec fn shift_for(edit: Edit) -> int {
    edit.replacement.len() as int - (edit.end - edit.start) as int
}

/// The total displacement contributed by all edits in `edits`.
pub open spec fn total_shift(edits: Seq<Edit>) -> int
    decreases edits.len()
{
    if edits.len() == 0 {
        0
    } else {
        shift_for(edits[0]) + total_shift(edits.subrange(1, edits.len() as int))
    }
}

/// The displacement accumulated by the edits that end at or before `position`.
///
/// Because the list is pairwise disjoint, these are exactly the edits before
/// the gap that contains `position`; edits after it contribute nothing yet.
pub open spec fn shift_before(edits: Seq<Edit>, position: nat) -> int
    decreases edits.len()
{
    if edits.len() == 0 {
        0
    } else if edits[0].end <= position {
        shift_for(edits[0]) + shift_before(edits.subrange(1, edits.len() as int), position)
    } else {
        0
    }
}


} // verus!
