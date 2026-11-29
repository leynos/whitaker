//! Behaviour-driven tests for paragraph I/O summaries.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use whitaker_common::paragraph::{MutationKind, ParagraphIo, StmtForm, StmtIo, StmtIoBuilder};
use whitaker_test_macros::allow_fixture_expansion_lints;

/// A local identifier the scenarios name in prose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Local {
    A,
    B,
    Seed,
    Items,
    V,
    Total,
    Out,
}

/// Maps a name used in a scenario to its identifier.
fn local(name: &str) -> Local {
    match name {
        "a" => Local::A,
        "b" => Local::B,
        "seed" => Local::Seed,
        "items" => Local::Items,
        "v" => Local::V,
        "total" => Local::Total,
        "out" => Local::Out,
        other => panic!("unknown local in scenario: {other}"),
    }
}

/// Finishes a scenario statement, which the scenarios always keep well formed.
fn built(builder: StmtIoBuilder<Local>) -> StmtIo<Local> {
    match builder.build() {
        Ok(statement) => statement,
        Err(error) => panic!("scenario statement should be well formed: {error:?}"),
    }
}

/// The statements a scenario has built and the summary it produced.
#[derive(Default)]
struct ParagraphWorld {
    statements: RefCell<Vec<StmtIo<Local>>>,
    summary: RefCell<Option<ParagraphIo<Local>>>,
}

impl ParagraphWorld {
    /// Appends one statement to the paragraph under construction.
    fn push(&self, builder: StmtIoBuilder<Local>) {
        self.statements.borrow_mut().push(built(builder));
    }

    /// Summarizes the accumulated statements in source order.
    fn summarize(&self) {
        let summary = ParagraphIo::summarize(self.statements.borrow().iter());
        self.summary.replace(Some(summary));
    }

    /// Returns the summary, which every `Then` step requires.
    fn summary(&self) -> ParagraphIo<Local> {
        self.summary.borrow().as_ref().map_or_else(
            || panic!("the statements have not been summarized"),
            std::clone::Clone::clone,
        )
    }
}

#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> ParagraphWorld { ParagraphWorld::default() }

#[given("a statement that defines {first} and reads {second}")]
fn given_definition_and_read(world: &ParagraphWorld, first: String, second: String) {
    let mut builder = StmtIoBuilder::new(StmtForm::SimpleLet {
        binding: local(&first),
        is_ascribed: false,
    });
    builder.read(local(&second));
    world.push(builder);
}

#[given("a statement that defines {name} without reading anything")]
fn given_definition(world: &ParagraphWorld, name: String) {
    let builder = StmtIoBuilder::new(StmtForm::SimpleLet {
        binding: local(&name),
        is_ascribed: false,
    });
    world.push(builder);
}

#[given("a statement that modifies {name} as a method receiver")]
fn given_method_receiver(world: &ParagraphWorld, name: String) {
    let mut builder = StmtIoBuilder::new(StmtForm::Semi);
    builder.modify(local(&name), MutationKind::MethodReceiver);
    world.push(builder);
}

#[given("a statement that kills {killed} and reads {read}")]
fn given_kill_and_read(world: &ParagraphWorld, killed: String, read: String) {
    let mut builder = StmtIoBuilder::new(StmtForm::Semi);
    builder.kill(local(&killed));
    builder.read(local(&read));
    world.push(builder);
}

#[when("the statements are summarized in order")]
fn when_summarized(world: &ParagraphWorld) { world.summarize(); }

#[then("the paragraph inputs are {name}")]
fn then_inputs_are(world: &ParagraphWorld, name: String) {
    assert_eq!(
        world.summary().inputs(),
        &std::collections::BTreeSet::from([local(&name)])
    );
}

#[then("the paragraph defines {first} and {second}")]
fn then_defines(world: &ParagraphWorld, first: String, second: String) {
    assert_eq!(
        world.summary().defs(),
        &std::collections::BTreeSet::from([local(&first), local(&second)])
    );
}

#[then("the paragraph externally modifies {name}")]
fn then_externally_modifies(world: &ParagraphWorld, name: String) {
    assert_eq!(
        world.summary().external_muts(),
        &std::collections::BTreeSet::from([local(&name)])
    );
}

#[then("the paragraph has no external modifications")]
fn then_has_no_external_modifications(world: &ParagraphWorld) {
    assert!(world.summary().external_muts().is_empty());
}

#[then("the paragraph externally overwrites {name}")]
fn then_externally_overwrites(world: &ParagraphWorld, name: String) {
    assert_eq!(
        world.summary().external_overwrites(),
        std::collections::BTreeSet::from([local(&name)])
    );
}

#[scenario(path = "tests/features/paragraph_io.feature", index = 0)]
fn scenario_later_statement_consumes_definition(world: ParagraphWorld) { let _ = world; }

#[scenario(path = "tests/features/paragraph_io.feature", index = 1)]
fn scenario_external_modification_is_an_input(world: ParagraphWorld) { let _ = world; }

#[scenario(path = "tests/features/paragraph_io.feature", index = 2)]
fn scenario_internal_modification_stays_internal(world: ParagraphWorld) { let _ = world; }

#[scenario(path = "tests/features/paragraph_io.feature", index = 3)]
fn scenario_overwrite_is_an_output(world: ParagraphWorld) { let _ = world; }
