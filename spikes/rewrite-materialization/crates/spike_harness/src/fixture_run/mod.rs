//! The `fixtures` command's work: corpus consistency plus compiler outcomes.
//!
//! This is the harness half of `make spike-rewrite-fixtures`. It is a library
//! function so the CLI stays a thin composition root and the tests can drive
//! it through a fake [`CommandExecutor`].
//!
//! The order is deliberate. The corpus check runs first, because a fixture
//! whose declared edits do not reproduce its own `after/` makes every compiler
//! result meaningless. The toolchain check runs next: every manifest records
//! the compiler commit its outcomes were measured under, and a different
//! compiler makes those outcomes a claim about a toolchain that is not here.
//! Only then does the capability probe run, so a profile result is never
//! reported for a host whose profiles cannot be distinguished. The fixtures
//! are compiled last, after the probe has selected both profiles' flags.

use camino::Utf8Path;

mod runner;

use runner::{FixtureRow, RowContext, success_row};

use crate::{
    compiler::ProfileFlags,
    fixture::{
        corpus_check::check_fixture,
        loader::{LoadedCorpus, LoadedFixtureTree, load_corpus},
        manifest::Expectation,
    },
    profile::{CANARY_CODE, CommandExecutor, ProbeResult, ToolchainProbe, probe_with_expected},
    spike_error::HarnessError,
};

/// What the `fixtures` command found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureRun {
    /// Whether every expectation held.
    pub passed: bool,
    /// The rendered table, ready to print.
    pub text: String,
    /// Why the run failed, when it did.
    pub reason: String,
}

/// Run the corpus check and the compiler checks over `corpus_root`.
///
/// `executor` is the compiler seam; production supplies a
/// [`crate::profile::CargoExecutor`] built from the CLI composition root, and
/// tests supply a fake.
///
/// # Errors
///
/// Returns a [`HarnessError`] for a corpus that cannot be read or a compiler
/// that cannot be run. A fixture whose expectations do not hold is not an
/// error: it is a failed [`FixtureRun`], so the caller can print the table
/// before exiting non-zero.
pub fn run<E: CommandExecutor>(
    corpus_root: &Utf8Path,
    executor: &mut E,
) -> Result<FixtureRun, HarnessError> {
    let corpus = load_corpus(corpus_root)?;
    let fixture_count = check_corpus(&corpus)?;
    let expected = expected_identities(&corpus);
    // The probe packages are written before the read-only identity query and
    // the first compile, so the package write step is explicit at this
    // boundary; the probe then compiles the packages, creating target
    // directories under the executor's run root.
    executor.prepare_probe()?;
    let toolchain = probe_with_expected(executor, &expected)?;
    let mut lines = vec![
        toolchain_line(&toolchain, &expected),
        probe_line(&toolchain.result),
    ];
    let flags = ProfileFlags::from_probe(&toolchain.result);
    let mut failures = Vec::new();
    let rows = fixture_rows(&corpus, flags.as_ref(), executor, &mut failures)?;
    lines.extend(rows.into_iter().map(|row| row.line));
    if let ProbeResult::Unavailable { cause } = &toolchain.result {
        failures.insert(0, format!("the capability probe is unavailable: {cause}"));
    }
    Ok(assemble(&lines, fixture_count, &failures))
}

/// Run the corpus check over every fixture, returning how many it checked.
fn check_corpus(corpus: &LoadedCorpus) -> Result<usize, HarnessError> {
    for loaded in &corpus.fixtures {
        check_fixture(loaded)?;
    }
    Ok(corpus.fixtures.len())
}

/// Return every fixture's identifier and required compiler commit.
fn expected_identities(corpus: &LoadedCorpus) -> Vec<(String, String)> {
    corpus
        .fixtures
        .iter()
        .map(|loaded| {
            (
                loaded.fixture.manifest.fixture.clone(),
                loaded.fixture.manifest.compiler_identity.clone(),
            )
        })
        .collect()
}

/// Return whether `toolchain`'s commit matches every fixture manifest.
fn commit_matches(toolchain: &ToolchainProbe, expected: &[(String, String)]) -> bool {
    toolchain.commit.as_deref().is_some_and(|found| {
        expected
            .iter()
            .all(|(_, required)| found.starts_with(required))
    })
}

/// Render the toolchain line, with the nine-character abbreviation the
/// manifests record.
fn toolchain_line(toolchain: &ToolchainProbe, expected: &[(String, String)]) -> String {
    let short: String = toolchain.commit.as_deref().map_or_else(
        || String::from("<unknown>"),
        |hash| hash.chars().take(9).collect(),
    );
    let matches = commit_matches(toolchain, expected);
    format!(
        "toolchain: rustc commit {short} ({} every fixture manifest)",
        if matches { "matches" } else { "does not match" }
    )
}

/// Render the capability probe's line.
fn probe_line(result: &ProbeResult) -> String {
    match result {
        ProbeResult::Available { .. } => format!(
            "probe: control accepted by both profiles; canary nll=rejected{{{CANARY_CODE}}} \
             polonius-next=accepted"
        ),
        ProbeResult::Unavailable { cause } => format!("probe: unavailable ({cause})"),
    }
}

/// Render every fixture row and record any expectation failure.
fn fixture_rows<E: CommandExecutor>(
    corpus: &LoadedCorpus,
    flags: Option<&ProfileFlags>,
    executor: &mut E,
    failures: &mut Vec<String>,
) -> Result<Vec<FixtureRow>, HarnessError> {
    let width = fixture_name_width(corpus);
    let mut context = RowContext {
        width,
        flags,
        executor,
        failures,
    };
    corpus
        .fixtures
        .iter()
        .map(|loaded| fixture_row(loaded, &mut context))
        .collect()
}

/// Return the fixture-name column width: the longest identifier plus one,
/// which leaves one column of separation before the row's payload.
fn fixture_name_width(corpus: &LoadedCorpus) -> usize {
    corpus
        .fixtures
        .iter()
        .map(|loaded| loaded.fixture.manifest.fixture.len())
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// Render one fixture row.
fn fixture_row<E: CommandExecutor>(
    loaded: &LoadedFixtureTree,
    context: &mut RowContext<'_, E>,
) -> Result<FixtureRow, HarnessError> {
    let fixture = &loaded.fixture.manifest.fixture;
    let width = context.width;
    match &loaded.fixture.manifest.expect {
        Expectation::BackendRejection { diagnostic_key, .. } => Ok(FixtureRow {
            line: format!("{fixture:<width$} rejection={diagnostic_key}"),
        }),
        Expectation::Success { compiles, .. } => success_row(loaded, compiles, context),
    }
}

/// Assemble the final run, deciding pass or fail.
fn assemble(lines: &[String], fixtures: usize, failures: &[String]) -> FixtureRun {
    let mut text = lines.join("\n");
    text.push('\n');
    let (passed, reason) = if failures.is_empty() {
        (
            true,
            format!(
                "{fixtures} fixtures consistent: declared edits reproduce every expected output \
                 byte for byte; no new warnings"
            ),
        )
    } else {
        (false, failures.join("; "))
    };
    text.push_str(&reason);
    text.push('\n');
    FixtureRun {
        passed,
        text,
        reason,
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
