//! Fold agreement (`OB-C3`), the backward-fold equality (`OB-C4`), and the
//! `X ⊆ I` preservation lemma (`OB-C5a`).

use vstd::prelude::*;

verus! {

use super::paragraph_io_compose::*;
use super::paragraph_io_model::*;

/// The incremental left fold agrees with every declarative component.
pub proof fn lemma_fold_left_agrees_with_spec(stmts: Seq<StmtFact>)
    ensures
        fold_left(stmts).defs == spec_defs(stmts),
        fold_left(stmts).kills == spec_kills(stmts),
        fold_left(stmts).inputs == spec_inputs(stmts),
        fold_left(stmts).external_muts == spec_external_muts(stmts),
        fold_left(stmts).guards == spec_guards(stmts),
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        reveal_with_fuel(fold_left, 2);
        assert(fold_left(stmts).defs =~= Set::<int>::empty());
        assert(fold_left(stmts).kills =~= Set::<int>::empty());
        assert(fold_left(stmts).inputs =~= Set::<int>::empty());
        assert(fold_left(stmts).external_muts =~= Set::<int>::empty());
        assert(fold_left(stmts).guards =~= Set::<int>::empty());
    } else {
        let prefix = stmts.drop_last();
        let s = stmts.last();
        assert(stmts =~= prefix.push(s));
        lemma_fold_left_agrees_with_spec(prefix);
        lemma_spec_defs_push(prefix, s);
        lemma_spec_kills_push(prefix, s);
        lemma_spec_inputs_push(prefix, s);
        lemma_spec_external_muts_push(prefix, s);
        lemma_spec_guards_push(prefix, s);
        assert(fold_left(stmts) == followed_by(fold_left(prefix), lift(s)));
        assert(fold_left(stmts).defs =~= fold_left(prefix).defs.union(lift(s).defs));
        assert(fold_left(stmts).kills =~= fold_left(prefix).kills.union(lift(s).kills));
        assert(fold_left(stmts).inputs =~= fold_left(prefix).inputs.union(
            lift(s).inputs.difference(para_produced(fold_left(prefix))),
        ));
        assert(fold_left(stmts).external_muts =~= fold_left(prefix).external_muts.union(
            lift(s).external_muts.difference(para_produced(fold_left(prefix))),
        ));
        assert(fold_left(stmts).guards =~= fold_left(prefix).guards.union(lift(s).guards));
        assert(para_produced(fold_left(prefix)) =~= spec_produced(prefix));
    }
}

// ---------------------------------------------------------------------------
// OB-C4: the backward fold equals the left fold.
// ---------------------------------------------------------------------------

/// The backward construction is the declarative right fold.
pub proof fn lemma_backward_fold_equals_fold_right(stmts: Seq<StmtFact>)
    ensures
        backward_fold(stmts) == fold_right(stmts),
    decreases stmts.len(),
{
    if stmts.len() == 0 {
    } else {
        let first = stmts.first();
        let rest = stmts.drop_first();
        assert(rest.len() == stmts.len() - 1);
        lemma_backward_fold_equals_fold_right(rest);
        assert(backward_fold(stmts) == preceded_by(backward_fold(rest), first));
        assert(preceded_by(backward_fold(rest), first) == followed_by(
            lift(first),
            backward_fold(rest),
        ));
        assert(fold_right(stmts) == followed_by(lift(first), fold_right(rest)));
    }
}

/// Appending a statement to the right fold equals composing it afterwards.
pub proof fn lemma_fold_right_push(prefix: Seq<StmtFact>, s: StmtFact)
    ensures
        fold_right(prefix.push(s)) == followed_by(fold_right(prefix), lift(s)),
    decreases prefix.len(),
{
    if prefix.len() == 0 {
        reveal_with_fuel(fold_right, 2);
        assert(prefix =~= Seq::<StmtFact>::empty());
        assert(prefix.push(s) =~= seq![s]);
        assert(fold_right(prefix) == empty_para());
        assert(fold_right(prefix.push(s)) == followed_by(lift(s), empty_para()));
        lemma_empty_is_left_identity(lift(s));
        lemma_empty_is_right_identity(lift(s));
    } else {
        let first = prefix.first();
        let rest = prefix.drop_first();
        lemma_push_first_and_drop_first(prefix, s);
        assert((prefix.push(s)).first() == first);
        assert((prefix.push(s)).drop_first() =~= rest.push(s));
        reveal_with_fuel(fold_right, 2);
        assert(fold_right(prefix.push(s)) == followed_by(
            lift(first),
            fold_right(rest.push(s)),
        ));
        assert(fold_right(prefix) == followed_by(lift(first), fold_right(rest)));
        lemma_fold_right_push(rest, s);
        lemma_followed_by_associative(lift(first), fold_right(rest), lift(s));
        assert(followed_by(lift(first), followed_by(fold_right(rest), lift(s)))
            == followed_by(followed_by(lift(first), fold_right(rest)), lift(s)));
    }
}

/// The left fold equals the right fold.
pub proof fn lemma_fold_left_equals_fold_right(stmts: Seq<StmtFact>)
    ensures
        fold_left(stmts) == fold_right(stmts),
    decreases stmts.len(),
{
    if stmts.len() == 0 {
    } else {
        let prefix = stmts.drop_last();
        let s = stmts.last();
        assert(stmts =~= prefix.push(s));
        lemma_fold_left_equals_fold_right(prefix);
        lemma_fold_right_push(prefix, s);
        assert(fold_left(stmts) == followed_by(fold_left(prefix), lift(s)));
        assert(fold_left(stmts) == fold_right(stmts));
    }
}

// ---------------------------------------------------------------------------
// OB-C5a: well-formed statements keep external modifications inside inputs.
// ---------------------------------------------------------------------------

/// Lifting a well-formed statement preserves `X ⊆ I`.
pub proof fn lemma_lift_is_well_formed(s: StmtFact)
    requires
        stmt_well_formed(s),
    ensures
        para_well_formed(lift(s)),
{
}

/// Composition preserves `X ⊆ I`.
pub proof fn lemma_followed_by_preserves_well_formed(p: ParaFact, q: ParaFact)
    requires
        para_well_formed(p),
        para_well_formed(q),
    ensures
        para_well_formed(followed_by(p, q)),
{
    assert(p.external_muts.subset_of(p.inputs));
    assert(q.external_muts.subset_of(q.inputs));
    assert(p.external_muts.subset_of(
        followed_by(p, q).inputs,
    ));
    assert(q.external_muts.difference(para_produced(p)).subset_of(followed_by(p, q).inputs));
    assert(followed_by(p, q).external_muts.subset_of(followed_by(p, q).inputs));
}

/// A fold over well-formed statements preserves `X ⊆ I`.
pub proof fn lemma_fold_preserves_well_formed(stmts: Seq<StmtFact>)
    requires
        forall|i: int| 0 <= i < stmts.len() ==> stmt_well_formed(#[trigger] stmts[i]),
    ensures
        para_well_formed(fold_left(stmts)),
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        reveal_with_fuel(fold_left, 2);
    } else {
        let prefix = stmts.drop_last();
        let s = stmts.last();
        assert(stmts =~= prefix.push(s));
        lemma_fold_preserves_well_formed(prefix);
        lemma_lift_is_well_formed(s);
        lemma_followed_by_preserves_well_formed(fold_left(prefix), lift(s));
        assert(stmts.last() == s);
    }
}

} // verus!
