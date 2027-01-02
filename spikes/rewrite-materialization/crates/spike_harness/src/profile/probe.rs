//! Capability probing, toolchain identity, and profile selection.
//!
//! The probe is pure logic behind [`CommandExecutor`], so tests can exercise
//! both toolchain shapes and every unavailable outcome without a compiler.

use super::{CANARY_CODE, CANARY_PACKAGE, CONTROL_PACKAGE, CommandExecutor, ProfileName, classify};
use crate::spike_error::HarnessError;

/// The toolchain probe and the commit hash it reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolchainProbe {
    /// Whether both profiles are distinguishable on this host.
    pub result: ProbeResult,
    /// The full commit hash `rustc -vV` reported, when it was readable.
    pub commit: Option<String>,
}

/// Check `rustc -vV` against every manifest's commit, then probe the profiles.
///
/// This is a query path: it writes no files. The caller must have run
/// [`CommandExecutor::prepare_probe`] first so the probe packages exist before
/// the first compile; `fixture_run::run` and `pipeline::run_pipeline` do so
/// explicitly before calling this function.
///
/// A commit that does not match, or cannot be read, makes both profiles
/// `unavailable`, as decision `D5` requires: a silent toolchain fallback
/// would make every Polonius outcome a lie.
///
/// # Errors
///
/// Propagates [`CommandExecutor`]'s errors from the commit check and probe.
pub fn probe_with_expected<E: CommandExecutor>(
    executor: &mut E,
    expected: &[(String, String)],
) -> Result<ToolchainProbe, HarnessError> {
    let commit = executor.compiler_commit()?;
    let Some(found) = commit.clone() else {
        return Ok(ToolchainProbe {
            result: ProbeResult::Unavailable {
                cause: String::from("`rustc -vV` did not report a commit hash"),
            },
            commit,
        });
    };
    for (fixture, required) in expected {
        if !found.starts_with(required) {
            return Ok(ToolchainProbe {
                result: ProbeResult::Unavailable {
                    cause: format!(
                        "`rustc -vV` reports commit `{found}` but fixture `{fixture}` requires \
                         `{required}`"
                    ),
                },
                commit,
            });
        }
    }
    let result = probe(executor)?;
    Ok(ToolchainProbe { result, commit })
}

/// A profile the probe selected, with the flags that select it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedProfile {
    /// Which profile.
    pub name: ProfileName,
    /// The `-Z` flags that select it. Empty for NLL on a nightly where the
    /// default is already NLL.
    pub flags: Vec<String>,
}

/// The probe's result for both profiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProbeResult {
    /// Both profiles are distinguishable on this host.
    Available {
        /// The NLL profile and its flags.
        nll: SelectedProfile,
        /// The Polonius profile and its flags.
        polonius: SelectedProfile,
    },
    /// At least one profile could not be distinguished.
    Unavailable {
        /// Why, naming the profile that failed and the evidence.
        cause: String,
    },
}

impl ProbeResult {
    /// Return the selected profile for `name`, when the probe succeeded.
    #[must_use]
    pub const fn profile(&self, name: ProfileName) -> Option<&SelectedProfile> {
        match self {
            Self::Available { nll, polonius } => match name {
                ProfileName::Nll => Some(nll),
                ProfileName::PoloniusNext => Some(polonius),
            },
            Self::Unavailable { .. } => None,
        }
    }
}

/// The candidate NLL flag sets, in preference order.
///
/// "No flag" comes first because that is the pinned nightly's shape; a newer
/// nightly rejects nothing but simply defaults to Polonius, so `-Zpolonius=off`
/// is the fallback. Ordering matters for the report: the probe records which
/// one it chose so a toolchain bump is visible as a change in the flags rather
/// than only as a changed outcome.
#[must_use]
pub fn nll_flag_candidates() -> Vec<Vec<String>> {
    vec![Vec::new(), vec![String::from("-Zpolonius=off")]]
}

/// The Polonius flag set.
#[must_use]
pub fn polonius_flags() -> Vec<String> { vec![String::from("-Zpolonius=next")] }

/// Probe the host's compiler and select both profiles' flags.
///
/// The caller must already have run [`CommandExecutor::prepare_probe`] and
/// [`CommandExecutor::compiler_commit`]; `probe_with_expected` does the latter
/// after the caller's prepare step.
///
/// # Errors
///
/// Returns [`HarnessError::Compiler`] only when the compiler cannot be run at
/// all. A compiler that runs but distinguishes no candidate is
/// [`ProbeResult::Unavailable`], because that is a property of the toolchain
/// rather than an infrastructure fault.
pub fn probe<E: CommandExecutor>(executor: &mut E) -> Result<ProbeResult, HarnessError> {
    let control = executor.compile(CONTROL_PACKAGE, &[])?;
    if !classify(CONTROL_PACKAGE, &control).is_accepted() {
        return Ok(ProbeResult::Unavailable {
            cause: format!(
                "the control package was not accepted under the default flags: {:?}",
                classify(CONTROL_PACKAGE, &control)
            ),
        });
    }
    let Some(nll) = select_nll(executor)? else {
        return Ok(ProbeResult::Unavailable {
            cause: String::from(
                "no candidate flag set made NLL accept the control and reject the canary with \
                 E0499",
            ),
        });
    };
    let flags = polonius_flags();
    // Both packages must pass under the Polonius flags. A canary accepted
    // while the control is rejected would mean the Polonius flags fail on
    // ordinary code, so the canary's acceptance would not be evidence that
    // the Polonius profile is usable.
    let polonius_control = executor.compile(CONTROL_PACKAGE, &flags)?;
    if !classify(CONTROL_PACKAGE, &polonius_control).is_accepted() {
        return Ok(ProbeResult::Unavailable {
            cause: format!(
                "`-Zpolonius=next` did not accept the control: {:?}",
                classify(CONTROL_PACKAGE, &polonius_control)
            ),
        });
    }
    let canary = executor.compile(CANARY_PACKAGE, &flags)?;
    if !classify(CANARY_PACKAGE, &canary).is_accepted() {
        return Ok(ProbeResult::Unavailable {
            cause: format!(
                "`-Zpolonius=next` did not accept the canary: {:?}",
                classify(CANARY_PACKAGE, &canary)
            ),
        });
    }
    Ok(ProbeResult::Available {
        nll,
        polonius: SelectedProfile {
            name: ProfileName::PoloniusNext,
            flags,
        },
    })
}

/// Try each NLL flag candidate and return the first that qualifies.
fn select_nll<E: CommandExecutor>(
    executor: &mut E,
) -> Result<Option<SelectedProfile>, HarnessError> {
    for flags in nll_flag_candidates() {
        let control = executor.compile(CONTROL_PACKAGE, &flags)?;
        if !classify(CONTROL_PACKAGE, &control).is_accepted() {
            continue;
        }
        let canary = executor.compile(CANARY_PACKAGE, &flags)?;
        let outcome = classify(CANARY_PACKAGE, &canary);
        if outcome.codes() == [String::from(CANARY_CODE)] {
            return Ok(Some(SelectedProfile {
                name: ProfileName::Nll,
                flags,
            }));
        }
    }
    Ok(None)
}
