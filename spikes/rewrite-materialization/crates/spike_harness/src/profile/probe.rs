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

/// The result of the read-only compiler identity query.
///
/// [`check_toolchain_commit`] produces this without compiling anything. The
/// commit is `None` when `rustc -vV` reported no commit hash; `mismatch` names
/// the first fixture whose required commit the compiler does not satisfy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitCheck {
    /// The full commit hash `rustc -vV` reported, when it was readable.
    pub found: String,
    /// Why the compiler cannot serve the fixtures, when its commit disagrees.
    pub mismatch: Option<String>,
}

/// Run the read-only identity query and check the commit against the fixtures.
///
/// This is a query path: it runs `rustc -vV` through
/// [`CommandExecutor::compiler_commit`] and writes no files, creates no
/// directories, and reads no package. It does not require
/// [`CommandExecutor::prepare_probe`]. Returns `Ok(None)` when the compiler
/// reported no commit hash, a [`CommitCheck`] whose `mismatch` explains the
/// first disagreeing fixture, or a matching [`CommitCheck`].
///
/// # Errors
///
/// Propagates [`CommandExecutor::compiler_commit`]'s errors.
pub fn check_toolchain_commit<E: CommandExecutor>(
    executor: &mut E,
    expected: &[(String, String)],
) -> Result<Option<CommitCheck>, HarnessError> {
    let Some(found) = executor.compiler_commit()? else {
        return Ok(None);
    };
    let mismatch = expected
        .iter()
        .find(|(_, required)| !found.starts_with(required.as_str()))
        .map(|(fixture, required)| {
            format!(
                "`rustc -vV` reports commit `{found}` but fixture `{fixture}` requires \
                 `{required}`"
            )
        });
    Ok(Some(CommitCheck { found, mismatch }))
}

/// Check `rustc -vV` against every manifest's commit, then probe the profiles.
///
/// This path is not read-only. The commit check itself is a query: it runs
/// `rustc -vV` and writes nothing. When every fixture's commit matches, the
/// profile probe compiles the control and canary packages through
/// [`CommandExecutor::compile`], so the caller must have run
/// [`CommandExecutor::prepare_probe`] to write those packages. The production
/// executor also creates a fresh target directory for each compile and removes
/// a stale one; the fake executors in tests compile in memory. Use
/// [`check_toolchain_commit`] alone when only the read-only identity query is
/// wanted.
///
/// A commit that does not match, or cannot be read, makes both profiles
/// `unavailable`, as decision `D5` requires: a silent toolchain fallback
/// would make every Polonius outcome a lie.
///
/// # Errors
///
/// Propagates [`CommandExecutor`]'s errors from the commit check and the
/// profile probe's compiles.
pub fn probe_with_expected<E: CommandExecutor>(
    executor: &mut E,
    expected: &[(String, String)],
) -> Result<ToolchainProbe, HarnessError> {
    let Some(commit) = check_toolchain_commit(executor, expected)? else {
        return Ok(ToolchainProbe {
            result: ProbeResult::Unavailable {
                cause: String::from("`rustc -vV` did not report a commit hash"),
            },
            commit: None,
        });
    };
    if let Some(cause) = commit.mismatch {
        return Ok(ToolchainProbe {
            result: ProbeResult::Unavailable { cause },
            commit: Some(commit.found),
        });
    }
    let result = probe(executor)?;
    Ok(ToolchainProbe {
        result,
        commit: Some(commit.found),
    })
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
/// This is not a query path: it compiles the control and canary packages
/// through [`CommandExecutor::compile`]. The caller must already have run
/// [`CommandExecutor::prepare_probe`] to write those packages; the production
/// executor also creates a fresh target directory per compile and removes a
/// stale one.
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
