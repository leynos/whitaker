//! Non-vacuity witnesses and the counterexamples that show each precondition
//! of `OB-C5a`, `OB-C5b`, and `OB-C6` is necessary.

use vstd::prelude::*;

verus! {

use super::paragraph_io_model::*;

/// `let a = seed;` with `seed` external.
pub open spec fn witness_defines() -> StmtFact {
    StmtFact {
        defs: set![0int],
        kills: set![],
        uses: set![1int],
        muts: set![],
        guards: set![],
    }
}

/// A statement that modifies the binding `0` and the external local `3`.
///
/// This is the abstract shape `a += a + external;` would have, but it is not
/// a transcription of that Rust line: `a += …` reads `a` but the abstract
/// fact also lists `a` in `muts`, which a Rust compound assignment does
/// produce, and it lists `external` in `muts` only because the witness needs
/// a non-empty external-modification set. The witness exists to make
/// `spec_external_muts` non-empty, not to model a particular source line.
pub open spec fn witness_modifies() -> StmtFact {
    StmtFact {
        defs: set![],
        kills: set![],
        uses: set![0int, 3int],
        muts: set![0int, 3int],
        guards: set![],
    }
}

/// `let out = a;`: the sink.
pub open spec fn witness_sink() -> StmtFact {
    StmtFact {
        defs: set![2int],
        kills: set![],
        uses: set![0int],
        muts: set![],
        guards: set![],
    }
}

/// A three-statement witness sequence.
pub open spec fn witness_sequence() -> Seq<StmtFact> {
    seq![witness_defines(), witness_modifies(), witness_sink()]
}

/// A statement that modifies an unread local.
pub open spec fn unread_modification() -> StmtFact {
    StmtFact {
        defs: set![],
        kills: set![],
        uses: set![],
        muts: set![0int],
        guards: set![],
    }
}

/// A statement that defines and reads the same local.
pub open spec fn defines_and_uses() -> StmtFact {
    StmtFact {
        defs: set![0int],
        kills: set![],
        uses: set![0int],
        muts: set![],
        guards: set![],
    }
}

/// A statement that only reads `x`.
pub open spec fn reads_x() -> StmtFact {
    StmtFact {
        defs: set![],
        kills: set![],
        uses: set![0int],
        muts: set![],
        guards: set![],
    }
}

/// A statement that only defines `x`.
pub open spec fn defines_x() -> StmtFact {
    StmtFact {
        defs: set![0int],
        kills: set![],
        uses: set![],
        muts: set![],
        guards: set![],
    }
}

/// `x = x + 1;`: one statement that both reads and kills `x`.
pub open spec fn increments_x() -> StmtFact {
    StmtFact {
        defs: set![],
        kills: set![0int],
        uses: set![0int],
        muts: set![],
        guards: set![],
    }
}

/// The witness sequence is well formed under `WF-1` and `WF-2`.
pub proof fn lemma_witness_is_well_formed()
    ensures
        all_well_formed(witness_sequence()),
{
    let stmts = witness_sequence();
    assert(stmts.len() == 3);
    assert(stmt_well_formed(stmts[0]));
    assert(stmt_defs_are_free(stmts[0]));
    assert(stmt_well_formed(stmts[1]));
    assert(stmt_defs_are_free(stmts[1]));
    assert(stmt_well_formed(stmts[2]));
    assert(stmt_defs_are_free(stmts[2]));
}

/// The witness sequence is use-before-def free.
pub proof fn lemma_witness_use_before_def_free()
    ensures
        use_before_def_free(witness_sequence()),
{
    let stmts = witness_sequence();
    assert(stmts.len() == 3);
    assert(!stmt_consumed(stmts[0]).disjoint(stmts[0].defs) == false);
    assert forall|j: int, k: int|
        0 <= j < k < stmts.len() implies stmt_consumed(#[trigger] stmts[j]).disjoint(
            #[trigger] stmts[k].defs,
        ) by {
        if j == 0 && k == 1 {
        } else if j == 0 && k == 2 {
        } else {
        }
    };
}

/// The witness sequence satisfies both antecedents and has non-empty `D`,
/// `I`, and `X`, so `OB-C5a` and `OB-C5b` are not vacuous.
pub proof fn lemma_well_scoped_witness()
    ensures
        all_well_formed(witness_sequence()),
        use_before_def_free(witness_sequence()),
        spec_defs(witness_sequence()).contains(0int),
        spec_inputs(witness_sequence()).contains(1int),
        spec_external_muts(witness_sequence()).contains(3int),
{
    lemma_witness_is_well_formed();
    lemma_witness_use_before_def_free();
    let stmts = witness_sequence();
    reveal_with_fuel(spec_defs, 4);
    reveal_with_fuel(spec_inputs, 4);
    reveal_with_fuel(spec_external_muts, 4);
    assert(spec_defs(stmts) == set![0int, 2int]);
    assert(spec_inputs(stmts) == set![1int, 3int]);
    assert(spec_external_muts(stmts) == set![3int]);
}

/// `OB-C5a` needs `WF-1`: a modification without a read breaks `X ⊆ I`.
pub proof fn lemma_c5a_needs_wf1()
    ensures
        !stmt_well_formed(unread_modification()),
        !para_well_formed(lift(unread_modification())),
{
    assert(exists|a: int|
        unread_modification().muts.contains(a) && !unread_modification().uses.contains(a)) by {
        assert(unread_modification().muts.contains(0int));
        assert(!unread_modification().uses.contains(0int));
    };
    assert(exists|a: int|
        lift(unread_modification()).external_muts.contains(a) && !lift(
            unread_modification(),
        ).inputs.contains(a)) by {
        assert(lift(unread_modification()).external_muts.contains(0int));
        assert(!lift(unread_modification()).inputs.contains(0int));
    };
}

/// `OB-C5b` needs `WF-2`: a statement that defines and reads `x` makes `x`
/// both a definition and an input.
pub proof fn lemma_c5b_needs_wf2()
    ensures
        !stmt_defs_are_free(defines_and_uses()),
        !spec_defs(seq![defines_and_uses()]).disjoint(spec_inputs(seq![defines_and_uses()])),
{
    let stmts = seq![defines_and_uses()];
    assert(exists|a: int|
        stmts[0].defs.contains(a) && stmt_consumed(stmts[0]).contains(a)) by {
        assert(stmts[0].defs.contains(0int));
        assert(stmt_consumed(stmts[0]).contains(0int));
    };
    reveal_with_fuel(spec_defs, 4);
    reveal_with_fuel(spec_inputs, 4);
    assert(spec_defs(stmts) == set![0int]);
    assert(spec_inputs(stmts) == set![0int]);
    assert(spec_defs(stmts).intersect(spec_inputs(stmts)).contains(0int));
}

/// `OB-C5b` needs the use-before-def-free precondition: reading `x` before a
/// later statement defines it makes `x` both a definition and an input.
pub proof fn lemma_c5b_needs_scoping()
    ensures
        all_well_formed(seq![reads_x(), defines_x()]),
        !use_before_def_free(seq![reads_x(), defines_x()]),
        !spec_defs(seq![reads_x(), defines_x()]).disjoint(
            spec_inputs(seq![reads_x(), defines_x()]),
        ),
{
    let stmts = seq![reads_x(), defines_x()];
    assert(stmts.len() == 2);
    assert(stmt_well_formed(stmts[0]));
    assert(stmt_defs_are_free(stmts[0]));
    assert(stmt_well_formed(stmts[1]));
    assert(stmt_defs_are_free(stmts[1]));
    assert(exists|a: int|
        stmt_consumed(stmts[0]).contains(a) && stmts[1].defs.contains(a)) by {
        assert(stmt_consumed(stmts[0]).contains(0int));
        assert(stmts[1].defs.contains(0int));
    };
    assert(exists|j: int, k: int|
        0 <= j < k < stmts.len() && !stmt_consumed(#[trigger] stmts[j]).disjoint(
            #[trigger] stmts[k].defs,
        )) by {
        assert(!stmt_consumed(stmts[0]).disjoint(stmts[1].defs));
    };
    reveal_with_fuel(spec_defs, 4);
    reveal_with_fuel(spec_inputs, 4);
    assert(spec_defs(stmts) == set![0int]);
    assert(spec_inputs(stmts) == set![0int]);
    assert(spec_defs(stmts).intersect(spec_inputs(stmts)).contains(0int));
}

/// `OB-C6` needs the operand order it states: the union-first update rule
/// drops a local that is both read and killed.
pub proof fn lemma_c6_union_first_is_wrong()
    ensures
        preceded_by(empty_para(), increments_x()).inputs.contains(0int),
        !(Set::<int>::empty().union(increments_x().uses).difference(
            increments_x().defs.union(increments_x().kills),
        )).contains(0int),
{
    assert(preceded_by(empty_para(), increments_x()).inputs == set![0int]);
}

/// The red-stage mutant stays visible: unioning inputs instead of subtracting
/// the earlier paragraph's productions disagrees with `followed_by`.
pub proof fn lemma_naive_union_disagrees()
    ensures
        naive_followed_by(lift(defines_x()), lift(reads_x())).inputs != followed_by(
            lift(defines_x()),
            lift(reads_x()),
        ).inputs,
{
    assert(naive_followed_by(lift(defines_x()), lift(reads_x())).inputs == set![0int]);
    assert(followed_by(lift(defines_x()), lift(reads_x())).inputs == Set::<int>::empty());
    assert(naive_followed_by(lift(defines_x()), lift(reads_x())).inputs.contains(0int));
    assert(!followed_by(lift(defines_x()), lift(reads_x())).inputs.contains(0int));
}

} // verus!
