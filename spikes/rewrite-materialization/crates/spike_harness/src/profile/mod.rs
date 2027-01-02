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

use spike_contract::{CheckerRequirement, SourceMap};

use crate::spike_error::HarnessError;

pub mod executor;
mod executor_env;
mod invocation;
mod probe;
mod rustc_program;

pub use executor::CargoExecutor;
pub use invocation::Invocation;
pub use probe::{
    CommitCheck,
    ProbeResult,
    SelectedProfile,
    ToolchainProbe,
    check_toolchain_commit,
    nll_flag_candidates,
    polonius_flags,
    probe,
    probe_with_expected,
};
pub use rustc_program::resolve_rustc;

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
    /// Why no exit status was produced, when the harness bounded the run
    /// (a spawn failure, deadline, or stream cap).
    pub failure: Option<String>,
}

/// What one formatting check produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatReport {
    /// The process's exit code, or `None` when it could not run.
    pub exit_code: Option<i32>,
    /// Standard output, with absolute paths made fixture-relative.
    pub stdout: String,
    /// Standard error, with absolute paths made fixture-relative.
    pub stderr: String,
}

/// The seam through which the profile runner reaches a compiler.
///
/// Production supplies an adapter that runs `cargo check` and `cargo fmt`;
/// a test supplies canned reports. Keeping the compiler, the source-package
/// compile, the formatting check, and the toolchain identity behind one trait
/// lets a fake exercise every pipeline stage without a real compiler.
pub trait CommandExecutor {
    /// Compile `package` under `flags` and return what the compiler said.
    ///
    /// A bounded run that cannot start, times out, or overflows a stream
    /// returns a report with no exit code and a cause, which [`classify`]
    /// turns into [`CompileOutcome::Inconclusive`].
    ///
    /// # Errors
    ///
    /// Returns a [`HarnessError`] when the package cannot be prepared for the
    /// compile, which is an infrastructure fault rather than a verdict.
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError>;

    /// Write `sources` as `package` and compile it under `flags`.
    ///
    /// # Errors
    ///
    /// Returns a [`HarnessError`] when the package cannot be written or the
    /// compiler cannot be run.
    fn compile_sources(
        &mut self,
        package: &str,
        sources: &SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError>;

    /// Run `cargo fmt --check` over `sources` written as `package`.
    ///
    /// # Errors
    ///
    /// Returns a [`HarnessError`] when the package cannot be written or the
    /// formatter cannot be run.
    fn check_formatting(
        &mut self,
        package: &str,
        sources: &SourceMap,
    ) -> Result<FormatReport, HarnessError>;

    /// Return the compiler's commit hash from `rustc -vV`, when readable.
    ///
    /// This is a read-only query: it runs the compiler binary directly with
    /// `-vV` and writes no files, creates no directories, and reads no
    /// package. It does not depend on [`CommandExecutor::prepare_probe`].
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Compiler`] when the compiler probe cannot be
    /// started or exits unsuccessfully.
    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError>;

    /// Write the packages the capability probe compiles.
    ///
    /// This is the probe's explicit package write step. Production writes the
    /// control and canary packages; a fake executor has nothing to write. The
    /// profile runners ([`crate::fixture_run::run`] and
    /// [`crate::pipeline::run_pipeline`]) call it before
    /// [`probe_with_expected`]. The probe's compile path also creates fresh
    /// target directories through [`CommandExecutor::compile`]; use
    /// [`check_toolchain_commit`] for the read-only identity query alone.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Write`] for an unwritable path.
    fn prepare_probe(&mut self) -> Result<(), HarnessError> { Ok(()) }
}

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
        let cause = report
            .failure
            .clone()
            .unwrap_or_else(|| String::from("the compiler process could not be run"));
        return CompileOutcome::Inconclusive { cause };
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

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "classification_tests.rs"]
mod classification_tests;
