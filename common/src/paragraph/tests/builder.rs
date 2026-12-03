//! Unit tests for [`StmtIoBuilder`].

use std::collections::{BTreeMap, BTreeSet};

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::paragraph::{
    GuardKind,
    GuardSet,
    MutationKind,
    MutationKinds,
    StmtForm,
    StmtIoBuilder,
    StmtIoError,
};

/// Builds a simple-`let` statement that binds `binding`.
fn simple_let(binding: &'static str) -> StmtIoBuilder<&'static str> {
    StmtIoBuilder::new(StmtForm::SimpleLet {
        binding,
        is_ascribed: false,
    })
}

/// Builds a semicolon-terminated expression statement.
fn semi() -> StmtIoBuilder<&'static str> { StmtIoBuilder::new(StmtForm::Semi) }

/// A way to make a definition conflict with the statement that defines it.
#[derive(Clone, Copy, Debug)]
enum Conflict {
    Read,
    Kill,
    Modify,
}

/// Applies one conflicting event to a builder.
fn apply_conflict(builder: &mut StmtIoBuilder<&'static str>, conflict: Conflict) {
    match conflict {
        Conflict::Read => builder.read("x"),
        Conflict::Kill => builder.kill("x"),
        Conflict::Modify => builder.modify("x", MutationKind::MethodReceiver),
    }
}

/// Verifies that a simple let records its binding as a definition.
#[test]
fn simple_let_records_its_binding_as_a_definition() {
    use googletest::prelude::{assert_that, eq};

    let io = simple_let("out")
        .build()
        .expect("a simple let is well formed");

    assert_eq!(
        io.form(),
        StmtForm::SimpleLet {
            binding: "out",
            is_ascribed: false,
        }
    );
    assert_eq!(io.defs(), &BTreeSet::from(["out"]));
    assert_that!(io.kills().len(), eq(0));
    assert_that!(io.uses().len(), eq(0));
}

/// Verifies that ascription is preserved in the form.
#[test]
fn ascription_is_preserved_in_the_form() {
    let builder = StmtIoBuilder::new(StmtForm::SimpleLet {
        binding: "out",
        is_ascribed: true,
    });
    let io = builder.build().expect("a simple let is well formed");

    assert_eq!(
        io.form(),
        StmtForm::SimpleLet {
            binding: "out",
            is_ascribed: true,
        }
    );
}

/// Verifies that redefining a simple let binding is idempotent.
#[test]
fn redefining_a_simple_let_binding_is_idempotent() {
    let mut builder = simple_let("out");
    builder.define("out");
    let io = builder.build().expect("a simple let is well formed");

    assert_eq!(io.defs(), &BTreeSet::from(["out"]));
}

/// Verifies that a pattern let records explicit definitions.
#[test]
fn pattern_let_records_explicit_definitions() {
    let mut builder = StmtIoBuilder::new(StmtForm::PatternLet);
    builder.define("a");
    builder.define("b");
    builder.read("seed");
    let io = builder.build().expect("the pattern bindings are distinct");

    assert_eq!(io.defs(), &BTreeSet::from(["a", "b"]));
    assert_eq!(io.uses(), &BTreeSet::from(["seed"]));
}

/// Verifies that a kill coexists with a read of the same local.
#[test]
fn a_kill_coexists_with_a_read_of_the_same_local() {
    let mut builder = semi();
    builder.read("x");
    builder.kill("x");
    let io = builder.build().expect("a killed local may also be read");

    assert_eq!(io.uses(), &BTreeSet::from(["x"]));
    assert_eq!(io.kills(), &BTreeSet::from(["x"]));
}

/// Verifies that `modify` records a read and the kind.
#[rstest]
#[case(MutationKind::CompoundAssign)]
#[case(MutationKind::ProjectionWrite)]
#[case(MutationKind::MutBorrow)]
#[case(MutationKind::MethodReceiver)]
fn modify_records_a_read_and_the_kind(#[case] kind: MutationKind) {
    let mut builder = semi();
    builder.modify("items", kind);
    let io = builder
        .build()
        .expect("modifying an unread local is well formed");
    let expected_kinds: MutationKinds = [kind].into_iter().collect();

    assert_eq!(io.uses(), &BTreeSet::from(["items"]));
    assert_eq!(io.muts(), &BTreeMap::from([("items", expected_kinds)]));
}

/// Verifies that modification kinds accumulate per local.
#[test]
fn modification_kinds_accumulate_per_local() {
    let mut builder = semi();
    builder.modify("items", MutationKind::MutBorrow);
    builder.modify("items", MutationKind::MethodReceiver);
    let io = builder
        .build()
        .expect("modifying an unread local is well formed");
    let expected_kinds: MutationKinds = [MutationKind::MutBorrow, MutationKind::MethodReceiver]
        .into_iter()
        .collect();

    assert_eq!(io.muts(), &BTreeMap::from([("items", expected_kinds)]));
}

/// Verifies that guards accumulate.
#[test]
fn guards_accumulate() {
    let mut builder = semi();
    builder.guard(GuardKind::Branch);
    builder.guard(GuardKind::Await);
    let io = builder
        .build()
        .expect("guards do not affect well-formedness");

    assert_eq!(
        io.guards(),
        GuardSet::empty()
            .with(GuardKind::Branch)
            .with(GuardKind::Await)
    );
}

/// Verifies that internal bindings leave every free set.
#[test]
fn internal_bindings_leave_every_free_set() {
    let mut builder = semi();
    builder.bind_internal("t");
    builder.read("t");
    builder.kill("t");
    builder.modify("t", MutationKind::MutBorrow);
    let io = builder
        .build()
        .expect("internal bindings are not free locals");

    assert!(io.uses().is_empty(), "uses: {:?}", io.uses());
    assert!(io.kills().is_empty(), "kills: {:?}", io.kills());
    assert!(io.muts().is_empty(), "muts: {:?}", io.muts());
}

/// Verifies that it reports a definition that is also used.
#[rstest]
#[case::read(Conflict::Read)]
#[case::kill(Conflict::Kill)]
#[case::modify(Conflict::Modify)]
fn reports_a_definition_that_is_also_used(#[case] conflict: Conflict) {
    let mut builder = simple_let("x");
    apply_conflict(&mut builder, conflict);

    assert_eq!(builder.build(), Err(StmtIoError::DefinedAndUsed("x")));
}

/// Verifies that it reports a definition that is also bound internally.
#[test]
fn reports_a_definition_that_is_also_bound_internally() {
    let mut builder = simple_let("x");
    builder.bind_internal("x");

    assert_eq!(builder.build(), Err(StmtIoError::DefinedAndInternal("x")));
}

/// Verifies that it names the smallest offending local.
#[test]
fn names_the_smallest_offending_local() {
    let mut builder = semi();
    builder.define("a");
    builder.define("b");
    builder.read("a");
    builder.read("b");

    assert_eq!(builder.build(), Err(StmtIoError::DefinedAndUsed("a")));
}

/// Verifies that a def/use overlap wins over an internal conflict.
#[test]
fn a_def_use_overlap_wins_over_an_internal_conflict() {
    let mut builder = semi();
    builder.define("a");
    builder.bind_internal("a");
    builder.define("b");
    builder.read("b");

    assert_eq!(builder.build(), Err(StmtIoError::DefinedAndUsed("b")));
}

/// Verifies that it rejects a simple let that defines beyond its binding.
#[test]
fn rejects_a_simple_let_that_defines_beyond_its_binding() {
    let mut builder = simple_let("x");
    builder.define("y");

    assert_eq!(builder.build(), Err(StmtIoError::ExtraDefinition("y")));
}

/// Verifies that it accepts a simple let that defines only its binding.
#[test]
fn accepts_a_simple_let_that_defines_only_its_binding() {
    let mut builder = simple_let("x");
    builder.define("x");
    builder.read("seed");

    let io = builder
        .build()
        .expect("redefining the binding is not an extra definition");

    assert_eq!(io.defs(), &BTreeSet::from(["x"]), "defs: {:?}", io.defs());
}

/// Verifies that an internal conflict wins over an extra definition.
#[test]
fn an_internal_conflict_wins_over_an_extra_definition() {
    let mut builder = simple_let("x");
    builder.bind_internal("x");
    builder.define("y");

    assert_eq!(builder.build(), Err(StmtIoError::DefinedAndInternal("x")));
}
