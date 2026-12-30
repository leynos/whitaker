//! Run a backend many times and compare what it produced.
//!
//! ADR 0007 requires exactly 100 fresh processes per fixture: 100 is the
//! number that exposes a per-process hash seed, and *fresh* is what makes the
//! comparison meaningful, since a single process would reuse one seed.
//!
//! The distinction this module exists to preserve is between a backend that
//! *disagreed with itself* and one that *could not run*. A spawn failure, a
//! deadline, or a cap breach is [`Determinism::Inconclusive`], which fails the
//! run but must never be reported as divergence. Attaching infrastructure noise
//! to a candidate's score is exactly the failure mode ADR 0007
//! §Known risks warns about.
//!
//! The agreed outcome's bytes are returned alongside the verdict, because
//! every later pipeline stage reads the plan from them: re-running the backend
//! to obtain the plan would both cost a process and weaken the guarantee that
//! the plan compared for determinism is the plan that gets applied.

use std::collections::BTreeSet;

use camino::Utf8Path;

use crate::{
    process::{BackendName, ProcessOutcome, run_backend},
    spike_error::HarnessError,
};

/// The number of runs the determinism gate requires.
pub const EVIDENTIAL_RUNS: usize = 100;

/// What the runs showed.
#[derive(Debug)]
pub enum Determinism {
    /// Every run produced identical bytes and an identical exit status.
    Agreed {
        /// How many runs were compared.
        runs: usize,
        /// The outcome bytes every run produced.
        reference_bytes: Vec<u8>,
        /// The exit status every run reported.
        exit_status: String,
    },
    /// Two runs disagreed.
    Diverged {
        /// The run whose outcome became the reference.
        first_run: usize,
        /// The first run that differed.
        diverging_run: usize,
        /// How many distinct outcomes were seen before the comparison stopped.
        distinct_outcomes: usize,
    },
    /// A run could not be performed or could not be read.
    Inconclusive {
        /// The run that could not be performed.
        run: usize,
        /// What went wrong.
        error: HarnessError,
    },
    /// Every run agreed, but on a failure exit status.
    Failed {
        /// How many runs exited non-zero with the same bytes.
        runs: usize,
        /// The agreed exit status, which is not success.
        exit_status: String,
    },
}

impl Determinism {
    /// Return whether the gate passed.
    ///
    /// Evidential determinism requires exactly [`EVIDENTIAL_RUNS`] fresh
    /// processes: fewer runs do not establish agreement, and more runs are a
    /// different measurement rather than a stronger version of this one.
    #[must_use]
    pub const fn is_evidential(&self, runs: usize) -> bool {
        match self {
            Self::Agreed {
                runs: agreed_runs, ..
            } => *agreed_runs == runs && runs == EVIDENTIAL_RUNS,
            _ => false,
        }
    }

    /// Return whether the outcome is a backend divergence rather than an
    /// infrastructure fault.
    #[must_use]
    pub const fn is_divergence(&self) -> bool { matches!(self, Self::Diverged { .. }) }

    /// Return whether every run agreed on a failing exit status.
    #[must_use]
    pub const fn is_failure(&self) -> bool { matches!(self, Self::Failed { .. }) }

    /// Return the agreed outcome bytes, when every run agreed.
    #[must_use]
    pub fn reference_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Agreed {
                reference_bytes, ..
            } => Some(reference_bytes),
            Self::Diverged { .. } | Self::Failed { .. } | Self::Inconclusive { .. } => None,
        }
    }

    /// Return the agreed exit status, when every run agreed.
    #[must_use]
    pub fn exit_status(&self) -> Option<&str> {
        match self {
            Self::Agreed { exit_status, .. } => Some(exit_status),
            Self::Diverged { .. } | Self::Failed { .. } | Self::Inconclusive { .. } => None,
        }
    }
}

/// Run `run_once` `runs` times and compare the outcomes.
///
/// The caller supplies a closure because it must create a *fresh* outcome path
/// per run: reusing one path would let a backend that writes nothing be
/// compared against the previous run's file, which is a silent pass.
///
/// This function does not return `Err` for a diverging backend; divergence is
/// a result, not a failure of the comparison.
pub fn run_determinism<F>(runs: usize, mut run_once: F) -> Determinism
where
    F: FnMut(usize) -> Result<ProcessOutcome, HarnessError>,
{
    let mut comparison = Comparison::default();
    for run in 0..runs {
        let outcome = match run_once(run) {
            Ok(outcome) => outcome,
            // A run that could not be performed ends the comparison: further
            // runs would only add more of the same infrastructure noise.
            Err(error) => return Determinism::Inconclusive { run, error },
        };
        if !outcome.succeeded() {
            return Determinism::Failed {
                runs: run.saturating_add(1),
                exit_status: outcome.exit_status,
            };
        }
        let Some(bytes) = outcome.outcome_bytes else {
            return Determinism::Inconclusive {
                run,
                error: HarnessError::MissingOutcome {
                    backend: String::from("<unknown>"),
                },
            };
        };
        if let Some(divergence) = comparison.observe(run, bytes, outcome.exit_status) {
            return divergence;
        }
    }
    comparison.finish(runs)
}

/// Accumulates the runs' outcomes and reports the first disagreement.
#[derive(Default)]
struct Comparison {
    /// The first run's bytes and exit status, once seen.
    reference: Option<(Vec<u8>, String)>,
    /// Every distinct byte sequence seen so far.
    distinct: BTreeSet<Vec<u8>>,
}

impl Comparison {
    /// Record one run's outcome, returning a divergence if it disagrees.
    fn observe(&mut self, run: usize, bytes: Vec<u8>, exit_status: String) -> Option<Determinism> {
        self.distinct.insert(bytes.clone());
        let Some((expected_bytes, expected_status)) = &self.reference else {
            self.reference = Some((bytes, exit_status));
            return None;
        };
        if expected_bytes == &bytes && expected_status == &exit_status {
            return None;
        }
        Some(Determinism::Diverged {
            first_run: 0,
            diverging_run: run,
            distinct_outcomes: self.distinct.len(),
        })
    }

    /// Return the agreed outcome, or an empty agreement when no run happened.
    fn finish(self, runs: usize) -> Determinism {
        let Some((reference_bytes, exit_status)) = self.reference else {
            return Determinism::Agreed {
                runs: 0,
                reference_bytes: Vec::new(),
                exit_status: String::new(),
            };
        };
        Determinism::Agreed {
            runs,
            reference_bytes,
            exit_status,
        }
    }
}

/// How to run one backend many times.
///
/// Grouped as a value because the five fields travel together and a
/// five-parameter function trips `too_many_arguments`.
pub struct BackendRun<'a> {
    /// The backend's registry name, used in every diagnostic.
    pub backend: &'a str,
    /// The executable to spawn.
    pub executable: &'a Utf8Path,
    /// The arguments identifying the fixture.
    pub arguments: &'a [String],
    /// The directory each run's outcome file is written to.
    pub outcome_directory: &'a Utf8Path,
}

/// Run a backend executable `runs` times, using a fresh outcome path per run.
///
/// # Errors
///
/// Returns [`HarnessError::Write`] when the outcome directory cannot be
/// created. A run that fails is a [`Determinism::Inconclusive`] result rather
/// than an error.
pub fn run_backend_determinism(
    run: &BackendRun<'_>,
    runs: usize,
) -> Result<Determinism, HarnessError> {
    std::fs::create_dir_all(run.outcome_directory)
        .map_err(|error| HarnessError::write(run.outcome_directory, error))?;
    Ok(run_determinism(runs, |index| {
        let path = run.outcome_directory.join(format!("outcome-{index}.json"));
        // Clear any outcome left by an earlier invocation before starting the
        // child, so a backend that writes nothing cannot be scored on a stale
        // file from a different backend.
        if path.exists() {
            std::fs::remove_file(&path).map_err(|error| HarnessError::write(&path, error))?;
        }
        run_backend(
            BackendName::new(run.backend),
            run.executable,
            run.arguments,
            &path,
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(bytes: &[u8], status: &str) -> ProcessOutcome {
        ProcessOutcome {
            outcome_bytes: Some(bytes.to_vec()),
            exit_status: String::from(status),
            exit_code: Some(0),
            stderr: String::new(),
        }
    }

    #[test]
    fn identical_runs_agree_and_return_their_bytes() {
        let result = run_determinism(4, |_| Ok(outcome(b"plan", "exit status: 0")));
        assert_eq!(
            result.reference_bytes(),
            Some(&b"plan"[..]),
            "identical runs must agree and expose the plan"
        );
        assert_eq!(
            result.exit_status(),
            Some("exit status: 0"),
            "the agreed status must be exposed"
        );
    }

    #[test]
    fn a_differing_run_diverges_and_names_it() {
        let result = run_determinism(5, |run| {
            if run == 3 {
                Ok(outcome(b"other", "exit status: 0"))
            } else {
                Ok(outcome(b"plan", "exit status: 0"))
            }
        });
        assert!(
            matches!(
                result,
                Determinism::Diverged {
                    first_run: 0,
                    diverging_run: 3,
                    distinct_outcomes: 2
                }
            ),
            "the diverging run must be named, got {result:?}"
        );
        assert!(
            result.reference_bytes().is_none(),
            "a divergence exposes no plan to apply"
        );
    }

    #[test]
    fn a_differing_exit_status_diverges() {
        // Two runs that write the same plan but exit differently are not
        // interchangeable: the exit status is part of the deterministic
        // contract, so a backend cannot pass by writing the right file and
        // then failing.
        let result = run_determinism(3, |run| {
            let status = if run == 2 {
                "exit status: 1"
            } else {
                "exit status: 0"
            };
            Ok(outcome(b"plan", status))
        });
        assert!(
            result.is_divergence(),
            "a differing exit status must be a divergence, got {result:?}"
        );
    }

    #[test]
    fn a_spawn_failure_is_inconclusive_not_divergence() {
        let result = run_determinism(100, |run| {
            if run == 7 {
                Err(HarnessError::Spawn {
                    backend: String::from("double-hanging"),
                    message: String::from("resource temporarily unavailable"),
                })
            } else {
                Ok(outcome(b"plan", "exit status: 0"))
            }
        });
        assert!(
            matches!(result, Determinism::Inconclusive { run: 7, .. }),
            "a spawn failure must be inconclusive at its run, got {result:?}"
        );
        assert!(
            !result.is_divergence(),
            "an infrastructure fault must never be reported as divergence"
        );
    }

    #[test]
    fn a_non_zero_exit_is_a_failure_not_an_agreement() {
        let failed = ProcessOutcome {
            outcome_bytes: Some(b"plan".to_vec()),
            exit_status: String::from("exit status: 1"),
            exit_code: Some(1),
            stderr: String::new(),
        };
        let result = run_determinism(3, |_| Ok(failed.clone()));
        assert!(
            matches!(result, Determinism::Failed { runs: 1, .. }),
            "a failing exit status must be a failure, got {result:?}"
        );
        assert!(
            result.reference_bytes().is_none() && !result.is_evidential(100),
            "a failure exposes no plan and is never evidential"
        );
    }

    #[test]
    fn a_missing_outcome_file_is_inconclusive() {
        let result = run_determinism(3, |_| {
            Ok(ProcessOutcome {
                outcome_bytes: None,
                exit_status: String::from("exit status: 0"),
                exit_code: Some(0),
                stderr: String::new(),
            })
        });
        assert!(
            matches!(result, Determinism::Inconclusive { run: 0, .. }),
            "a backend that wrote nothing must be inconclusive, got {result:?}"
        );
    }

    /// Return an agreement claiming `runs` runs.
    fn agreed(runs: usize) -> Determinism {
        Determinism::Agreed {
            runs,
            reference_bytes: vec![1, 2, 3],
            exit_status: String::from("exit status: 0"),
        }
    }

    #[test]
    fn only_exactly_100_runs_is_evidential() {
        for (claimed, actual, expected) in [
            (3, 3, false),
            (3, EVIDENTIAL_RUNS, false),
            (EVIDENTIAL_RUNS, EVIDENTIAL_RUNS, true),
            (EVIDENTIAL_RUNS + 1, EVIDENTIAL_RUNS + 1, false),
        ] {
            assert_eq!(
                agreed(claimed).is_evidential(actual),
                expected,
                "{claimed} agreed runs evaluated as {actual} must be evidential={expected}"
            );
        }
    }

    #[test]
    fn an_agreed_comparison_records_its_run_count() {
        let result = run_determinism(2, |_| Ok(outcome(b"", "exit status: 0")));
        assert!(
            matches!(result, Determinism::Agreed { runs: 2, .. })
                && result.reference_bytes() == Some(&[][..]),
            "an empty agreement is recorded as empty rather than hidden, got {result:?}"
        );
    }
}
