//! Per-fixture rows for the `fixtures` command.
//!
//! Each success fixture is compiled on both sides under both profiles selected
//! by the probe, then compared with its manifest expectations and checked for
//! new warning codes. This module owns the rendering and comparison so
//! `mod.rs` stays an orchestration file.

use crate::{
    compiler::{
        CompileRequest,
        ProfileFlags,
        compile_side,
        first_expectation_failure,
        first_new_warning,
        profile_order,
    },
    fixture::{
        loader::{LoadedFixtureTree, Side},
        manifest::CompileExpectation,
    },
    profile::CommandExecutor,
    report::ProfileOutcome,
    spike_error::HarnessError,
};

/// Shared inputs and accumulators for rendering one fixture row.
pub(super) struct RowContext<'a, E: CommandExecutor> {
    /// The fixture-name column width.
    pub(super) width: usize,
    /// The probe's selected flags, when both profiles are available.
    pub(super) flags: Option<&'a ProfileFlags>,
    /// The compiler seam.
    pub(super) executor: &'a mut E,
    /// Expectation failures accumulated across fixtures.
    pub(super) failures: &'a mut Vec<String>,
}

/// What one fixture row recorded.
pub(super) struct FixtureRow {
    /// The line to print.
    pub(super) line: String,
}

/// Render a success fixture's row, compiling both sides under both profiles.
pub(super) fn success_row<E: CommandExecutor>(
    loaded: &LoadedFixtureTree,
    compiles: &[CompileExpectation],
    context: &mut RowContext<'_, E>,
) -> Result<FixtureRow, HarnessError> {
    let fixture = &loaded.fixture.manifest.fixture;
    let width = context.width;
    let Some(flags) = context.flags else {
        return Ok(FixtureRow {
            line: inconclusive_row(fixture, width),
        });
    };
    let before = compile_side(
        context.executor,
        &CompileRequest {
            package: &package_name(fixture, Side::Before),
            side: Side::Before.directory(),
            sources: &loaded.before,
            flags,
        },
    )?;
    let after_sources = loaded.after.as_ref().unwrap_or(&loaded.before);
    let after = compile_side(
        context.executor,
        &CompileRequest {
            package: &package_name(fixture, Side::After),
            side: Side::After.directory(),
            sources: after_sources,
            flags,
        },
    )?;
    let sides = RecordedSides {
        before: &before,
        after: &after,
    };
    record_failures(fixture, compiles, &sides, context.failures);
    Ok(FixtureRow {
        line: format!("{fixture:<width$} {}", render_sides(&before, &after)),
    })
}

/// The two sides' recorded profile outcomes.
struct RecordedSides<'a> {
    /// The baseline's recorded outcomes.
    before: &'a [ProfileOutcome],
    /// The rewritten candidate's recorded outcomes.
    after: &'a [ProfileOutcome],
}

/// Append any expectation or warning failure for one fixture.
fn record_failures(
    fixture: &str,
    compiles: &[CompileExpectation],
    sides: &RecordedSides<'_>,
    failures: &mut Vec<String>,
) {
    let mut recorded = sides.before.to_vec();
    recorded.extend(sides.after.iter().cloned());
    if let Some(detail) = first_expectation_failure(compiles, &recorded) {
        failures.push(format!("fixture `{fixture}` {detail}"));
    }
    if let Some(detail) = first_new_warning(sides.before, sides.after) {
        failures.push(format!("fixture `{fixture}` {detail}"));
    }
}

/// Return the package name for one fixture side.
fn package_name(fixture: &str, side: Side) -> String { format!("{fixture}-{}", side.directory()) }

/// Render a row when the capability probe is unavailable.
fn inconclusive_row(fixture: &str, width: usize) -> String {
    let side = String::from("nll=inconclusive polonius-next=inconclusive");
    format!("{fixture:<width$} before {side} | after {side}")
}

/// Render both sides' outcomes in the table's fixed order.
fn render_sides(before: &[ProfileOutcome], after: &[ProfileOutcome]) -> String {
    format!(
        "before {} | after {}",
        render_profile_list(before),
        render_profile_list(after)
    )
}

/// Render one side's profile outcomes as `nll=... polonius-next=...`.
fn render_profile_list(outcomes: &[ProfileOutcome]) -> String {
    profile_order()
        .iter()
        .map(|name| {
            let rendered = outcomes
                .iter()
                .find(|outcome| outcome.profile == name.as_str())
                .map_or_else(|| String::from("inconclusive"), render_outcome);
            format!("{}={rendered}", name.as_str())
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Render one recorded outcome.
fn render_outcome(outcome: &ProfileOutcome) -> String { crate::compiler::render_outcome(outcome) }
