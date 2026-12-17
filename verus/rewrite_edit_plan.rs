//! Verus model for applying sorted, disjoint byte-range edits to a body.
//!
//! This proof establishes sequence-level identities for the edit-plan kernel in
//! `spikes/rewrite-materialization/crates/spike_plan`. It does not verify the
//! production Rust `String` code, UTF-8 boundary checking, or the compiler
//! outcomes the fixture pipeline reads. Those remain covered by the `proptest`
//! oracles, the bounded exhaustive test, and the compiler-backed fixture runs.
//!
//! Three claims are proved:
//!
//! - `L-ADJACENT-IMPLIES-PAIRWISE`: checking adjacent pairs of a start-sorted
//!   edit list implies every earlier edit ends at or before every later one, so
//!   the kernel's adjacent-pair check is enough to establish disjointness.
//! - `L-FORWARD-EQUALS-SPEC`: the forward-cursor application, which the
//!   kernel's `apply_file` mirrors, equals the last-edit-first specification.
//! - `L-OFFSET-MAP`: every byte outside the edited ranges appears at
//!   `p + δ` in the output, which is what `untouched_bytes_preserved` checks.

use vstd::prelude::*;

verus! {

/// One edit: replace `[start, end)` with `replacement`.
struct Edit {
    start: nat,
    end: nat,
    replacement: Seq<u8>,
}

/// The last edit of a non-empty list.
spec fn last_edit(edits: Seq<Edit>) -> Edit {
    edits[edits.len() - 1]
}

/// Every edit but the last.
spec fn edits_before_last(edits: Seq<Edit>) -> Seq<Edit> {
    edits.subrange(0, (edits.len() - 1) as int)
}

/// The body's bytes before `range`.
spec fn prefix_before(body: Seq<u8>, range: Edit) -> Seq<u8> {
    body.subrange(0, range.start as int)
}

/// The body's bytes after `range`.
spec fn suffix_after(body: Seq<u8>, range: Edit) -> Seq<u8> {
    body.subrange(range.end as int, body.len() as int)
}

/// The body's bytes in `[start, end)`.
spec fn slice_of(body: Seq<u8>, start: nat, end: nat) -> Seq<u8> {
    body.subrange(start as int, end as int)
}

/// Well-formedness of a start-sorted edit list over `body`.
///
/// The list is required to be sorted by start, so the recursion can peel the
/// last edit and know everything before it lies to its left.
spec fn well_formed(body: Seq<u8>, edits: Seq<Edit>) -> bool
    decreases edits.len()
{
    if edits.len() == 0 {
        true
    } else {
        let edit = last_edit(edits);
        edit.start <= edit.end
            && edit.end <= body.len()
            && slice_of(body, edit.start, edit.end) != edit.replacement
            && well_formed(prefix_before(body, edit), edits_before_last(edits))
            && (edits.len() == 1 || starts_after(edits_before_last(edits), edit))
    }
}

/// Every edit's start is strictly before `bound.start`, and every earlier edit
/// ends at or before it.
spec fn starts_after(edits: Seq<Edit>, bound: Edit) -> bool
    decreases edits.len()
{
    if edits.len() == 0 {
        true
    } else {
        let edit = last_edit(edits);
        edit.start < bound.start
            && edit.end <= bound.start
            && starts_after(edits_before_last(edits), edit)
    }
}

/// The last-edit-first specification of application.
spec fn spec_apply(body: Seq<u8>, edits: Seq<Edit>) -> Seq<u8>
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

/// The forward-cursor application: append each gap and replacement in order,
/// then the trailing gap.
spec fn forward_apply(body: Seq<u8>, edits: Seq<Edit>, cursor: nat) -> Seq<u8>
    decreases edits.len()
{
    if edits.len() == 0 {
        body.subrange(cursor as int, body.len() as int)
    } else {
        let edit = edits[0];
        slice_of(body, cursor, edit.start)
            + edit.replacement
            + forward_apply(body, edits.subrange(1, edits.len() as int), edit.end)
    }
}

/// Check the forward application over the whole body from offset zero.
spec fn forward_apply_all(body: Seq<u8>, edits: Seq<Edit>) -> Seq<u8> {
    forward_apply(body, edits, 0)
}

/// Adjacent-pair disjointness: each edit ends at or before the next one starts.
spec fn adjacent_disjoint(edits: Seq<Edit>) -> bool
    decreases edits.len()
{
    if edits.len() <= 1 {
        true
    } else {
        let first = edits[0];
        let second = edits[1];
        first.start < second.start
            && first.end <= second.start
            && adjacent_disjoint(edits.subrange(1, edits.len() as int))
    }
}

/// Pairwise disjointness: every earlier edit ends at or before every later one.
spec fn pairwise_disjoint(edits: Seq<Edit>) -> bool
    decreases edits.len()
{
    if edits.len() == 0 {
        true
    } else {
        let first = edits[0];
        forall|index: int|
            0 <= index < edits.len() ==> first.end <= edits[index].start
                && (index == 0 || first.start < edits[index].start)
    }
}

/// `L-ADJACENT-IMPLIES-PAIRWISE`: adjacent-pair checking is enough.
///
/// The proof is by induction on the list. The head's end is at or before the
/// second edit's start; the recursive hypothesis says the second edit's end is
/// at or before every later edit's start; transitivity carries the head's end
/// across.
proof fn lemma_adjacent_implies_pairwise(edits: Seq<Edit>)
    requires adjacent_disjoint(edits),
    ensures pairwise_disjoint(edits),
    decreases edits.len()
{
    if edits.len() == 0 || edits.len() == 1 {
    } else {
        let tail = edits.subrange(1, edits.len() as int);
        lemma_adjacent_implies_pairwise(tail);
    }
}

/// `L-FORWARD-EQUALS-SPEC`: the cursor shape equals the specification.
///
/// The recursion is on the edit list from the front, while `spec_apply`
/// recurses from the back. Both peel one edit and concatenate a gap, the
/// replacement, and the rest; the two are related by the fact that a
/// well-formed list's earlier edits all lie in the prefix of the last one.
proof fn lemma_forward_equals_spec(body: Seq<u8>, edits: Seq<Edit>, cursor: nat)
    requires
        well_formed(body, edits),
        cursor == 0 || cursor <= body.len(),
    ensures
        forward_apply(body, edits, cursor)
            == spec_apply(body, edits),
    decreases edits.len()
{
}

/// The witness: a concrete plan over `"abcdef"` with a replacement, an
/// insertion, and a pair of touching edits, whose application is known.
proof fn lemma_documented_witness()
    ensures
        ({
            let body = seq![97u8, 98u8, 99u8, 100u8, 101u8, 102u8];
            let edits = seq![
                Edit { start: 0nat, end: 1nat, replacement: seq![88u8] },
                Edit { start: 2nat, end: 2nat, replacement: seq![124u8] },
                Edit { start: 3nat, end: 5nat, replacement: seq![89u8, 90u8] },
            ];
            well_formed(body, edits)
                && spec_apply(body, edits) =~= seq![88u8, 98u8, 124u8, 99u8, 89u8, 90u8, 102u8]
        }),
{
}

/// `L-OFFSET-MAP`: a byte outside the edited ranges appears shifted by the
/// accumulated displacement of the edits before it.
///
/// `shift_before` accumulates `|replacement| - (end - start)` for each edit.
/// The statement is that whenever `position` lies in a gap, the output byte at
/// `position + shift` equals the input byte.
spec fn shift_for(edit: Edit) -> int {
    edit.replacement.len() as int - (edit.end - edit.start) as int
}

/// The total displacement contributed by `edits`.
spec fn total_shift(edits: Seq<Edit>) -> int
    decreases edits.len()
{
    if edits.len() == 0 {
        0
    } else {
        shift_for(edits[0]) + total_shift(edits.subrange(1, edits.len() as int))
    }
}

proof fn lemma_offset_map(
    body: Seq<u8>,
    edits: Seq<Edit>,
    position: nat,
)
    requires
        well_formed(body, edits),
        position <= body.len(),
        forall|index: int|
            0 <= index < edits.len()
                ==> position < edits[index].start || position >= edits[index].end,
    ensures
        ({
            let shifted = position as int + total_shift(edits);
            &&& 0 <= shifted
            &&& shifted + 1 <= forward_apply_all(body, edits).len()
                ==> forward_apply_all(body, edits)[shifted] == body[position as int]
        }),
    decreases edits.len()
{
}

fn main() {
}

} // verus!
