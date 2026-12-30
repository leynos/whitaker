//! `L-OFFSET-MAP` and the documented witness for the rewrite edit-plan proof.
//!
//! Every byte outside the edited ranges appears at its mapped output
//! position, shifted by the accumulated displacement of the edits before it.
//! This is the mapping `untouched_bytes_preserved` checks. The witness builds
//! one concrete plan over `"abcdef"` and proves its application.

use vstd::prelude::*;

verus! {

use super::model::{
    Edit, edits_before_last, forward_apply, forward_apply_all, last_edit, prefix_before,
    shift_before, shift_for, slice_of, spec_apply, suffix_after, well_formed,
};
use super::wellformed::{lemma_tail_len, lemma_well_formed_subrange};

/// The bytes outside a gap map to their shifted positions in the output.
///
/// For every untouched position strictly inside the body, the mapped offset
/// is strictly inside the output and holds the same byte. The end position
/// maps to the output's end.
pub proof fn lemma_offset_map_general(
    body: Seq<u8>,
    edits: Seq<Edit>,
    cursor: nat,
    position: nat,
)
    requires
        well_formed(body, edits),
        cursor <= position,
        position <= body.len(),
        forall|index: int| 0 <= index < edits.len() ==> cursor <= edits[index].start
            && (position < edits[index].start || position >= edits[index].end),
    ensures
        ({
            let offset = position as int - cursor as int + shift_before(edits, position);
            let output = forward_apply(body, edits, cursor);
            &&& 0 <= offset
            &&& offset <= output.len()
            &&& (position < body.len() ==> offset < output.len()
                && output[offset] == body[position as int])
            &&& (position == body.len() ==> offset == output.len())
        }),
    decreases edits.len()
{
    if edits.len() == 0 {
        let output = forward_apply(body, edits, cursor);
        let offset = position as int - cursor as int;
        assert(shift_before(edits, position) == 0);
        assert(output =~= body.subrange(cursor as int, body.len() as int));
        assert(0 <= offset && offset <= output.len());
        if position < body.len() {
            assert(offset < output.len());
            assert(output[offset] == body[position as int]);
        }
        if position == body.len() {
            assert(offset == output.len());
        }
    } else {
        let first = edits[0];
        let rest = edits.subrange(1, edits.len() as int);
        let output = forward_apply(body, edits, cursor);
        lemma_tail_len(edits);
        lemma_well_formed_subrange(body, edits, 1, edits.len() as int);
        if position < first.start {
            assert(shift_before(edits, position) == 0);
            assert(!(first.end <= position));
            let gap = slice_of(body, cursor, first.start);
            assert(output =~= gap + first.replacement
                + forward_apply(body, rest, first.end));
            let offset = position as int - cursor as int;
            assert(offset < gap.len());
            assert(output[offset] == gap[offset]);
            assert(gap[offset] == body[position as int]);
        } else {
            assert(first.end <= position);
            assert(shift_before(edits, position)
                == shift_for(first) + shift_before(rest, position));
            assert forall|index: int| 0 <= index < rest.len() implies
                first.end <= rest[index].start
                    && (position < rest[index].start || position >= rest[index].end)
            by {
                assert(rest[index] == edits[index + 1]);
                assert(0 < index + 1 < edits.len());
            }
            lemma_offset_map_general(body, rest, first.end, position);
            let gap = slice_of(body, cursor, first.start);
            let repl = first.replacement;
            let tail = forward_apply(body, rest, first.end);
            let inner = position as int - first.end as int
                + shift_before(rest, position);
            let offset = position as int - cursor as int
                + shift_before(edits, position);
            assert(offset == gap.len() as int + repl.len() as int + inner)
            by {
                assert(shift_for(first)
                    == repl.len() as int - (first.end as int - first.start as int));
                assert(gap.len() == first.start - cursor);
            }
            assert(output =~= gap + repl + tail);
            assert(0 <= inner && inner <= tail.len());
            assert(0 <= offset);
            assert((gap + repl).len() == gap.len() + repl.len());
            assert(output.len() == gap.len() + repl.len() + tail.len());
            assert(offset <= output.len());
            if position < body.len() {
                assert(inner < tail.len());
                assert(offset < output.len());
                assert(output[offset] == tail[inner]);
                assert(tail[inner] == body[position as int]);
            }
            if position == body.len() {
                assert(inner == tail.len());
                assert(offset == output.len());
            }
        }
    }
}

/// `L-OFFSET-MAP`: a byte outside the edited ranges appears shifted by the
/// accumulated displacement of the edits before it.
///
/// For a position strictly inside the body, the mapped offset is strictly
/// inside the output and holds the same byte. The body's end maps to the
/// output's end.
pub proof fn lemma_offset_map(body: Seq<u8>, edits: Seq<Edit>, position: nat)
    requires
        well_formed(body, edits),
        position <= body.len(),
        forall|index: int|
            0 <= index < edits.len()
                ==> position < edits[index].start || position >= edits[index].end,
    ensures
        ({
            let offset = position as int + shift_before(edits, position);
            let output = forward_apply_all(body, edits);
            &&& 0 <= offset
            &&& offset <= output.len()
            &&& (position < body.len() ==> offset < output.len()
                && output[offset] == body[position as int])
            &&& (position == body.len() ==> offset == output.len())
        }),
{
    assert forall|index: int| 0 <= index < edits.len() implies
        0nat <= edits[index].start
    by {
    }
    lemma_offset_map_general(body, edits, 0, position);
}

/// The witness: a concrete plan over `"abcdef"` with a replacement, a
/// zero-width insertion touching that replacement's end, and a further
/// replacement, whose application is known.
pub proof fn lemma_documented_witness()
    ensures
        ({
            let body = seq![97u8, 98u8, 99u8, 100u8, 101u8, 102u8];
            let edits = seq![
                Edit { start: 0nat, end: 1nat, replacement: seq![88u8] },
                Edit { start: 1nat, end: 1nat, replacement: seq![124u8] },
                Edit { start: 3nat, end: 5nat, replacement: seq![89u8, 90u8] },
            ];
            well_formed(body, edits)
                && edits[0].end == edits[1].start
                && spec_apply(body, edits) =~= seq![88u8, 124u8, 98u8, 99u8, 89u8, 90u8, 102u8]
        }),
{
    let body = seq![97u8, 98u8, 99u8, 100u8, 101u8, 102u8];
    let edits = seq![
        Edit { start: 0nat, end: 1nat, replacement: seq![88u8] },
        Edit { start: 1nat, end: 1nat, replacement: seq![124u8] },
        Edit { start: 3nat, end: 5nat, replacement: seq![89u8, 90u8] },
    ];
    assert forall|index: int| 0 <= index < edits.len() implies
        edits[index].start <= edits[index].end
            && edits[index].end <= body.len()
            && slice_of(body, edits[index].start, edits[index].end)
                != edits[index].replacement
    by {
        if index == 0 {
            assert(edits[0].start == 0nat && edits[0].end == 1nat);
            assert(slice_of(body, 0, 1) =~= seq![97u8]) by (compute);
            assert(edits[0].replacement =~= seq![88u8]) by (compute);
            if slice_of(body, 0, 1) == edits[0].replacement {
                assert(slice_of(body, 0, 1)[0] == edits[0].replacement[0]);
            }
        } else if index == 1 {
            assert(edits[1].start == 1nat && edits[1].end == 1nat);
            assert(slice_of(body, 1, 1) =~= Seq::<u8>::empty()) by (compute);
            assert(edits[1].replacement =~= seq![124u8]) by (compute);
            if slice_of(body, 1, 1) == edits[1].replacement {
                assert(slice_of(body, 1, 1).len() == edits[1].replacement.len());
            }
        } else if index == 2 {
            assert(edits[2].start == 3nat && edits[2].end == 5nat);
            assert(slice_of(body, 3, 5) =~= seq![100u8, 101u8]) by (compute);
            assert(edits[2].replacement =~= seq![89u8, 90u8]) by (compute);
            if slice_of(body, 3, 5) == edits[2].replacement {
                assert(slice_of(body, 3, 5)[0] == edits[2].replacement[0]);
            }
        } else {
            assert(false);
        }
    }
    assert forall|i: int, j: int| 0 <= i < j < edits.len() implies
        edits[i].start < edits[j].start && edits[i].end <= edits[j].start
    by {
        if i == 0 && j == 1 {
            assert(edits[0].start == 0nat && edits[0].end == 1nat);
            assert(edits[1].start == 1nat && edits[1].end == 1nat);
        } else if i == 0 && j == 2 {
            assert(edits[0].start == 0nat && edits[0].end == 1nat);
            assert(edits[2].start == 3nat);
        } else if i == 1 && j == 2 {
            assert(edits[1].start == 1nat && edits[1].end == 1nat);
            assert(edits[2].start == 3nat);
        } else {
            assert(false);
        }
    }
    assert(well_formed(body, edits));
    reveal_with_fuel(spec_apply, 4);
    reveal(last_edit);
    reveal(edits_before_last);
    reveal(prefix_before);
    reveal(suffix_after);
    assert(edits_before_last(edits).len() == 2);
    assert(last_edit(edits) == Edit {
        start: 3nat,
        end: 5nat,
        replacement: seq![89u8, 90u8],
    });
    assert(prefix_before(body, last_edit(edits)) =~= seq![97u8, 98u8, 99u8]);
    assert(suffix_after(body, last_edit(edits)) =~= seq![102u8]);
    assert(edits_before_last(edits) =~= seq![
        Edit { start: 0nat, end: 1nat, replacement: seq![88u8] },
        Edit { start: 1nat, end: 1nat, replacement: seq![124u8] },
    ]);
    assert(spec_apply(prefix_before(body, last_edit(edits)), edits_before_last(edits))
        =~= seq![88u8, 124u8, 98u8, 99u8]);
    assert(spec_apply(body, edits) =~= seq![88u8, 124u8, 98u8, 99u8, 89u8, 90u8, 102u8]);
}


} // verus!
