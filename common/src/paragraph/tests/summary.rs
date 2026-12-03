//! Unit tests for paragraph composition.

use std::collections::BTreeSet;

use pretty_assertions::assert_eq;

use crate::paragraph::{
    GuardKind,
    GuardSet,
    MutationKind,
    ParagraphIo,
    StmtForm,
    StmtIo,
    StmtIoBuilder,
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

/// Builds a statement that defines `binding` and reads `used`.
fn defining_and_reading(binding: &'static str, used: &'static str) -> StmtIo<&'static str> {
    let mut builder = simple_let(binding);
    builder.read(used);
    builder.build().expect("a simple let is well formed")
}

/// Builds a statement that reads `used`.
fn reading(used: &'static str) -> StmtIo<&'static str> {
    let mut builder = semi();
    builder.read(used);
    builder
        .build()
        .expect("a read of an unread local is well formed")
}

/// Verifies that empty is the identity.
#[test]
fn empty_is_the_identity() {
    let paragraph = ParagraphIo::from(&defining_and_reading("a", "seed"));

    assert_eq!(
        ParagraphIo::<&str>::empty().followed_by(&paragraph),
        paragraph
    );
    assert_eq!(
        paragraph.followed_by(&ParagraphIo::<&str>::empty()),
        paragraph
    );
}

/// Verifies that `lift` records every fact.
#[test]
fn lift_records_every_fact() {
    let mut builder = simple_let("out");
    builder.read("seed");
    builder.kill("total");
    builder.modify("items", MutationKind::MethodReceiver);
    builder.guard(GuardKind::Branch);
    let statement = builder.build().expect("the fact sets are disjoint");
    let paragraph = ParagraphIo::from(&statement);

    assert_eq!(paragraph.defs(), &BTreeSet::from(["out"]));
    assert_eq!(paragraph.kills(), &BTreeSet::from(["total"]));
    assert_eq!(paragraph.inputs(), &BTreeSet::from(["items", "seed"]));
    assert_eq!(paragraph.external_muts(), &BTreeSet::from(["items"]));
    assert_eq!(
        paragraph.guards(),
        GuardSet::empty().with(GuardKind::Branch)
    );
}

/// Verifies that an earlier definition satisfies a later read.
#[test]
fn an_earlier_definition_satisfies_a_later_read() {
    let defines = ParagraphIo::from(&defining_and_reading("a", "seed"));
    let reads = ParagraphIo::from(&reading("a"));
    let paragraph = defines.followed_by(&reads);

    assert_eq!(paragraph.defs(), &BTreeSet::from(["a"]));
    assert_eq!(paragraph.inputs(), &BTreeSet::from(["seed"]));
}

/// Verifies that an earlier kill satisfies a later read.
#[test]
fn an_earlier_kill_satisfies_a_later_read() {
    let mut builder = semi();
    builder.kill("total");
    let kill = ParagraphIo::from(&builder.build().expect("a kill is well formed"));
    let paragraph = kill.followed_by(&ParagraphIo::from(&reading("total")));

    assert_eq!(paragraph.inputs(), &BTreeSet::new());
    assert_eq!(paragraph.kills(), &BTreeSet::from(["total"]));
}

/// Verifies that an input read twice stays an input.
#[test]
fn an_input_read_twice_stays_an_input() {
    let paragraph = ParagraphIo::from(&defining_and_reading("a", "seed"))
        .followed_by(&ParagraphIo::from(&reading("seed")));

    assert_eq!(paragraph.inputs(), &BTreeSet::from(["seed"]));
}

/// Verifies that guards are unioned.
#[test]
fn guards_are_unioned() {
    let mut branch = semi();
    branch.guard(GuardKind::Branch);
    let mut await_guards = semi();
    await_guards.guard(GuardKind::Await);
    let paragraph = ParagraphIo::from(&branch.build().expect("guards are free")).followed_by(
        &ParagraphIo::from(&await_guards.build().expect("guards are free")),
    );

    assert_eq!(
        paragraph.guards(),
        GuardSet::empty()
            .with(GuardKind::Branch)
            .with(GuardKind::Await)
    );
}

/// Verifies that external overwrites exclude definitions.
#[test]
fn external_overwrites_exclude_definitions() {
    let mut kills_a = semi();
    kills_a.kill("a");
    let paragraph = ParagraphIo::from(&defining_and_reading("a", "seed")).followed_by(
        &ParagraphIo::from(&kills_a.build().expect("a kill is well formed")),
    );

    assert_eq!(paragraph.kills(), &BTreeSet::from(["a"]));
    assert!(paragraph.external_overwrites().is_empty());
}

/// Verifies that preceding with `preceded_by` keeps a use that is also killed.
#[test]
fn preceded_by_keeps_a_use_that_is_also_killed() {
    // `x = x + 1;` both reads and kills `x`, so the input survives the
    // subtraction. The union-first order would drop it.
    let mut increments_builder = semi();
    increments_builder.read("x");
    increments_builder.kill("x");
    let increments = increments_builder
        .build()
        .expect("a kill may coexist with a read");

    let paragraph = ParagraphIo::empty().preceded_by(&increments);

    assert_eq!(paragraph.inputs(), &BTreeSet::from(["x"]));
    assert_eq!(paragraph.kills(), &BTreeSet::from(["x"]));
}

/// Verifies that preceding with `preceded_by` accumulates definitions and guards.
#[test]
fn preceded_by_accumulates_definitions_and_guards() {
    let mut guard_builder = semi();
    guard_builder.guard(GuardKind::Loop);
    guard_builder.kill("total");
    let guarded = guard_builder.build().expect("guards are free");

    let paragraph = ParagraphIo::from(&reading("total")).preceded_by(&guarded);

    assert_eq!(paragraph.guards(), GuardSet::empty().with(GuardKind::Loop));
    assert_eq!(paragraph.kills(), &BTreeSet::from(["total"]));
    assert_eq!(paragraph.inputs(), &BTreeSet::new());
}

/// Verifies that `summarize` of no statements is empty.
#[test]
fn summarize_of_no_statements_is_empty() {
    let empty: [StmtIo<&str>; 0] = [];

    assert_eq!(
        ParagraphIo::summarize(empty.iter()),
        ParagraphIo::<&str>::empty()
    );
}

/// Verifies that `summarize` folds from the left.
#[test]
fn summarize_folds_from_the_left() {
    let first = defining_and_reading("a", "seed");
    let second = defining_and_reading("b", "a");
    let third = reading("b");
    let statements = [first, second, third];

    let summarized = ParagraphIo::summarize(statements.iter());
    let folded = statements
        .iter()
        .fold(ParagraphIo::empty(), |summary, statement| {
            summary.followed_by(&ParagraphIo::from(statement))
        });

    assert_eq!(summarized, folded);
    assert_eq!(summarized.inputs(), &BTreeSet::from(["seed"]));
}
