//! Composition identities, the slicer update rule, and append lemmas.
//!
//! These are the supporting lemmas the fold obligations use: identity,
//! associativity, the backward update rule, and how each declarative component
//! behaves when a statement is appended.

use vstd::prelude::*;
use vstd::assert_seqs_equal;

verus! {

use super::paragraph_io_model::*;

broadcast use {
    vstd::seq::axiom_seq_push_len,
    vstd::seq::axiom_seq_push_index_same,
    vstd::seq::axiom_seq_push_index_different,
    vstd::seq::axiom_seq_subrange_len,
    vstd::seq::axiom_seq_subrange_index,
};

// OB-C1: the empty paragraph is both identities.
// ---------------------------------------------------------------------------

/// The empty paragraph is a left identity of sequential composition.
pub proof fn lemma_empty_is_left_identity(p: ParaFact)
    ensures
        followed_by(empty_para(), p) == p,
{
    let q = followed_by(empty_para(), p);
    assert(q.defs =~= p.defs);
    assert(q.kills =~= p.kills);
    assert(q.inputs =~= p.inputs);
    assert(q.external_muts =~= p.external_muts);
    assert(q.guards =~= p.guards);
}

/// The empty paragraph is a right identity of sequential composition.
pub proof fn lemma_empty_is_right_identity(p: ParaFact)
    ensures
        followed_by(p, empty_para()) == p,
{
    let q = followed_by(p, empty_para());
    assert(q.defs =~= p.defs);
    assert(q.kills =~= p.kills);
    assert(q.inputs =~= p.inputs);
    assert(q.external_muts =~= p.external_muts);
    assert(q.guards =~= p.guards);
}

// ---------------------------------------------------------------------------
// OB-C2: sequential composition is associative.
// ---------------------------------------------------------------------------

/// Composition is associative, so paragraphs can be summarized in any
/// bracketing.
pub proof fn lemma_followed_by_associative(a: ParaFact, b: ParaFact, c: ParaFact)
    ensures
        followed_by(followed_by(a, b), c) == followed_by(a, followed_by(b, c)),
{
    let left = followed_by(followed_by(a, b), c);
    let right = followed_by(a, followed_by(b, c));
    assert(left.defs =~= right.defs);
    assert(left.kills =~= right.kills);
    assert(left.guards =~= right.guards);
    assert(left.inputs =~= right.inputs) by {
        assert(left.inputs =~= a.inputs.union(
            b.inputs.difference(para_produced(a)),
        ).union(c.inputs.difference(para_produced(a).union(para_produced(b)))));
        assert(right.inputs =~= a.inputs.union(
            b.inputs.union(c.inputs.difference(para_produced(b))).difference(para_produced(a)),
        ));
    };
    assert(left.external_muts =~= right.external_muts) by {
        assert(left.external_muts =~= a.external_muts.union(
            b.external_muts.difference(para_produced(a)),
        ).union(c.external_muts.difference(para_produced(a).union(para_produced(b)))));
        assert(right.external_muts =~= a.external_muts.union(
            b.external_muts.union(
                c.external_muts.difference(para_produced(b)),
            ).difference(para_produced(a)),
        ));
    };
}

// ---------------------------------------------------------------------------
// OB-C6: the slicer's backward update rule.
// ---------------------------------------------------------------------------

/// Prepending a statement keeps its uses and subtracts the locals it produces,
/// in that order, so a statement that both reads and kills a local keeps it.
pub proof fn lemma_slice_update_rule(p: ParaFact, s: StmtFact)
    ensures
        preceded_by(p, s).inputs == p.inputs.difference(stmt_produced(s)).union(s.uses),
{
}

// ---------------------------------------------------------------------------
// Sequence-shape lemmas shared by the induction below.
// ---------------------------------------------------------------------------

/// Appending to a non-empty sequence preserves its first element and turns
/// `drop_first` into an append of the rest.
pub proof fn lemma_push_first_and_drop_first(prefix: Seq<StmtFact>, s: StmtFact)
    requires
        prefix.len() > 0,
    ensures
        prefix.push(s).first() == prefix.first(),
        prefix.push(s).drop_first() =~= prefix.drop_first().push(s),
{
    assert(prefix.push(s).first() == prefix.first());
    assert_seqs_equal!(prefix.push(s).drop_first(), prefix.drop_first().push(s));
}

// ---------------------------------------------------------------------------
// OB-C3: the fold agrees with the declarative specification.
// ---------------------------------------------------------------------------

/// `spec_defs` of a sequence extended by one statement.
pub proof fn lemma_spec_defs_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_defs(prefix.push(s)) == spec_defs(prefix).union(s.defs),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(spec_defs, 2);
        assert(spec_defs(prefix.push(s)) =~= s.defs);
        assert(spec_defs(prefix) =~= Set::<int>::empty());
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        lemma_spec_defs_push(rest, s);
        assert(spec_defs(prefix.push(s)) =~= first.defs.union(spec_defs(rest.push(s))));
        assert(spec_defs(prefix) =~= first.defs.union(spec_defs(rest)));
    }
}

/// `spec_kills` of a sequence extended by one statement.
pub proof fn lemma_spec_kills_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_kills(prefix.push(s)) == spec_kills(prefix).union(s.kills),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(spec_kills, 2);
        assert(spec_kills(prefix.push(s)) =~= s.kills);
        assert(spec_kills(prefix) =~= Set::<int>::empty());
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        lemma_spec_kills_push(rest, s);
        assert(spec_kills(prefix.push(s)) =~= first.kills.union(spec_kills(rest.push(s))));
        assert(spec_kills(prefix) =~= first.kills.union(spec_kills(rest)));
    }
}

/// `spec_guards` of a sequence extended by one statement.
pub proof fn lemma_spec_guards_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_guards(prefix.push(s)) == spec_guards(prefix).union(s.guards),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(spec_guards, 2);
        assert(spec_guards(prefix.push(s)) =~= s.guards);
        assert(spec_guards(prefix) =~= Set::<int>::empty());
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        lemma_spec_guards_push(rest, s);
        assert(spec_guards(prefix.push(s)) =~= first.guards.union(spec_guards(rest.push(s))));
        assert(spec_guards(prefix) =~= first.guards.union(spec_guards(rest)));
    }
}

/// `spec_produced` of a sequence extended by one statement.
pub proof fn lemma_spec_produced_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_produced(prefix.push(s)) == spec_produced(prefix).union(stmt_produced(s)),
    decreases prefix.len(),
{
    lemma_spec_defs_push(prefix, s);
    lemma_spec_kills_push(prefix, s);
    assert(spec_produced(prefix.push(s)) =~= spec_defs(prefix.push(s)).union(
        spec_kills(prefix.push(s)),
    ));
    assert(spec_produced(prefix) =~= spec_defs(prefix).union(spec_kills(prefix)));
    assert(spec_produced(prefix.push(s)) =~= spec_produced(prefix).union(stmt_produced(s)));
}

/// `spec_inputs` of a sequence extended by one statement.
pub proof fn lemma_spec_inputs_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_inputs(prefix.push(s)) == spec_inputs(prefix).union(
            s.uses.difference(spec_produced(prefix)),
        ),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(spec_inputs, 2);
        reveal(spec_produced);
        reveal_with_fuel(spec_defs, 2);
        reveal_with_fuel(spec_kills, 2);
        assert(spec_inputs(prefix.push(s)) =~= s.uses);
        assert(spec_inputs(prefix) =~= Set::<int>::empty());
        assert(spec_produced(prefix) =~= Set::<int>::empty());
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        lemma_spec_inputs_push(rest, s);
        lemma_spec_produced_push(rest, s);
        assert(spec_inputs(prefix.push(s)) =~= first.uses.union(
            spec_inputs(rest.push(s)).difference(stmt_produced(first)),
        ));
        assert(spec_inputs(prefix) =~= first.uses.union(
            spec_inputs(rest).difference(stmt_produced(first)),
        ));
        assert(spec_inputs(prefix.push(s)) =~= spec_inputs(prefix).union(
            s.uses.difference(spec_produced(prefix)),
        )) by {
            assert(spec_produced(prefix) =~= stmt_produced(first).union(spec_produced(rest)));
            assert(spec_inputs(prefix.push(s)) =~= first.uses.union(
                spec_inputs(rest).union(s.uses.difference(spec_produced(rest))).difference(
                    stmt_produced(first),
                ),
            ));
            assert(spec_inputs(prefix) =~= first.uses.union(
                spec_inputs(rest).difference(stmt_produced(first)),
            ));
            assert(spec_inputs(prefix).union(s.uses.difference(spec_produced(prefix)))
                =~= first.uses.union(spec_inputs(rest).difference(stmt_produced(first))).union(
                s.uses.difference(stmt_produced(first).union(spec_produced(rest))),
            ));
        };
    }
}

/// `spec_external_muts` of a sequence extended by one statement.
pub proof fn lemma_spec_external_muts_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        spec_external_muts(prefix.push(s)) == spec_external_muts(prefix).union(
            s.muts.difference(spec_produced(prefix)),
        ),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(spec_external_muts, 2);
        reveal(spec_produced);
        reveal_with_fuel(spec_defs, 2);
        reveal_with_fuel(spec_kills, 2);
        assert(spec_external_muts(prefix.push(s)) =~= s.muts);
        assert(spec_external_muts(prefix) =~= Set::<int>::empty());
        assert(spec_produced(prefix) =~= Set::<int>::empty());
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        lemma_spec_external_muts_push(rest, s);
        lemma_spec_produced_push(rest, s);
        assert(spec_external_muts(prefix.push(s)) =~= first.muts.union(
            spec_external_muts(rest.push(s)).difference(stmt_produced(first)),
        ));
        assert(spec_external_muts(prefix) =~= first.muts.union(
            spec_external_muts(rest).difference(stmt_produced(first)),
        ));
        assert(spec_external_muts(prefix.push(s)) =~= spec_external_muts(prefix).union(
            s.muts.difference(spec_produced(prefix)),
        )) by {
            assert(spec_produced(prefix) =~= stmt_produced(first).union(spec_produced(rest)));
            assert(spec_external_muts(prefix.push(s)) =~= first.muts.union(
                spec_external_muts(rest).union(s.muts.difference(spec_produced(rest))).difference(
                    stmt_produced(first),
                ),
            ));
            assert(spec_external_muts(prefix) =~= first.muts.union(
                spec_external_muts(rest).difference(stmt_produced(first)),
            ));
            assert(spec_external_muts(prefix).union(s.muts.difference(spec_produced(prefix)))
                =~= first.muts.union(
                spec_external_muts(rest).difference(stmt_produced(first)),
            ).union(s.muts.difference(stmt_produced(first).union(spec_produced(rest)))));
        };
    }
}

} // verus!
