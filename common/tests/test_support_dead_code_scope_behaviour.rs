//! Behaviour-driven coverage for `test_support_dead_code` scope decisions.
//!
//! The steps call the same kernels the compiler adapter calls:
//! `IntegrationTestRoot::classify`, `dead_code_suppression`, and
//! `should_report`. Assertions live in `then` steps only.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};
use whitaker_common::{
    node_origin::NodeOrigin,
    test_support_dead_code::{
        decision::{Placement, should_report},
        layout::IntegrationTestRoot,
        suppression::{DeadCodeCoverage, LintLevel, LintLevelAttribute, dead_code_suppression},
    },
};
use whitaker_test_macros::allow_fixture_expansion_lints;

/// The state threaded between steps of one scenario.
#[derive(Debug, Default)]
struct ScopeWorld {
    working_dir: RefCell<String>,
    crate_root: RefCell<String>,
    in_scope: RefCell<bool>,
    attribute: RefCell<Option<LintLevelAttribute>>,
    placement: RefCell<Option<Placement>>,
    origin: RefCell<Option<NodeOrigin>>,
    reported: RefCell<Option<DeadCodeCoverage>>,
}

impl ScopeWorld {
    /// Classify the configured crate root with the three kernels.
    fn decide(&self) {
        let working_dir = self.working_dir.borrow().clone();
        let root = self.crate_root.borrow().clone();
        let classified = IntegrationTestRoot::classify(
            camino::Utf8Path::new(&working_dir),
            camino::Utf8Path::new(&root),
        );
        let in_scope = classified.is_some();
        self.in_scope.replace(in_scope);
        if !in_scope {
            self.reported.replace(None);
            return;
        }
        let suppression = self
            .attribute
            .borrow()
            .as_ref()
            .and_then(dead_code_suppression);
        let placement = self.placement.borrow().unwrap_or(Placement::HarnessLocal);
        let origin = self.origin.borrow().unwrap_or(NodeOrigin::Authored);
        let decision = should_report(suppression, placement, origin);
        self.reported
            .replace(decision.map(|found| found.suppression.coverage()));
    }
}

/// Parse an attribute text such as `allow(dead_code, reason = "x")` into the
/// lint-level attribute the adapter would extract.
///
/// # Panics
///
/// Panics when the fixture text is not a lint-level attribute of the shared
/// feature file's form; a scenario step cannot return a value to its caller.
#[expect(
    clippy::expect_used,
    reason = "fixture text comes from the shared feature file and is a lint-level attribute"
)]
fn parse_attribute(text: &str) -> LintLevelAttribute {
    let (name, rest) = text
        .split_once('(')
        .expect("a lint-level attribute has an argument list");
    let list = rest
        .strip_suffix(')')
        .expect("a lint-level attribute has a closing parenthesis");
    let level = LintLevel::from_attribute_name(name).expect("the level is a known lint level");
    let names: Vec<String> = list
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .take_while(|item| !item.starts_with("reason"))
        .map(str::to_owned)
        .collect();
    LintLevelAttribute::new(level, names)
}

#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> ScopeWorld { ScopeWorld::default() }

#[given("a crate rooted at \"{root}\" in working directory \"{working_dir}\"")]
fn given_a_crate_root(world: &ScopeWorld, root: String, working_dir: String) {
    world.crate_root.replace(root);
    world.working_dir.replace(working_dir);
}

#[when("an authored attribute \"{attribute}\" is found in a support module")]
fn when_authored_in_support(world: &ScopeWorld, attribute: String) {
    world.attribute.replace(Some(parse_attribute(&attribute)));
    world.placement.replace(Some(Placement::InSupport));
    world.origin.replace(Some(NodeOrigin::Authored));
    world.decide();
}

#[when("an authored attribute \"{attribute}\" is found dominating a support module")]
fn when_authored_dominating(world: &ScopeWorld, attribute: String) {
    world.attribute.replace(Some(parse_attribute(&attribute)));
    world.placement.replace(Some(Placement::Dominating));
    world.origin.replace(Some(NodeOrigin::Authored));
    world.decide();
}

#[when("an authored attribute \"{attribute}\" is found on harness-local code")]
fn when_authored_harness_local(world: &ScopeWorld, attribute: String) {
    world.attribute.replace(Some(parse_attribute(&attribute)));
    world.placement.replace(Some(Placement::HarnessLocal));
    world.origin.replace(Some(NodeOrigin::Authored));
    world.decide();
}

#[when("a generated attribute \"{attribute}\" is found in a support module")]
fn when_generated_in_support(world: &ScopeWorld, attribute: String) {
    world.attribute.replace(Some(parse_attribute(&attribute)));
    world.placement.replace(Some(Placement::InSupport));
    world.origin.replace(Some(NodeOrigin::Generated));
    world.decide();
}

#[then("it is reported as a suppression of \"{expected}\"")]
#[expect(
    clippy::expect_used,
    reason = "the scenario's when step must have produced a finding for this assertion to check"
)]
fn then_reported(world: &ScopeWorld, expected: String) {
    let reported = *world.reported.borrow();
    let coverage = reported.expect("expected a finding for the configured attribute");
    assert_eq!(
        coverage_name(coverage),
        expected,
        "the finding should cite the expected suppression name"
    );
}

#[then("it is not reported")]
fn then_not_reported(world: &ScopeWorld) {
    assert_eq!(
        *world.reported.borrow(),
        None,
        "the attribute should not be reported"
    );
}

/// The attribute spelling for a coverage class.
const fn coverage_name(coverage: DeadCodeCoverage) -> &'static str {
    match coverage {
        DeadCodeCoverage::DeadCode => "dead_code",
        DeadCodeCoverage::RenamedAlias => "unused_tuple_struct_fields",
        DeadCodeCoverage::UnusedGroup => "unused",
    }
}

macro_rules! declare_scenarios {
    ($(($index:literal, $name:ident)),+ $(,)?) => {
        $(
            #[scenario(
                path = "tests/features/test_support_dead_code_scope.feature",
                index = $index
            )]
            fn $name(world: ScopeWorld) {
                let _ = world;
            }
        )+
    };
}

declare_scenarios!(
    (0, scenario_reports_file_level_allow_in_support),
    (1, scenario_reports_expectation_with_reason),
    (2, scenario_reports_unused_group),
    (3, scenario_reports_dominating_harness_root_attribute),
    (4, scenario_ignores_harness_local_attribute),
    (5, scenario_ignores_warn_level),
    (6, scenario_ignores_clippy_qualified_name),
    (7, scenario_ignores_warnings_group),
    (8, scenario_ignores_generated_attribute),
    (9, scenario_ignores_unit_test_crate),
    (10, scenario_reports_root_with_parent_segments),
    (11, scenario_reports_relative_root_anchored_at_working_dir),
);
