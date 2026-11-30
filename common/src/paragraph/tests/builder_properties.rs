//! Property tests for [`StmtIoBuilder`] well-formedness and determinism.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use crate::paragraph::{
    GuardKind,
    GuardSet,
    MutationKind,
    MutationKinds,
    StmtForm,
    StmtIoBuilder,
    StmtIoError,
};

/// One event a HIR visitor can report for a statement.
#[derive(Clone, Debug)]
enum Event {
    Define(u8),
    Internal(u8),
    Read(u8),
    Kill(u8),
    Modify(u8, MutationKind),
    Guard(GuardKind),
}

/// The statement shape a generated case uses.
#[derive(Clone, Copy, Debug)]
enum FormSpec {
    Simple { binding: u8 },
    Other,
}

/// The fact sets a statement accumulates, independent of its form.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Expectation {
    defs: BTreeSet<u8>,
    kills: BTreeSet<u8>,
    uses: BTreeSet<u8>,
    muts: BTreeMap<u8, MutationKinds>,
    guards: GuardSet,
}

/// The reference model's verdict for a generated event sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    Ok(Expectation),
    Err(StmtIoError<u8>),
}

/// Generates any guard kind.
fn arb_guard_kind() -> impl Strategy<Value = GuardKind> {
    prop::sample::select(GuardKind::ALL.to_vec())
}

/// Generates any mutation kind.
fn arb_mutation_kind() -> impl Strategy<Value = MutationKind> {
    prop::sample::select(MutationKind::ALL.to_vec())
}

/// Generates any single builder event.
fn arb_event() -> impl Strategy<Value = Event> {
    prop_oneof![
        (0_u8..8).prop_map(Event::Define),
        (0_u8..8).prop_map(Event::Internal),
        (0_u8..8).prop_map(Event::Read),
        (0_u8..8).prop_map(Event::Kill),
        ((0_u8..8), arb_mutation_kind()).prop_map(|(local, kind)| Event::Modify(local, kind)),
        arb_guard_kind().prop_map(Event::Guard),
    ]
}

/// Generates a statement shape.
fn arb_form_spec() -> impl Strategy<Value = FormSpec> {
    prop_oneof![
        (0_u8..8).prop_map(|binding| FormSpec::Simple { binding }),
        Just(FormSpec::Other),
    ]
}

/// Generates events with the interesting classes present by construction: an
/// internal-binding-and-read pair, a modify that must imply a read, and a
/// kill-and-read pair.
fn arb_planted_events() -> impl Strategy<Value = Vec<Event>> {
    prop::collection::vec(arb_event(), 0..=16).prop_map(|mut events| {
        events.extend([
            Event::Define(4),
            Event::Internal(1),
            Event::Read(1),
            Event::Modify(2, MutationKind::MethodReceiver),
            Event::Kill(3),
            Event::Read(3),
        ]);
        events
    })
}

/// Generates planted events with one sort key per event.
fn arb_events_with_keys() -> impl Strategy<Value = (Vec<Event>, Vec<u64>)> {
    arb_planted_events().prop_flat_map(|events| {
        let count = events.len();
        (Just(events), prop::collection::vec(any::<u64>(), count))
    })
}

/// Returns the HIR form for a generated shape.
fn stmt_form(spec: FormSpec) -> StmtForm<u8> {
    match spec {
        FormSpec::Simple { binding } => StmtForm::SimpleLet {
            binding,
            is_ascribed: false,
        },
        FormSpec::Other => StmtForm::Expr,
    }
}

/// Drops explicit definitions when the form already records the binding.
///
/// A [`StmtForm::SimpleLet`] promises exactly one definition, so a second
/// `define` would make the generated fact violate well-formedness rule WF-3
/// rather than exercise the builder.
fn events_for_form(spec: FormSpec, events: &[Event]) -> Vec<Event> {
    match spec {
        FormSpec::Simple { .. } => events
            .iter()
            .filter(|event| !matches!(event, Event::Define(_)))
            .cloned()
            .collect(),
        FormSpec::Other => events.to_vec(),
    }
}

/// Applies one event to a real builder.
fn apply(builder: &mut StmtIoBuilder<u8>, event: &Event) {
    match *event {
        Event::Define(local) => builder.define(local),
        Event::Internal(local) => builder.bind_internal(local),
        Event::Read(local) => builder.read(local),
        Event::Kill(local) => builder.kill(local),
        Event::Modify(local, kind) => builder.modify(local, kind),
        Event::Guard(kind) => builder.guard(kind),
    }
}

/// Builds a statement from generated events and reports the outcome sets.
fn build_outcome(spec: FormSpec, events: &[Event]) -> Outcome {
    let mut builder = StmtIoBuilder::new(stmt_form(spec));
    for event in events {
        apply(&mut builder, event);
    }
    match builder.build() {
        Ok(io) => Outcome::Ok(Expectation {
            defs: io.defs().clone(),
            kills: io.kills().clone(),
            uses: io.uses().clone(),
            muts: io.muts().clone(),
            guards: io.guards(),
        }),
        Err(error) => Outcome::Err(error),
    }
}

/// Builds the reference model's empty fact for a statement form.
fn initial_fact(spec: FormSpec) -> Expectation {
    Expectation {
        defs: match spec {
            FormSpec::Simple { binding } => BTreeSet::from([binding]),
            FormSpec::Other => BTreeSet::new(),
        },
        kills: BTreeSet::new(),
        uses: BTreeSet::new(),
        muts: BTreeMap::new(),
        guards: GuardSet::empty(),
    }
}

/// Applies one event to the reference model's state.
fn apply_expected(fact: &mut Expectation, internal: &mut BTreeSet<u8>, event: &Event) {
    match *event {
        Event::Define(local) => {
            fact.defs.insert(local);
        }
        Event::Internal(local) => {
            internal.insert(local);
        }
        Event::Read(local) => {
            fact.uses.insert(local);
        }
        Event::Kill(local) => {
            fact.kills.insert(local);
        }
        Event::Modify(local, kind) => {
            fact.uses.insert(local);
            let kinds = fact.muts.entry(local).or_default();
            *kinds = kinds.with(kind);
        }
        Event::Guard(kind) => fact.guards = fact.guards.with(kind),
    }
}

/// Reports the reference model's first error, or its finished fact.
fn finish_expected(fact: Expectation, internal: &BTreeSet<u8>) -> Outcome {
    if let Some(local) = fact.defs.iter().find(|local| {
        fact.uses.contains(*local) || fact.kills.contains(*local) || fact.muts.contains_key(*local)
    }) {
        return Outcome::Err(StmtIoError::DefinedAndUsed(*local));
    }
    if let Some(local) = fact.defs.iter().find(|local| internal.contains(*local)) {
        return Outcome::Err(StmtIoError::DefinedAndInternal(*local));
    }
    Outcome::Ok(fact)
}

/// Computes the reference model's verdict for generated events.
fn expected(spec: FormSpec, events: &[Event]) -> Outcome {
    let mut fact = initial_fact(spec);
    let mut internal = BTreeSet::new();
    for event in events {
        apply_expected(&mut fact, &mut internal, event);
    }
    for local in &internal {
        fact.kills.remove(local);
        fact.uses.remove(local);
        fact.muts.remove(local);
    }
    finish_expected(fact, &internal)
}

/// Asserts the well-formedness rules a built fact must satisfy.
fn assert_well_formed(spec: FormSpec, fact: &Expectation) {
    for local in fact.muts.keys() {
        assert!(
            fact.uses.contains(local),
            "WF-1: modified local {local} must also be read"
        );
    }
    for local in &fact.defs {
        assert!(!fact.uses.contains(local), "WF-2: def {local} also read");
        assert!(!fact.kills.contains(local), "WF-2: def {local} also killed");
        assert!(
            !fact.muts.contains_key(local),
            "WF-2: def {local} also modified"
        );
    }
    if let FormSpec::Simple { binding } = spec {
        assert_eq!(
            fact.defs,
            BTreeSet::from([binding]),
            "WF-3: a simple let defines exactly its binding"
        );
    }
}

/// Tags an event with its class, for the non-vacuity check.
fn event_tag(event: &Event) -> &'static str {
    match event {
        Event::Define(_) => "define",
        Event::Internal(_) => "internal",
        Event::Read(_) => "read",
        Event::Kill(_) => "kill",
        Event::Modify(..) => "modify",
        Event::Guard(_) => "guard",
    }
}

proptest! {
    /// `build` agrees with the reference model and yields a well-formed fact
    /// or one of the two documented errors.
    #[test]
    fn build_matches_the_reference_model(
        spec in arb_form_spec(),
        events in arb_planted_events(),
    ) {
        let filtered = events_for_form(spec, &events);
        let actual = build_outcome(spec, &filtered);
        let classes: BTreeSet<&str> = filtered.iter().map(event_tag).collect();

        // Non-vacuity: the planted events always cover several classes at once.
        prop_assert!(classes.len() >= 3, "only planted classes: {classes:?}");
        prop_assert_eq!(&actual, &expected(spec, &filtered));
        if let Outcome::Ok(fact) = &actual {
            assert_well_formed(spec, fact);
        }
    }

    /// `build` is invariant under any permutation of the event sequence.
    #[test]
    fn build_is_order_independent(
        spec in arb_form_spec(),
        (events, keys) in arb_events_with_keys(),
    ) {
        let original = events_for_form(spec, &events);
        let mut keyed: Vec<(u64, Event)> =
            keys.into_iter().zip(original.iter().cloned()).collect();
        keyed.sort_by_key(|(key, _)| *key);
        let permuted: Vec<Event> = keyed.into_iter().map(|(_, event)| event).collect();

        prop_assert_eq!(permuted.len(), original.len());
        prop_assert_eq!(
            build_outcome(spec, &original),
            build_outcome(spec, &permuted),
        );
    }
}
