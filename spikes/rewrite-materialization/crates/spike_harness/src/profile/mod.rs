//! Compiler profile selection and outcome classification.
//!
//! Two profiles are compared: ordinary non-lexical lifetimes (NLL) and
//! `-Zpolonius=next`. The flag that selects NLL is *probed*, not hard-coded,
//! because it moved: on the pinned nightly the default borrow checker is NLL
//! and `-Zpolonius=off` is rejected outright, while newer nightlies default to
//! Polonius and need `-Zpolonius=off` to recover NLL (ADR 0007 §Capability
//! probing; see `D5` in the plan's decision log).
//!
//! A control package and a canary decide the flag. The control must be
//! accepted by every candidate flag set, which stops a canary rejected for an
//! unrelated reason — a leaked `-D warnings`, a broken wrapper — from
//! selecting the wrong flag. The canary is a minimal conditional reborrow: NLL
//! must reject it with exactly `E0499` and Polonius must accept it, which is
//! also the proof that the two profiles really differ on this host.
//!
//! Everything here is pure. The compiler is reached through the
//! [`CommandExecutor`] seam, so this module's logic is testable without one.

use spike_contract::CheckerRequirement;

use crate::spike_error::HarnessError;

pub mod executor;

pub use executor::CargoExecutor;

/// The control package's name.
pub const CONTROL_PACKAGE: &str = "spike_control";

/// The canary package's name.
pub const CANARY_PACKAGE: &str = "spike_canary";

/// The error code NLL must report for the canary.
pub const CANARY_CODE: &str = "E0499";

/// One borrow-checker profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileName {
    /// Ordinary non-lexical lifetimes.
    Nll,
    /// Polonius Alpha, selected with `-Zpolonius=next`.
    PoloniusNext,
}

impl ProfileName {
    /// Return the wire name RFC 0007 uses.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nll => "nll",
            Self::PoloniusNext => "polonius-next",
        }
    }

    /// Parse a wire name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "nll" => Some(Self::Nll),
            "polonius-next" => Some(Self::PoloniusNext),
            _ => None,
        }
    }

    /// Return the profile a recipe's checker requirement asks for.
    #[must_use]
    pub const fn for_requirement(requirement: CheckerRequirement) -> Self {
        match requirement {
            CheckerRequirement::Nll => Self::Nll,
            CheckerRequirement::PoloniusNext => Self::PoloniusNext,
        }
    }
}

/// What a compile did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileOutcome {
    /// The package compiled.
    Accepted {
        /// The warning codes, sorted and de-duplicated.
        warning_codes: Vec<String>,
    },
    /// The package failed with exactly these error codes.
    Rejected {
        /// The error codes, sorted and de-duplicated.
        codes: Vec<String>,
        /// The warning codes, sorted and de-duplicated.
        warning_codes: Vec<String>,
    },
    /// The compile could not be classified.
    Inconclusive {
        /// Why, in a form that names an infrastructure fault rather than a
        /// compiler verdict.
        cause: String,
    },
}

impl CompileOutcome {
    /// Return whether the package was accepted.
    #[must_use]
    pub const fn is_accepted(&self) -> bool { matches!(self, Self::Accepted { .. }) }

    /// Return the error codes, which are empty unless the package was rejected.
    #[must_use]
    pub fn codes(&self) -> &[String] {
        match self {
            Self::Rejected { codes, .. } => codes,
            Self::Accepted { .. } | Self::Inconclusive { .. } => &[],
        }
    }

    /// Return the warning codes, which are empty for an inconclusive run.
    #[must_use]
    pub fn warning_codes(&self) -> &[String] {
        match self {
            Self::Accepted { warning_codes } | Self::Rejected { warning_codes, .. } => {
                warning_codes
            }
            Self::Inconclusive { .. } => &[],
        }
    }
}

/// One Cargo message the executor extracted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CargoMessage {
    /// A `compiler-artifact` message, which proves the crate was built.
    Artefact {
        /// The package name.
        package: String,
    },
    /// A `compiler-message` carrying a diagnostic code and level.
    Diagnostic {
        /// The diagnostic's code, when it has one.
        code: Option<String>,
        /// `error`, `warning`, and so on.
        level: String,
    },
    /// A `build-finished` message.
    BuildFinished {
        /// Whether Cargo reported success.
        success: bool,
    },
}

/// A canned compiler run, for tests and for the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileReport {
    /// The messages the compiler emitted, in order.
    pub messages: Vec<CargoMessage>,
    /// The exit status, or `None` when the process could not be run.
    pub exit_code: Option<i32>,
}

/// The seam through which the profile runner reaches a compiler.
///
/// Production supplies an adapter that runs `cargo check`; a test supplies
/// canned reports. The trait is deliberately tiny: one method, one package,
/// one flag set.
pub trait CommandExecutor {
    /// Compile `package` under `flags` and return what the compiler said.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Compiler`] when the compiler cannot be run at
    /// all, which is an infrastructure fault rather than a verdict.
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError>;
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

/// Classify a compile report into an outcome.
///
/// Acceptance requires a successful exit and a successful `build-finished`.
/// `cargo check` emits no `compiler-artifact`, so the finish message is the
/// witness that the crate was type-checked. A run whose exit code is absent
/// could not be performed and is [`CompileOutcome::Inconclusive`], never a
/// rejection.
#[must_use]
pub fn classify(package: &str, report: &CompileReport) -> CompileOutcome {
    let Some(exit_code) = report.exit_code else {
        return CompileOutcome::Inconclusive {
            cause: String::from("the compiler process could not be run"),
        };
    };
    let warning_codes = codes_at(report, "warning");
    let error_codes = codes_at(report, "error");
    // `cargo check` emits no `compiler-artifact` message at all: it only
    // type-checks, so no crate is built. The witness that the crate was
    // actually compiled is therefore the exit status together with a
    // successful `build-finished`; the package name is kept for the report.
    let finished_successfully = report
        .messages
        .iter()
        .any(|message| matches!(message, CargoMessage::BuildFinished { success: true }));
    let mentions_package = report.messages.iter().any(
        |message| matches!(message, CargoMessage::Artefact { package: name } if name == package),
    );
    if exit_code == 0 && finished_successfully {
        let _ = (package, mentions_package);
        return CompileOutcome::Accepted { warning_codes };
    }
    if exit_code == 0 {
        return CompileOutcome::Inconclusive {
            cause: format!(
                "the compiler exited zero without a successful build-finished for `{package}`"
            ),
        };
    }
    if error_codes.is_empty() {
        return CompileOutcome::Inconclusive {
            cause: format!("the compiler exited {exit_code} without reporting an error code"),
        };
    }
    CompileOutcome::Rejected {
        codes: error_codes,
        warning_codes,
    }
}

/// Return the diagnostic codes at `level`, sorted and de-duplicated.
fn codes_at(report: &CompileReport, level: &str) -> Vec<String> {
    let mut codes: Vec<String> = report
        .messages
        .iter()
        .filter_map(|message| match message {
            CargoMessage::Diagnostic {
                code: Some(code),
                level: message_level,
            } if message_level == level => Some(code.clone()),
            _ => None,
        })
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

/// Probe the host's compiler and select both profiles' flags.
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

#[cfg(test)]
mod tests;
