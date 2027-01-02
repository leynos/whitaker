//! Harness failures.
//!
//! Every variant is a *harness* fault, not a backend verdict: a fixture that
//! is internally inconsistent, a process that never produced an outcome, an
//! environment that cannot run the compiler. ADR 0007 requires those to be
//! reported as inconclusive rather than scored against a backend, so they are
//! a distinct type from [`spike_contract::SpikeError`] on purpose — nothing
//! here can be mistaken for a backend's typed rejection.

use camino::Utf8PathBuf;
use spike_contract::path::WorkspaceRelativePath;

/// A harness failure.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HarnessError {
    /// A fixture file or directory could not be read.
    #[error("cannot read `{path}`: {source}")]
    Read {
        /// The path that could not be read.
        path: Utf8PathBuf,
        /// The underlying I/O error.
        source: std::io::Error,
    },
    /// A fixture file or directory could not be written.
    #[error("cannot write `{path}`: {source}")]
    Write {
        /// The path that could not be written.
        path: Utf8PathBuf,
        /// The underlying I/O error.
        source: std::io::Error,
    },
    /// A manifest could not be parsed.
    #[error("cannot parse the manifest `{path}`: {message}")]
    Manifest {
        /// The manifest's path.
        path: Utf8PathBuf,
        /// The parser's message, without the path it already names.
        message: String,
    },
    /// A manifest used a construct the loader refuses, such as a multi-line
    /// string.
    #[error("the manifest `{path}` uses a refused construct: {detail}")]
    ManifestConstruct {
        /// The manifest's path.
        path: Utf8PathBuf,
        /// Which construct, and why it is refused.
        detail: String,
    },
    /// A fixture's manifest and its files disagree.
    #[error("fixture `{fixture}` is inconsistent: {detail}")]
    Inconsistent {
        /// The fixture's identifier.
        fixture: String,
        /// What disagreed, with offsets and the bytes actually found.
        detail: String,
    },
    /// A declared range did not hold the text the manifest recorded.
    #[error(
        "fixture `{fixture}`: `{path}` declares {expected} bytes at {start}..{end}, found {found}"
    )]
    RangeTextMismatch {
        /// The fixture's identifier.
        fixture: String,
        /// The file the range is in.
        path: WorkspaceRelativePath,
        /// The declared start offset.
        start: usize,
        /// The declared end offset.
        end: usize,
        /// The text the manifest recorded.
        expected: String,
        /// The text actually found, with non-printable bytes escaped.
        found: String,
    },
    /// A backend process could not be started.
    #[error("cannot start the backend `{backend}`: {message}")]
    Spawn {
        /// The backend's registry name.
        backend: String,
        /// The operating system's message.
        message: String,
    },
    /// A backend process exceeded its deadline.
    #[error("the backend `{backend}` did not finish within {seconds} seconds")]
    Deadline {
        /// The backend's registry name.
        backend: String,
        /// The deadline that expired.
        seconds: u64,
    },
    /// A backend process wrote more than a stream or file cap allows.
    #[error("the backend `{backend}` exceeded the {cap}-byte cap on {stream}")]
    CapExceeded {
        /// The backend's registry name.
        backend: String,
        /// Which stream or file.
        stream: &'static str,
        /// The cap, in bytes.
        cap: usize,
    },
    /// A failed process could not be fully cleaned up.
    #[error("the backend `{backend}` could not be cleaned up: {message}")]
    Cleanup {
        /// The backend's registry name.
        backend: String,
        /// The original failure followed by the cleanup diagnostic.
        message: String,
    },
    /// A backend process exited abnormally.
    #[error("the backend `{backend}` exited abnormally: {detail}")]
    AbnormalExit {
        /// The backend's registry name.
        backend: String,
        /// How it exited.
        detail: String,
    },
    /// A backend process exited zero but wrote no outcome file.
    #[error("the backend `{backend}` exited zero but wrote no outcome")]
    MissingOutcome {
        /// The backend's registry name.
        backend: String,
    },
    /// The outcome file held bytes that are not a valid outcome.
    #[error("the backend `{backend}` wrote an unreadable outcome: {message}")]
    MalformedOutcome {
        /// The backend's registry name.
        backend: String,
        /// The parser's message.
        message: String,
    },
    /// The outcome schema version is not one this harness understands.
    #[error("the backend `{backend}` wrote outcome schema {found}, expected {expected}")]
    OutcomeVersion {
        /// The backend's registry name.
        backend: String,
        /// The version it wrote.
        found: u16,
        /// The version this harness writes and reads.
        expected: u16,
    },
    /// The compiler is not the one the fixtures were authored against.
    #[error("the toolchain reports commit `{found}` but the fixtures require `{expected}`")]
    ToolchainMismatch {
        /// The commit the compiler reported.
        found: String,
        /// The commit the fixtures require.
        expected: String,
    },
    /// A compiler run could not be performed.
    #[error("cannot run the compiler: {message}")]
    Compiler {
        /// The operating system's message.
        message: String,
    },
    /// No usable `rustc` executable could be resolved from the search path.
    #[error("cannot resolve `rustc`: {message}")]
    CompilerResolution {
        /// What the resolver inspected and why no candidate was usable.
        message: String,
    },
    /// A compiler run produced no evidence that the crate was built.
    #[error("the compiler reported success for `{package}` but built no library")]
    NoArtefact {
        /// The package that was compiled.
        package: String,
    },
}

impl HarnessError {
    /// Return a stable key for this failure, for the report.
    ///
    /// Harness failures are recorded but never scored against a backend, so
    /// the key exists to make a log greppable rather than to compare bytes.
    #[must_use]
    pub const fn diagnostic_key(&self) -> &'static str {
        match self {
            Self::Read { .. } => "spike.harness.read",
            Self::Write { .. } => "spike.harness.write",
            Self::Manifest { .. } => "spike.harness.manifest.parse",
            Self::ManifestConstruct { .. } => "spike.harness.manifest.construct",
            Self::Inconsistent { .. } => "spike.harness.fixture.inconsistent",
            Self::RangeTextMismatch { .. } => "spike.harness.fixture.range_text",
            Self::Spawn { .. } => "spike.harness.process.spawn",
            Self::Deadline { .. } => "spike.harness.process.deadline",
            Self::CapExceeded { .. } => "spike.harness.process.cap",
            Self::Cleanup { .. } => "spike.harness.process.cleanup",
            Self::AbnormalExit { .. } => "spike.harness.process.abnormal_exit",
            Self::MissingOutcome { .. } => "spike.harness.process.missing_outcome",
            Self::MalformedOutcome { .. } => "spike.harness.outcome.malformed",
            Self::OutcomeVersion { .. } => "spike.harness.outcome.version",
            Self::ToolchainMismatch { .. } => "spike.harness.toolchain.mismatch",
            Self::Compiler { .. } => "spike.harness.compiler.run",
            Self::CompilerResolution { .. } => "spike.harness.compiler.resolve",
            Self::NoArtefact { .. } => "spike.harness.compiler.no_artefact",
        }
    }

    /// Wrap an I/O error while reading `path`.
    #[must_use]
    pub fn read(path: impl Into<Utf8PathBuf>, source: std::io::Error) -> Self {
        Self::Read {
            path: path.into(),
            source,
        }
    }

    /// Wrap an I/O error while writing `path`.
    #[must_use]
    pub fn write(path: impl Into<Utf8PathBuf>, source: std::io::Error) -> Self {
        Self::Write {
            path: path.into(),
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Return the file, manifest, fixture, and rejection errors.
    fn input_errors() -> Vec<HarnessError> {
        let path = Utf8PathBuf::from("fixtures/x/manifest.toml");
        let io = || std::io::Error::other("synthetic");
        vec![
            HarnessError::read(path.clone(), io()),
            HarnessError::write(path.clone(), io()),
            HarnessError::Manifest {
                path: path.clone(),
                message: String::from("bad"),
            },
            HarnessError::ManifestConstruct {
                path,
                detail: String::from("a multi-line string"),
            },
            HarnessError::Inconsistent {
                fixture: String::from("own001"),
                detail: String::from("digest"),
            },
            HarnessError::RangeTextMismatch {
                fixture: String::from("own001"),
                path: WorkspaceRelativePath::new("src/lib.rs").expect("valid"),
                start: 0,
                end: 4,
                expected: String::from("bind"),
                found: String::from("bond"),
            },
        ]
    }

    /// Return the process-boundary errors.
    fn process_errors() -> Vec<HarnessError> {
        vec![
            HarnessError::Spawn {
                backend: String::from("double-replay"),
                message: String::from("gone"),
            },
            HarnessError::Deadline {
                backend: String::from("double-hanging"),
                seconds: 60,
            },
            HarnessError::CapExceeded {
                backend: String::from("double-flooding"),
                stream: "stderr",
                cap: 64 * 1024,
            },
            HarnessError::Cleanup {
                backend: String::from("double-hanging"),
                message: String::from("the group could not be signalled"),
            },
            HarnessError::AbnormalExit {
                backend: String::from("double-panicking"),
                detail: String::from("signal 6"),
            },
            HarnessError::MissingOutcome {
                backend: String::from("double-replay"),
            },
            HarnessError::MalformedOutcome {
                backend: String::from("double-replay"),
                message: String::from("trailing bytes"),
            },
            HarnessError::OutcomeVersion {
                backend: String::from("double-replay"),
                found: 9,
                expected: 1,
            },
        ]
    }

    /// Return the toolchain and compiler errors.
    fn compiler_errors() -> Vec<HarnessError> {
        vec![
            HarnessError::ToolchainMismatch {
                found: String::from("0000000"),
                expected: String::from("57d06900f"),
            },
            HarnessError::Compiler {
                message: String::from("offline"),
            },
            HarnessError::CompilerResolution {
                message: String::from("no absolute executable on PATH"),
            },
            HarnessError::NoArtefact {
                package: String::from("probe_lib"),
            },
        ]
    }

    /// Return one error per variant.
    fn every_error() -> Vec<HarnessError> {
        let mut errors = input_errors();
        errors.extend(process_errors());
        errors.extend(compiler_errors());
        errors
    }

    #[test]
    fn every_failure_has_a_distinct_harness_key() {
        let keys: Vec<&str> = every_error()
            .iter()
            .map(HarnessError::diagnostic_key)
            .collect();
        for key in &keys {
            assert!(
                key.starts_with("spike.harness."),
                "{key} must be namespaced under `spike.harness.`"
            );
        }
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            keys.len(),
            "each harness failure needs its own key, got {keys:?}"
        );
    }

    #[test]
    fn a_harness_key_can_never_collide_with_a_contract_key() {
        // The contract's keys use `spike.capture.`, `spike.intent.`, and
        // `spike.recipe.`; a harness key that also did would make an
        // infrastructure fault indistinguishable from a backend rejection.
        for error in every_error() {
            let key = error.diagnostic_key();
            for reserved in ["spike.capture.", "spike.intent.", "spike.recipe."] {
                assert!(
                    !key.starts_with(reserved),
                    "{key} must not look like a contract diagnostic"
                );
            }
        }
    }
}
