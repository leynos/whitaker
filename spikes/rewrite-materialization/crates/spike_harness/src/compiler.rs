//! Compile fixture source maps under the probed profiles.
//!
//! Both `rewrite-spike fixtures` and pipeline step 10 need the same mapping
//! from a source map and two profile flag sets to recorded
//! [`ProfileOutcome`] values. Keeping it here means the authoring-time check
//! and the pipeline cannot drift on how an outcome is rendered.

use spike_contract::SourceMap;

use crate::{
    fixture::manifest::{CompileExpectation, ExpectedCompile},
    profile::{CommandExecutor, CompileOutcome, ProbeResult, ProfileName, classify},
    report::ProfileOutcome,
    spike_error::HarnessError,
};

/// The flags that select each profile, when the probe made both available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileFlags {
    /// The NLL profile's flags.
    pub nll: Vec<String>,
    /// The Polonius profile's flags.
    pub polonius: Vec<String>,
}

impl ProfileFlags {
    /// Return both profiles' flags from a successful probe.
    #[must_use]
    pub fn from_probe(probe: &ProbeResult) -> Option<Self> {
        match probe {
            ProbeResult::Available { nll, polonius } => Some(Self {
                nll: nll.flags.clone(),
                polonius: polonius.flags.clone(),
            }),
            ProbeResult::Unavailable { .. } => None,
        }
    }

    /// Return the selected flags for `name`, in the fixed profile order.
    #[must_use]
    pub fn for_profile(&self, name: ProfileName) -> &[String] {
        match name {
            ProfileName::Nll => &self.nll,
            ProfileName::PoloniusNext => &self.polonius,
        }
    }
}

/// Return the two profiles in their report order.
#[must_use]
pub const fn profile_order() -> [ProfileName; 2] { [ProfileName::Nll, ProfileName::PoloniusNext] }

/// One source map to compile under a chosen subset of the probed profiles.
pub struct CompileRequest<'a> {
    /// The package name the compiler reports against.
    pub package: &'a str,
    /// Which fixture side this source map is, `before` or `after`.
    pub side: &'a str,
    /// The source map to compile.
    pub sources: &'a SourceMap,
    /// The flags that select each profile.
    pub flags: &'a ProfileFlags,
}

/// Compile one source map under both profiles.
///
/// A source map is compiled once per profile per invocation: the production
/// executor caches by content digest and flags, and this helper performs the
/// same classification for a fake executor.
///
/// # Errors
///
/// Returns a [`HarnessError`] when the compiler cannot be run at all.
pub fn compile_side(
    executor: &mut impl CommandExecutor,
    request: &CompileRequest<'_>,
) -> Result<Vec<ProfileOutcome>, HarnessError> {
    compile_selected(executor, request, &profile_order())
}

/// Compile one source map under only the profiles named in `selected`.
///
/// # Errors
///
/// Returns a [`HarnessError`] when the compiler cannot be run at all.
pub fn compile_selected(
    executor: &mut impl CommandExecutor,
    request: &CompileRequest<'_>,
    selected: &[ProfileName],
) -> Result<Vec<ProfileOutcome>, HarnessError> {
    let mut outcomes = Vec::with_capacity(selected.len());
    for name in selected {
        let profile_flags = request.flags.for_profile(*name);
        let report = executor.compile_sources(request.package, request.sources, profile_flags)?;
        let outcome = classify(request.package, &report);
        outcomes.push(profile_outcome(*name, request.side, &outcome));
    }
    Ok(outcomes)
}

/// Return whether `outcome` matches a manifest's expected compile outcome.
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

/// Return whether `outcome` is compiler evidence rather than inconclusive.
#[must_use]
pub const fn is_compiler_evidence(outcome: &CompileOutcome) -> bool {
    !matches!(outcome, CompileOutcome::Inconclusive { .. })
}

/// Convert a recorded outcome back into a classified outcome.
#[must_use]
pub fn from_recorded(outcome: &ProfileOutcome) -> CompileOutcome {
    match outcome.outcome.as_str() {
        "accepted" => CompileOutcome::Accepted {
            warning_codes: outcome.warning_codes.clone(),
        },
        "rejected" => CompileOutcome::Rejected {
            codes: outcome.codes.clone(),
            warning_codes: outcome.warning_codes.clone(),
        },
        _ => CompileOutcome::Inconclusive {
            cause: outcome.cause.clone(),
        },
    }
}

/// Render a recorded outcome as a short diagnostic word.
#[must_use]
pub fn render_outcome(outcome: &ProfileOutcome) -> String {
    match outcome.outcome.as_str() {
        "rejected" => format!("rejected{{{}}}", outcome.codes.join(",")),
        other => String::from(other),
    }
}

/// Return the first manifest expectation the recorded outcomes do not meet.
#[must_use]
pub fn first_expectation_failure(
    compiles: &[CompileExpectation],
    recorded: &[ProfileOutcome],
) -> Option<String> {
    for expectation in compiles {
        let Some(outcome) = recorded.iter().find(|outcome| {
            outcome.side == expectation.side && outcome.profile == expectation.profile
        }) else {
            return Some(format!(
                "no recorded outcome for {} {}",
                expectation.side, expectation.profile
            ));
        };
        let compile = from_recorded(outcome);
        if !is_compiler_evidence(&compile) {
            return Some(format!(
                "{} {} is inconclusive",
                expectation.side, expectation.profile
            ));
        }
        if !matches_expectation(&compile, expectation.outcome, &expectation.codes) {
            return Some(format!(
                "{} {} expected {}, found {}",
                expectation.side,
                expectation.profile,
                render_expected(expectation.outcome, &expectation.codes),
                render_outcome(outcome)
            ));
        }
    }
    None
}

/// Return the first warning code a candidate adds over its baseline.
#[must_use]
pub fn first_new_warning(
    baseline: &[ProfileOutcome],
    candidate: &[ProfileOutcome],
) -> Option<String> {
    for name in profile_order() {
        let before = baseline
            .iter()
            .find(|outcome| outcome.profile == name.as_str())
            .map_or(&[][..], |outcome| outcome.warning_codes.as_slice());
        let after = candidate
            .iter()
            .find(|outcome| outcome.profile == name.as_str())
            .map_or(&[][..], |outcome| outcome.warning_codes.as_slice());
        for warning in after {
            if !before.contains(warning) {
                return Some(format!(
                    "profile `{}` adds warning `{warning}` in `after/`",
                    name.as_str()
                ));
            }
        }
    }
    None
}

/// Render an expected compile outcome for a diagnostic.
#[must_use]
pub fn render_expected(expected: ExpectedCompile, codes: &[String]) -> String {
    match expected {
        ExpectedCompile::Accepted => String::from("accepted"),
        ExpectedCompile::Rejected => format!("rejected{{{}}}", codes.join(",")),
        ExpectedCompile::Inconclusive => String::from("inconclusive"),
    }
}

/// Render one classified outcome as a report entry.
#[must_use]
pub fn profile_outcome(name: ProfileName, side: &str, outcome: &CompileOutcome) -> ProfileOutcome {
    match outcome {
        CompileOutcome::Accepted { warning_codes } => ProfileOutcome {
            profile: String::from(name.as_str()),
            side: String::from(side),
            outcome: String::from("accepted"),
            codes: Vec::new(),
            warning_codes: warning_codes.clone(),
            cause: String::new(),
        },
        CompileOutcome::Rejected {
            codes,
            warning_codes,
        } => ProfileOutcome {
            profile: String::from(name.as_str()),
            side: String::from(side),
            outcome: String::from("rejected"),
            codes: codes.clone(),
            warning_codes: warning_codes.clone(),
            cause: String::new(),
        },
        CompileOutcome::Inconclusive { cause } => ProfileOutcome {
            profile: String::from(name.as_str()),
            side: String::from(side),
            outcome: String::from("inconclusive"),
            codes: Vec::new(),
            warning_codes: Vec::new(),
            cause: cause.clone(),
        },
    }
}

#[cfg(test)]
#[path = "compiler_tests.rs"]
mod tests;
