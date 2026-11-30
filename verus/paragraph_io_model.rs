//! Shared model for the paragraph I/O sidecar proof.
//!
//! This file models `common/src/paragraph/summary.rs` and the executable
//! specification in `common/src/paragraph/tests/summary_properties.rs`. It does
//! not verify the compiled Rust, the HIR adapter, or rustc's
//! `ExprUseVisitor`; those boundaries remain covered by the property suites and
//! the reviewed statement snapshot.

use vstd::prelude::*;

verus! {

pub struct StmtFact {
    pub defs: Set<int>,
    pub kills: Set<int>,
    pub uses: Set<int>,
    pub muts: Set<int>,
    pub guards: Set<int>,
}

/// One paragraph's composed facts.
pub struct ParaFact {
    pub defs: Set<int>,
    pub kills: Set<int>,
    pub inputs: Set<int>,
    pub external_muts: Set<int>,
    pub guards: Set<int>,
}

/// The locals a statement produces: its definitions and kills.
pub open spec fn stmt_produced(s: StmtFact) -> Set<int> { s.defs.union(s.kills) }

/// The locals a paragraph produces: its definitions and kills.
pub open spec fn para_produced(p: ParaFact) -> Set<int> { p.defs.union(p.kills) }

/// The locals a statement consumes: uses, kills, and in-place modifications.
pub open spec fn stmt_consumed(s: StmtFact) -> Set<int> { s.uses.union(s.kills).union(s.muts) }

/// The empty paragraph, the identity of `followed_by`.
pub open spec fn empty_para() -> ParaFact {
    ParaFact {
        defs: Set::empty(),
        kills: Set::empty(),
        inputs: Set::empty(),
        external_muts: Set::empty(),
        guards: Set::empty(),
    }
}

/// Lifts one statement into a one-statement paragraph.
pub open spec fn lift(s: StmtFact) -> ParaFact {
    ParaFact {
        defs: s.defs,
        kills: s.kills,
        inputs: s.uses,
        external_muts: s.muts,
        guards: s.guards,
    }
}

/// Composes a paragraph with the paragraph that follows it.
pub open spec fn followed_by(p: ParaFact, q: ParaFact) -> ParaFact {
    ParaFact {
        defs: p.defs.union(q.defs),
        kills: p.kills.union(q.kills),
        inputs: p.inputs.union(q.inputs.difference(para_produced(p))),
        external_muts: p.external_muts.union(q.external_muts.difference(para_produced(p))),
        guards: p.guards.union(q.guards),
    }
}

/// Prepends one statement to a paragraph, the slicer's backward step.
pub open spec fn preceded_by(p: ParaFact, s: StmtFact) -> ParaFact { followed_by(lift(s), p) }

/// The red-stage mutant kept as a standing negative control: it unions inputs
/// instead of subtracting the locals the earlier paragraph produced.
pub open spec fn naive_followed_by(p: ParaFact, q: ParaFact) -> ParaFact {
    ParaFact {
        defs: p.defs.union(q.defs),
        kills: p.kills.union(q.kills),
        inputs: p.inputs.union(q.inputs),
        external_muts: p.external_muts.union(q.external_muts),
        guards: p.guards.union(q.guards),
    }
}

/// The incremental left fold over a sequence.
pub open spec fn fold_left(stmts: Seq<StmtFact>) -> ParaFact
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        empty_para()
    } else {
        followed_by(fold_left(stmts.drop_last()), lift(stmts.last()))
    }
}

/// The declarative right fold, stated from the front of the sequence.
pub open spec fn fold_right(stmts: Seq<StmtFact>) -> ParaFact
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        empty_para()
    } else {
        followed_by(lift(stmts.first()), fold_right(stmts.drop_first()))
    }
}

/// The slicer's backward construction: prepend the remaining statements to the
/// summary of the statements that follow them.
pub open spec fn backward_fold(stmts: Seq<StmtFact>) -> ParaFact
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        empty_para()
    } else {
        preceded_by(backward_fold(stmts.drop_first()), stmts.first())
    }
}

/// `spec_D`: every local any statement defines.
pub open spec fn spec_defs(stmts: Seq<StmtFact>) -> Set<int>
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        Set::empty()
    } else {
        stmts.first().defs.union(spec_defs(stmts.drop_first()))
    }
}

/// `spec_K`: every local any statement kills.
pub open spec fn spec_kills(stmts: Seq<StmtFact>) -> Set<int>
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        Set::empty()
    } else {
        stmts.first().kills.union(spec_kills(stmts.drop_first()))
    }
}

/// `spec_Γ`: the union of every statement's guards.
pub open spec fn spec_guards(stmts: Seq<StmtFact>) -> Set<int>
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        Set::empty()
    } else {
        stmts.first().guards.union(spec_guards(stmts.drop_first()))
    }
}

/// `spec_P`: every local any statement produces.
pub open spec fn spec_produced(stmts: Seq<StmtFact>) -> Set<int> {
    spec_defs(stmts).union(spec_kills(stmts))
}

/// `spec_I`: reads that no earlier statement produced.
pub open spec fn spec_inputs(stmts: Seq<StmtFact>) -> Set<int>
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        Set::empty()
    } else {
        stmts.first().uses.union(
            spec_inputs(stmts.drop_first()).difference(stmt_produced(stmts.first())),
        )
    }
}

/// `spec_X`: modifications of locals no earlier statement produced.
pub open spec fn spec_external_muts(stmts: Seq<StmtFact>) -> Set<int>
    decreases stmts.len(),
{
    if stmts.len() == 0 {
        Set::empty()
    } else {
        stmts.first().muts.union(
            spec_external_muts(stmts.drop_first()).difference(stmt_produced(stmts.first())),
        )
    }
}

/// WF-1: every modified free local is also read.
pub open spec fn stmt_well_formed(s: StmtFact) -> bool { s.muts.subset_of(s.uses) }

/// A paragraph satisfies `X ⊆ I`.
pub open spec fn para_well_formed(p: ParaFact) -> bool { p.external_muts.subset_of(p.inputs) }

/// WF-2 for one statement: its own bindings are not free in it.
pub open spec fn stmt_defs_are_free(s: StmtFact) -> bool { s.defs.disjoint(stmt_consumed(s)) }

/// No statement consumes a local that a later statement defines.
pub open spec fn use_before_def_free(stmts: Seq<StmtFact>) -> bool {
    forall|j: int, k: int|
        0 <= j < k < stmts.len() ==> stmt_consumed(#[trigger] stmts[j]).disjoint(
            #[trigger] stmts[k].defs,
        )
}

/// Every statement of the sequence satisfies WF-2.
pub open spec fn defs_are_never_free(stmts: Seq<StmtFact>) -> bool {
    forall|i: int| 0 <= i < stmts.len() ==> stmt_defs_are_free(#[trigger] stmts[i])
}

/// Every statement of the sequence is well formed under WF-1 and WF-2.
pub open spec fn all_well_formed(stmts: Seq<StmtFact>) -> bool {
    forall|i: int|
        0 <= i < stmts.len() ==> stmt_well_formed(#[trigger] stmts[i]) && stmt_defs_are_free(
            stmts[i],
        )
}

} // verus!
