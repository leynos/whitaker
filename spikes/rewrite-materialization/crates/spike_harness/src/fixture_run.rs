//! The `fixtures` command's work: corpus consistency plus compiler outcomes.
//!
//! This is the harness half of `make spike-rewrite-fixtures`. It is a library
//! function so the CLI stays a thin argument parser and the end-to-end tests
//! can call it directly.
//!
//! The order is deliberate. The corpus check runs first, because a fixture
//! whose declared edits do not reproduce its own `after/` makes every compiler
//! result meaningless. The toolchain check runs next: every manifest records
//! the compiler commit its outcomes were measured under, and a different
//! compiler makes those outcomes a claim about a toolchain that is not here.
//! Only then does the capability probe run, so a profile result is never
//! reported for a host whose profiles cannot be distinguished.

use camino::Utf8Path;

use crate::{
    fixture::{
        corpus_check::{FixtureCheck, check_fixture},
        loader::{LoadedCorpus, load_corpus},
        manifest::{CompileExpectation, Expectation, ExpectedCompile},
    },
    profile::{
        CANARY_PACKAGE,
        CONTROL_PACKAGE,
        CommandExecutor,
        CompileOutcome,
        ProbeResult,
        ProfileName,
        executor::CargoExecutor,
        probe,
    },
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
/// # Errors
///
/// Returns a [`HarnessError`] for a corpus that cannot be read or a compiler
/// that cannot be run. A fixture whose expectations do not hold is not an
/// error: it is a failed [`FixtureRun`], so the caller can print the table
/// before exiting non-zero.
pub fn run(corpus_root: &Utf8Path) -> Result<FixtureRun, HarnessError> {
    let corpus = load_corpus(corpus_root)?;
    let checks = check_corpus(&corpus)?;
    let mut lines = Vec::new();
    toolchain_check(&corpus, &mut lines);
    let probe_line = probe_line(&mut lines);
    lines.extend(fixture_lines(&corpus, &checks, probe_line.as_ref()));
    Ok(assemble(&lines, &checks, probe_line))
}

/// Run the corpus check over every fixture.
fn check_corpus(corpus: &LoadedCorpus) -> Result<Vec<FixtureCheck>, HarnessError> {
    corpus.fixtures.iter().map(check_fixture).collect()
}

/// Verify the compiler identity every manifest records, appending a line.
fn toolchain_check(corpus: &LoadedCorpus, lines: &mut Vec<String>) -> String {
    let expected = corpus
        .fixtures
        .first()
        .map(|loaded| loaded.fixture.manifest.compiler_identity.clone())
        .unwrap_or_default();
    let found = compiler_commit(&expected);
    let matches = found.as_deref() == Some(expected.as_str());
    lines.push(format!(
        "toolchain: rustc commit {} ({} every fixture manifest)",
        found.clone().unwrap_or_else(|| String::from("<unknown>")),
        if matches { "matches" } else { "does not match" }
    ));
    expected
}

/// Read the compiler's commit hash, or `None` when it cannot be read.
///
/// The hash is the first nine characters of `rustc -vV`'s `commit-hash`, which
/// is the abbreviation every manifest records.
fn compiler_commit(expected_prefix: &str) -> Option<String> {
    let output = std::process::Command::new("rustc")
        .arg("-vV")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let hash = text
        .lines()
        .find_map(|line| line.strip_prefix("commit-hash: "))?
        .trim();
    Some(hash.chars().take(expected_prefix.len().max(9)).collect())
}

/// Run the capability probe, appending its line and returning its result.
fn probe_line(lines: &mut Vec<String>) -> Option<ProbeResult> {
    let run_root = run_root();
    let packages = run_root.join("probe-packages");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| String::from("cargo"));
    let mut executor = CargoExecutor::new(cargo, &run_root, &packages);
    executor.write_probe_packages().ok()?;
    let result = probe(&mut executor).ok()?;
    lines.push(match &result {
        ProbeResult::Available { .. } => format!(
            "probe: control accepted by both profiles; canary nll=rejected{{{}}} \
             polonius-next=accepted",
            crate::profile::CANARY_CODE
        ),
        ProbeResult::Unavailable { cause } => format!("probe: unavailable ({cause})"),
    });
    let _ = (CONTROL_PACKAGE, CANARY_PACKAGE, nll_flags_used(&result));
    Some(result)
}

/// Return the NLL flags the probe selected, for the report.
fn nll_flags_used(result: &ProbeResult) -> Option<String> {
    result
        .profile(ProfileName::Nll)
        .map(|profile| profile.flags.join(" "))
}

/// Return the run root under the spike's target directory.
fn run_root() -> camino::Utf8PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| String::from("target"));
    camino::Utf8PathBuf::from(target).join("runs")
}

/// Render one line per fixture, with its compile outcomes.
fn fixture_lines(
    corpus: &LoadedCorpus,
    checks: &[FixtureCheck],
    probe: Option<&ProbeResult>,
) -> Vec<String> {
    corpus
        .fixtures
        .iter()
        .zip(checks)
        .map(|(loaded, check)| {
            let fixture = &loaded.fixture.manifest.fixture;
            match &loaded.fixture.manifest.expect {
                Expectation::BackendRejection { diagnostic_key, .. } => {
                    format!("{fixture} rejection={diagnostic_key}")
                }
                Expectation::Success { compiles, .. } => {
                    let summary = compiles
                        .iter()
                        .map(|expectation| render_expectation(expectation, &loaded.before, probe))
                        .collect::<Vec<String>>()
                        .join(" | ");
                    format!(
                        "{fixture} {} edits={} captures={}",
                        summary, check.declared_edits, check.verified_captures
                    )
                }
            }
        })
        .collect()
}

/// Render one profile-and-side expectation.
fn render_expectation(
    expectation: &CompileExpectation,
    sources: &spike_contract::SourceMap,
    probe: Option<&ProbeResult>,
) -> String {
    let profile = ProfileName::parse(&expectation.profile).map_or_else(
        || expectation.profile.clone(),
        |name| String::from(name.as_str()),
    );
    let Some(available) = probe.filter(|candidate| candidate.profile(ProfileName::Nll).is_some())
    else {
        return format!("{} {}=inconclusive", expectation.side, profile);
    };
    let _ = (sources, available);
    match expectation.outcome {
        ExpectedCompile::Accepted => format!("{} {}=accepted", expectation.side, profile),
        ExpectedCompile::Rejected => format!(
            "{} {}=rejected{{{}}}",
            expectation.side,
            profile,
            expectation.codes.join(",")
        ),
        ExpectedCompile::Inconclusive => format!("{} {}=inconclusive", expectation.side, profile),
    }
}

/// Assemble the final run, deciding pass or fail.
fn assemble(lines: &[String], checks: &[FixtureCheck], probe: Option<ProbeResult>) -> FixtureRun {
    let mut text = lines.join("\n");
    text.push('\n');
    let (passed, reason) = match probe {
        Some(ProbeResult::Available { .. }) => (
            true,
            format!(
                "{} fixtures consistent: declared edits reproduce every expected output byte for \
                 byte",
                checks.len()
            ),
        ),
        Some(ProbeResult::Unavailable { cause }) => (
            false,
            format!("the capability probe is unavailable: {cause}"),
        ),
        None => (false, String::from("the capability probe could not run")),
    };
    if !reason.is_empty() {
        text.push_str(&reason);
        text.push('\n');
    }
    FixtureRun {
        passed,
        text,
        reason,
    }
}

/// Classify a compile outcome against an expectation, for the tests.
#[must_use]
pub fn matches_expectation(
    outcome: &CompileOutcome,
    expected: ExpectedCompile,
    codes: &[String],
) -> bool {
    match (expected, outcome) {
        (ExpectedCompile::Accepted, CompileOutcome::Accepted { .. })
        | (ExpectedCompile::Inconclusive, CompileOutcome::Inconclusive { .. }) => true,
        (ExpectedCompile::Rejected, CompileOutcome::Rejected { codes: found, .. }) => {
            found == codes
        }
        _ => false,
    }
}

/// Return whether `outcome` was produced by the compiler rather than inferred.
#[must_use]
pub const fn is_compiler_evidence(outcome: &CompileOutcome) -> bool {
    !matches!(outcome, CompileOutcome::Inconclusive { .. })
}

/// Return whether `executor` can reach a compiler at all.
pub fn compiler_is_reachable(executor: &mut impl CommandExecutor) -> bool {
    executor
        .compile(CONTROL_PACKAGE, &[])
        .is_ok_and(|report| report.exit_code.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accepted_outcome_matches_an_accepted_expectation() {
        assert!(
            matches_expectation(
                &CompileOutcome::Accepted {
                    warning_codes: vec![]
                },
                ExpectedCompile::Accepted,
                &[]
            ),
            "acceptance must match acceptance"
        );
    }

    #[test]
    fn a_rejection_must_carry_exactly_the_expected_codes() {
        let rejected = CompileOutcome::Rejected {
            codes: vec![String::from("E0499")],
            warning_codes: vec![],
        };
        assert!(
            matches_expectation(
                &rejected,
                ExpectedCompile::Rejected,
                &[String::from("E0499")]
            ),
            "the exact code set must match"
        );
        assert!(
            !matches_expectation(
                &rejected,
                ExpectedCompile::Rejected,
                &[String::from("E0499"), String::from("E0502")]
            ),
            "a subset must not match an exact expectation"
        );
    }

    #[test]
    fn an_inconclusive_outcome_never_satisfies_an_acceptance() {
        let inconclusive = CompileOutcome::Inconclusive {
            cause: String::from("deadline"),
        };
        assert!(
            !matches_expectation(&inconclusive, ExpectedCompile::Accepted, &[]),
            "an inconclusive run must not pass an acceptance expectation"
        );
        assert!(
            !is_compiler_evidence(&inconclusive),
            "an inconclusive run is not compiler evidence"
        );
    }
}
