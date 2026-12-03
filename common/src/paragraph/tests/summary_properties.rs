//! Property tests tying paragraph composition to its declarative
//! specification.
//!
//! The specification below is an executable transcription of the Verus
//! sidecar in `verus/paragraph_io_summary.rs`. Keep the two in step: the
//! sidecar proves the model, and these properties tie the compiled code to it.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use crate::paragraph::{
    GuardKind,
    GuardSet,
    MutationKind,
    MutationKinds,
    ParagraphIo,
    StmtForm,
    StmtIo,
    StmtIoBuilder,
    stmt_io::StmtIoParts,
};

/// Generates any set of identifiers.
fn arb_ids() -> impl Strategy<Value = BTreeSet<u8>> { prop::collection::btree_set(0_u8..8, 0..=8) }

/// Generates any non-empty-or-empty set of mutation kinds.
fn arb_mutation_kinds() -> impl Strategy<Value = MutationKinds> {
    prop::collection::btree_set(prop::sample::select(MutationKind::ALL.to_vec()), 0..=4)
        .prop_map(|kinds| kinds.into_iter().collect())
}

/// Generates any set of guard kinds.
fn arb_guards() -> impl Strategy<Value = GuardSet> {
    prop::collection::btree_set(prop::sample::select(GuardKind::ALL.to_vec()), 0..=10)
        .prop_map(|kinds| kinds.into_iter().collect())
}

/// Generates an unconstrained statement fact, including ill-formed ones.
fn arb_stmt() -> impl Strategy<Value = StmtIo<u8>> {
    (
        arb_ids(),
        arb_ids(),
        arb_ids(),
        prop::collection::btree_map(0_u8..8, arb_mutation_kinds(), 0..=8),
        arb_guards(),
    )
        .prop_map(|(defs, kills, uses, candidate_muts, guards)| {
            let muts: BTreeMap<u8, MutationKinds> = candidate_muts
                .into_iter()
                .filter(|(local, _)| uses.contains(local))
                .collect();
            StmtIo::from_parts(StmtIoParts {
                form: StmtForm::Expr,
                defs,
                kills,
                uses,
                muts,
                guards,
            })
        })
}

/// Generates an unconstrained sequence of statement facts.
fn arb_sequence() -> impl Strategy<Value = Vec<StmtIo<u8>>> {
    prop::collection::vec(arb_stmt(), 0..=12)
}

/// Generates an arbitrary paragraph by summarizing a sequence.
fn arb_paragraph() -> impl Strategy<Value = ParagraphIo<u8>> {
    arb_sequence().prop_map(|stmts| ParagraphIo::summarize(stmts.iter()))
}

/// `spec_D`: every local any statement defines.
fn spec_defs(stmts: &[StmtIo<u8>]) -> BTreeSet<u8> {
    stmts
        .iter()
        .flat_map(|statement| statement.defs().iter().copied())
        .collect()
}

/// `spec_K`: every local any statement kills.
fn spec_kills(stmts: &[StmtIo<u8>]) -> BTreeSet<u8> {
    stmts
        .iter()
        .flat_map(|statement| statement.kills().iter().copied())
        .collect()
}

/// The declarative component that names one set of locals per statement.
#[derive(Clone, Copy)]
enum SpecLocals {
    /// `spec_I`: the statement's reads.
    Uses,
    /// `spec_X`: the statement's in-place modifications.
    Muts,
}

/// Collects the named component's locals, excluding everything an earlier
/// statement produced.
fn spec_unproduced(stmts: &[StmtIo<u8>], component: SpecLocals) -> BTreeSet<u8> {
    let mut accumulated = BTreeSet::new();
    let mut produced = BTreeSet::new();
    for statement in stmts {
        let named: BTreeSet<u8> = match component {
            SpecLocals::Uses => statement.uses().clone(),
            SpecLocals::Muts => statement.muts().keys().copied().collect(),
        };
        accumulated.extend(named.difference(&produced).copied());
        produced.extend(statement.defs().iter().copied());
        produced.extend(statement.kills().iter().copied());
    }
    accumulated
}

/// `spec_Γ`: the union of every statement's guards.
fn spec_guards(stmts: &[StmtIo<u8>]) -> GuardSet {
    stmts.iter().fold(GuardSet::empty(), |guards, statement| {
        guards.union(statement.guards())
    })
}

/// Advances the deterministic bit source.
fn next_state(state: u64) -> u64 {
    let mut next = state;
    next ^= next << 13;
    next ^= next >> 7;
    next ^= next << 17;
    next
}

/// Draws one deterministic bit.
fn next_bit(state: &mut u64) -> bool {
    *state = next_state(*state);
    *state & 1 == 1
}

/// Pins identifier 0 to a definition at statement 0, identifier 6 to an
/// external read, and identifier 7 to an external kill, so generated
/// summaries have non-empty defs and inputs and the planted kill can
/// suppress a later read.
fn effective_assignment(assignment: &[Option<usize>], len: usize) -> Vec<Option<usize>> {
    assignment
        .iter()
        .enumerate()
        .map(|(id, defined_at)| match id {
            0 => Some(0),
            6 | 7 => None,
            _ => defined_at.filter(|defined| *defined < len),
        })
        .collect()
}

/// Builds a use-before-def-free sequence whose reads only name locals an
/// earlier statement defines, or locals no statement defines.
fn well_scoped_sequence(
    requested_len: usize,
    assignment: &[Option<usize>],
    seed: u64,
) -> Vec<StmtIo<u8>> {
    // The planted kill-then-read pair needs a later statement to read local 7.
    let len = requested_len.max(2);
    let effective = effective_assignment(assignment, len);
    let mut state = seed | 1;
    let mut statements = Vec::with_capacity(len);
    for index in 0..len {
        let available: Vec<u8> = (0_u8..8)
            .zip(effective.iter())
            .filter(|(_, defined_at)| defined_at.is_none_or(|defined| defined < index))
            .map(|(id, _)| id)
            .collect();
        let defs: BTreeSet<u8> = (0_u8..8)
            .zip(effective.iter())
            .filter(|(_, defined_at)| **defined_at == Some(index))
            .map(|(id, _)| id)
            .collect();
        let mut uses: BTreeSet<u8> = available
            .iter()
            .copied()
            .filter(|_| next_bit(&mut state))
            .collect();
        let mut kills: BTreeSet<u8> = available
            .iter()
            .copied()
            .filter(|_| next_bit(&mut state))
            .collect();
        let mut muts: BTreeMap<u8, MutationKinds> = uses
            .iter()
            .copied()
            .filter(|_| next_bit(&mut state))
            .map(|local| (local, MutationKinds::empty().with(MutationKind::MutBorrow)))
            .collect();
        if index == 0 {
            // Local 6 is read but never defined or killed, so the summary
            // always has an external input to observe.
            uses.insert(6);
            // Statement 0 must kill local 7 without reading it, or the later
            // read would already be an input and the kill-suppression path
            // would go untested.
            uses.remove(&7);
            muts.remove(&7);
        }
        if len > 1 && index + 1 == len {
            uses.insert(0);
        }
        // Plant a kill-then-read pair: statement 0 kills local 7 without
        // reading it, and the last statement reads it. Because the kill
        // produces 7, the later read must NOT become an input — that is the
        // subtraction the `OB-C3` and `OB-C6` specifications must perform.
        if index == 0 {
            kills.insert(7);
        }
        if len > 1 && index + 1 == len {
            uses.insert(7);
        }
        statements.push(StmtIo::from_parts(StmtIoParts {
            form: StmtForm::Expr,
            defs,
            kills,
            uses,
            muts,
            guards: GuardSet::empty(),
        }));
    }
    statements
}

proptest! {
    /// OB-C1: the empty paragraph is both identities.
    #[test]
    fn empty_is_the_identity(paragraph in arb_paragraph()) {
        prop_assert_eq!(
            ParagraphIo::empty().followed_by(&paragraph),
            paragraph.clone(),
        );
        prop_assert_eq!(
            paragraph.followed_by(&ParagraphIo::empty()),
            paragraph,
        );
    }

    /// OB-C2: composition is associative.
    #[test]
    fn followed_by_is_associative(
        first in arb_paragraph(),
        second in arb_paragraph(),
        third in arb_paragraph(),
    ) {
        prop_assert_eq!(
            first.followed_by(&second).followed_by(&third),
            first.followed_by(&second.followed_by(&third)),
        );
    }

    /// OB-C3: the incremental fold equals the declarative specification.
    #[test]
    fn fold_agrees_with_the_declarative_specification(
        stmts in prop_oneof![
            arb_sequence(),
            (1_usize..=12, prop::collection::vec(prop::option::of(0_usize..12), 8), any::<u64>())
                .prop_map(|(len, assignment, seed)| well_scoped_sequence(len, &assignment, seed)),
        ],
    ) {
        let summary = ParagraphIo::summarize(stmts.iter());

        prop_assert_eq!(summary.defs(), &spec_defs(&stmts));
        prop_assert_eq!(summary.kills(), &spec_kills(&stmts));
        prop_assert_eq!(
            summary.inputs(),
            &spec_unproduced(&stmts, SpecLocals::Uses),
        );
        prop_assert_eq!(
            summary.external_muts(),
            &spec_unproduced(&stmts, SpecLocals::Muts),
        );
        prop_assert_eq!(summary.guards(), spec_guards(&stmts));
    }

    /// OB-C4: building backward with `preceded_by` equals the left fold.
    #[test]
    fn preceded_by_fold_equals_the_left_fold(stmts in arb_sequence()) {
        let left = ParagraphIo::summarize(stmts.iter());
        let right = stmts.iter().rev().fold(ParagraphIo::empty(), |summary, statement| {
            summary.preceded_by(statement)
        });

        prop_assert_eq!(left, right);
    }

    /// OB-C5a: external modifications are always inputs.
    #[test]
    fn external_modifications_are_inputs(stmts in arb_sequence()) {
        let summary = ParagraphIo::summarize(stmts.iter());

        prop_assert!(summary.external_muts().is_subset(summary.inputs()));
    }

    /// OB-C5b: a use-before-def-free, well-formed sequence never makes a
    /// definition an input.
    #[test]
    fn definitions_are_never_inputs_for_well_scoped_sequences(
        len in 1_usize..=12,
        assignment in prop::collection::vec(prop::option::of(0_usize..12), 8),
        seed in any::<u64>(),
    ) {
        let statements = well_scoped_sequence(len, &assignment, seed);
        let summary = ParagraphIo::summarize(statements.iter());

        prop_assert!(!summary.defs().is_empty(), "planted definition vanished");
        prop_assert!(!summary.inputs().is_empty(), "planted external read vanished");
        prop_assert!(summary.defs().is_disjoint(summary.inputs()));
    }

    /// OB-C6: the backward update rule keeps uses and subtracts produced
    /// locals, in that operand order.
    #[test]
    fn the_slice_update_rule_holds(
        paragraph in arb_paragraph(),
        statement in arb_stmt(),
    ) {
        let mut expected_inputs = paragraph.inputs().clone();
        for produced in statement.defs().iter().chain(statement.kills().iter()) {
            expected_inputs.remove(produced);
        }
        expected_inputs.extend(statement.uses().iter().copied());

        let updated = paragraph.preceded_by(&statement);
        prop_assert_eq!(updated.inputs(), &expected_inputs);
    }

    /// The planted kill suppresses the later read: statement 0 kills local 7
    /// without reading it, a later statement reads it, and the summary does
    /// not list 7 as an input.
    #[test]
    fn a_planted_kill_suppresses_the_later_read(
        len in 1_usize..=12,
        assignment in prop::collection::vec(prop::option::of(0_usize..12), 8),
        seed in any::<u64>(),
    ) {
        let statements = well_scoped_sequence(len, &assignment, seed);
        let summary = ParagraphIo::summarize(statements.iter());

        let first = statements.first().expect("the generator produced a first statement");
        prop_assert!(statements.len() >= 2, "the planted case needs two statements");
        prop_assert!(first.kills().contains(&7), "statement 0 must kill local 7");
        prop_assert!(!first.uses().contains(&7), "statement 0 must not read local 7");
        prop_assert!(
            statements.iter().skip(1).any(|s| s.uses().contains(&7)),
            "a later statement must read local 7",
        );
        prop_assert!(!summary.inputs().contains(&7), "the kill suppresses the later read");
        prop_assert!(summary.inputs().contains(&6), "the external read keeps inputs non-empty");
    }

    /// OB-C6 for the read-and-kill operand order: a statement that both reads
    /// and kills a local must keep it, which union-first subtraction would
    /// lose. Subtracting the produced locals first, then adding the uses,
    /// keeps it.
    #[test]
    fn the_slice_update_rule_keeps_a_read_and_kill(
        paragraph in arb_paragraph(),
        local in 0_u8..8,
    ) {
        let mut builder = StmtIoBuilder::new(StmtForm::Semi);
        builder.kill(local);
        builder.read(local);
        let statement = builder
            .build()
            .expect("a read and kill of the same local is well formed");

        let updated = paragraph.preceded_by(&statement);
        prop_assert!(updated.inputs().contains(&local), "a read-and-kill local is an input");
    }
}
