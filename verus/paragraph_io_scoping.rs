//! `OB-C5b`: a use-before-def-free, well-formed sequence never makes a
//! definition an input.

use vstd::prelude::*;

verus! {

use super::paragraph_io_model::*;

broadcast use {
    vstd::seq::axiom_seq_push_len,
    vstd::seq::axiom_seq_push_index_same,
    vstd::seq::axiom_seq_push_index_different,
    vstd::seq::axiom_seq_subrange_len,
    vstd::seq::axiom_seq_subrange_index,
};

/// `drop_first`'s element `i` is the original sequence's element `i + 1`.
pub proof fn lemma_drop_first_index(stmts: Seq<StmtFact>, i: int)
    requires
        0 <= i < stmts.len() - 1,
    ensures
        stmts[i + 1] == stmts.drop_first()[i],
{
    broadcast use vstd::seq::axiom_seq_subrange_index;
    assert(stmts.drop_first() =~= stmts.subrange(1, stmts.len() as int));
}

/// Membership in `spec_defs` names a defining statement.
pub proof fn lemma_spec_defs_contains(stmts: Seq<StmtFact>, u: int)
    ensures
        spec_defs(stmts).contains(u) == (exists|i: int|
            0 <= i < stmts.len() && #[trigger] stmts[i].defs.contains(u)),
    decreases stmts.len(),
{
    reveal_with_fuel(spec_defs, 2);
    if stmts.len() == 0 {
    } else {
        let first = stmts.first();
        let rest = stmts.drop_first();
        assert(rest.len() == stmts.len() - 1);
        lemma_spec_defs_contains(rest, u);
        assert(spec_defs(stmts) == first.defs.union(spec_defs(rest)));
        let named = exists|i: int| 0 <= i < stmts.len() && #[trigger] stmts[i].defs.contains(u);
        if spec_defs(stmts).contains(u) {
            if first.defs.contains(u) {
                assert(stmts[0] == first);
                assert(named);
            } else {
                assert(spec_defs(rest).contains(u));
                let inner = choose|i: int|
                    0 <= i < rest.len() && #[trigger] rest[i].defs.contains(u);
                lemma_drop_first_index(stmts, inner);
                assert(stmts[inner + 1] == rest[inner]);
                assert(named);
            }
        } else {
            assert(!first.defs.contains(u));
            assert(!spec_defs(rest).contains(u));
            assert(!named) by {
                if named {
                    let index = choose|i: int|
                        0 <= i < stmts.len() && #[trigger] stmts[i].defs.contains(u);
                    if index == 0 {
                        assert(stmts[0] == first);
                    } else {
                        lemma_drop_first_index(stmts, index - 1);
                        assert(stmts[index] == rest[index - 1]);
                    }
                }
            };
        }
    }
}

/// Membership in `spec_inputs` names a read that no earlier statement
/// produced.
pub proof fn lemma_spec_inputs_contains(stmts: Seq<StmtFact>, u: int)
    ensures
        spec_inputs(stmts).contains(u) == (exists|j: int|
            0 <= j < stmts.len() && #[trigger] stmts[j].uses.contains(u) && (forall|k: int|
                0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u))),
    decreases stmts.len(),
{
    reveal_with_fuel(spec_inputs, 2);
    reveal_with_fuel(spec_defs, 2);
    if stmts.len() == 0 {
    } else {
        let first = stmts.first();
        let rest = stmts.drop_first();
        assert(rest.len() == stmts.len() - 1);
        lemma_spec_inputs_contains(rest, u);
        assert(spec_inputs(stmts) == first.uses.union(
            spec_inputs(rest).difference(stmt_produced(first)),
        ));
        let named = exists|j: int|
            0 <= j < stmts.len() && #[trigger] stmts[j].uses.contains(u) && (forall|k: int|
                0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u));
        if spec_inputs(stmts).contains(u) {
            if first.uses.contains(u) {
                assert(stmts[0] == first);
                assert(named) by {
                    assert forall|k: int| 0 <= k < 0 implies !stmt_produced(
                        #[trigger] stmts[k],
                    ).contains(u) by {
                    };
                };
            } else {
                assert(spec_inputs(rest).contains(u));
                assert(!stmt_produced(first).contains(u));
                let inner = choose|j: int|
                    0 <= j < rest.len() && #[trigger] rest[j].uses.contains(u) && (forall|k: int|
                        0 <= k < j ==> !stmt_produced(#[trigger] rest[k]).contains(u));
                lemma_drop_first_index(stmts, inner);
                assert(stmts[inner + 1] == rest[inner]);
                assert(named) by {
                    assert forall|k: int| 0 <= k < inner + 1 implies !stmt_produced(
                        #[trigger] stmts[k],
                    ).contains(u) by {
                        if k == 0 {
                            assert(stmts[0] == first);
                        } else {
                            assert(0 <= k - 1 < stmts.len() - 1);
                            lemma_drop_first_index(stmts, k - 1);
                            assert(stmts[k] == rest[k - 1]);
                        }
                    };
                };
            }
        } else {
            assert(!first.uses.contains(u));
            assert(!named) by {
                if named {
                    let index = choose|j: int|
                        0 <= j < stmts.len() && #[trigger] stmts[j].uses.contains(u) && (forall|k: int|
                            0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u));
                    if index == 0 {
                        assert(stmts[0] == first);
                    } else {
                        lemma_drop_first_index(stmts, index - 1);
                        assert(stmts[index] == rest[index - 1]);
                        assert(!spec_inputs(rest).contains(u)) by {
                            assert(!(exists|j: int|
                                0 <= j < rest.len() && #[trigger] rest[j].uses.contains(u) && (forall|k: int|
                                    0 <= k < j ==> !stmt_produced(#[trigger] rest[k]).contains(u))));
                        };
                    }
                }
            };
        }
    }
}

/// Membership in `spec_external_muts` names a modification that no earlier
/// statement produced.
pub proof fn lemma_spec_external_muts_contains(stmts: Seq<StmtFact>, u: int)
    ensures
        spec_external_muts(stmts).contains(u) == (exists|j: int|
            0 <= j < stmts.len() && #[trigger] stmts[j].muts.contains(u) && (forall|k: int|
                0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u))),
    decreases stmts.len(),
{
    reveal_with_fuel(spec_external_muts, 2);
    reveal_with_fuel(spec_defs, 2);
    if stmts.len() == 0 {
    } else {
        let first = stmts.first();
        let rest = stmts.drop_first();
        assert(rest.len() == stmts.len() - 1);
        lemma_spec_external_muts_contains(rest, u);
        assert(spec_external_muts(stmts) == first.muts.union(
            spec_external_muts(rest).difference(stmt_produced(first)),
        ));
        let named = exists|j: int|
            0 <= j < stmts.len() && #[trigger] stmts[j].muts.contains(u) && (forall|k: int|
                0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u));
        if spec_external_muts(stmts).contains(u) {
            if first.muts.contains(u) {
                assert(stmts[0] == first);
                assert(named) by {
                    assert forall|k: int| 0 <= k < 0 implies !stmt_produced(
                        #[trigger] stmts[k],
                    ).contains(u) by {
                    };
                };
            } else {
                assert(spec_external_muts(rest).contains(u));
                assert(!stmt_produced(first).contains(u));
                let inner = choose|j: int|
                    0 <= j < rest.len() && #[trigger] rest[j].muts.contains(u) && (forall|k: int|
                        0 <= k < j ==> !stmt_produced(#[trigger] rest[k]).contains(u));
                lemma_drop_first_index(stmts, inner);
                assert(stmts[inner + 1] == rest[inner]);
                assert(named) by {
                    assert forall|k: int| 0 <= k < inner + 1 implies !stmt_produced(
                        #[trigger] stmts[k],
                    ).contains(u) by {
                        if k == 0 {
                            assert(stmts[0] == first);
                        } else {
                            assert(0 <= k - 1 < stmts.len() - 1);
                            lemma_drop_first_index(stmts, k - 1);
                            assert(stmts[k] == rest[k - 1]);
                        }
                    };
                };
            }
        } else {
            assert(!first.muts.contains(u));
            assert(!named) by {
                if named {
                    let index = choose|j: int|
                        0 <= j < stmts.len() && #[trigger] stmts[j].muts.contains(u) && (forall|k: int|
                            0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u));
                    if index == 0 {
                        assert(stmts[0] == first);
                    } else {
                        lemma_drop_first_index(stmts, index - 1);
                        assert(stmts[index] == rest[index - 1]);
                        assert(!spec_external_muts(rest).contains(u)) by {
                            assert(!(exists|j: int|
                                0 <= j < rest.len() && #[trigger] rest[j].muts.contains(u) && (forall|k: int|
                                    0 <= k < j ==> !stmt_produced(#[trigger] rest[k]).contains(u))));
                        };
                    }
                }
            };
        }
    }
}

/// A use-before-def-free sequence whose statements satisfy WF-2 never makes a
/// definition an input.
///
/// Only WF-2 is required: `OB-C5b` is a claim about defs not being free in
/// their own statement and not being read before they are defined, and WF-1
/// (a modification is also a read) plays no part in it. Requiring the
/// stronger `all_well_formed` would exclude sequences the obligation covers.
pub proof fn lemma_definitions_are_never_inputs(stmts: Seq<StmtFact>)
    requires
        defs_are_never_free(stmts),
        use_before_def_free(stmts),
    ensures
        spec_defs(stmts).disjoint(spec_inputs(stmts)),
{
    assert forall|u: int| !(spec_defs(stmts).contains(u) && spec_inputs(
        stmts,
    ).contains(u)) by {
        if spec_defs(stmts).contains(u) && spec_inputs(stmts).contains(u) {
            lemma_spec_defs_contains(stmts, u);
            lemma_spec_inputs_contains(stmts, u);
            let defining = choose|i: int|
                0 <= i < stmts.len() && #[trigger] stmts[i].defs.contains(u);
            let reading = choose|j: int|
                0 <= j < stmts.len() && #[trigger] stmts[j].uses.contains(u) && (forall|k: int|
                    0 <= k < j ==> !stmt_produced(#[trigger] stmts[k]).contains(u));
            assert(stmts[reading].uses.contains(u));
            assert(stmts[defining].defs.contains(u));
            if reading == defining {
                assert(defs_are_never_free(stmts));
                assert(stmt_defs_are_free(stmts[reading]));
                assert(stmts[reading].defs.disjoint(stmt_consumed(stmts[reading])));
                assert(stmt_consumed(stmts[reading]).contains(u));
            } else if reading < defining {
                assert(stmt_consumed(stmts[reading]).disjoint(stmts[defining].defs));
                assert(stmt_consumed(stmts[reading]).contains(u));
            } else {
                assert(defining < reading);
                assert(!stmt_produced(stmts[defining]).contains(u));
                assert(stmts[defining].defs.contains(u));
            }
        }
    };
    assert(spec_defs(stmts).intersect(spec_inputs(stmts)) =~= Set::<int>::empty());
}

} // verus!
