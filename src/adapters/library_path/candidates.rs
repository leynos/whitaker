//! Filtering of candidate library directories into the exported path list.
//!
//! Each candidate directory is classified without discarding why it failed, so
//! a stale record is dropped quietly while a broken data directory is
//! reported.
//!
//! Dylint does not choose between the directories it is given: it loads every
//! library in all of them, and `--lib` fails when the name matches two. The
//! list therefore holds at most one directory for each toolchain, and prefers
//! one that holds the suite to one that holds only individual lints.

use camino::{Utf8Path, Utf8PathBuf};

use super::{
    LibraryPath,
    listing::{EntryKind, LibraryContents, classify_entry, library_contents},
};
use crate::{library_path::InspectFault, ports::CliError};

/// A directory that may hold the lint libraries built for one toolchain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Candidate {
    /// The toolchain the libraries were built for.
    pub(super) toolchain: String,
    /// The directory that may hold them.
    pub(super) directory: Utf8PathBuf,
}

/// A candidate Dylint can be given, and whether it holds the whole suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UsableDirectory {
    candidate: Candidate,
    has_suite: bool,
}

impl UsableDirectory {
    /// Report whether the directory holds the suite, not only single lints.
    pub(super) const fn has_suite(&self) -> bool { self.has_suite }
}

/// How one candidate directory fared during resolution.
enum CandidateFate {
    /// The path names a directory that holds a lint library and can be
    /// represented in a path list.
    Usable {
        /// Whether the directory holds the suite, not only single lints.
        has_suite: bool,
    },
    /// The path names no directory, or one with no lint library, so there is no
    /// complete installation there.
    Absent,
    /// The path exists but cannot be used, with the reason it cannot.
    Unusable(String),
}

/// Classify one candidate directory without discarding the reason it failed.
///
/// The metadata question is answered by the same listing seam the readiness
/// check uses, so a path cannot be "missing" here and "unreadable" there.
/// `is_dir()` would collapse the two into `false`, which hides a permission or
/// I/O failure behind the normal "nothing installed" case.
fn classify_candidate(candidate: &Utf8Path) -> CandidateFate {
    if !candidate.is_absolute() {
        return CandidateFate::Unusable("the path is not absolute".to_owned());
    }
    match classify_entry(candidate.as_std_path()) {
        // Neither a file on the list nor a path that has gone names a directory
        // Dylint can search, and both mean an earlier install is absent.
        Ok(EntryKind::NotADirectory | EntryKind::Missing) => CandidateFate::Absent,
        Ok(EntryKind::Directory) => classify_directory(candidate),
        Err(fault) => uninspectable(&fault),
    }
}

/// Classify a candidate that is known to be a directory.
fn classify_directory(candidate: &Utf8Path) -> CandidateFate {
    if let Err(error) = std::env::join_paths([candidate.as_std_path()]) {
        return CandidateFate::Unusable(format!(
            "the path cannot be represented in a path list: {error}"
        ));
    }
    match library_contents(candidate.as_std_path()) {
        Ok(LibraryContents::Suite) => CandidateFate::Usable { has_suite: true },
        Ok(LibraryContents::IndividualLints) => CandidateFate::Usable { has_suite: false },
        // An interrupted install leaves its directory empty. Keeping it would
        // hide a complete installation for the same toolchain.
        Ok(LibraryContents::Nothing) => CandidateFate::Absent,
        Err(fault) => uninspectable(&fault),
    }
}

/// Describe a candidate the host refused to read.
fn uninspectable(fault: &InspectFault) -> CandidateFate {
    CandidateFate::Unusable(format!(
        "the path could not be inspected: {}",
        fault.reason()
    ))
}

/// Return `candidate` if its directory is one Dylint can be given.
///
/// A directory that has gone, or that cannot be used, yields `None`. The second
/// case is logged, so the fallback the caller takes can be explained.
pub(super) fn usable_directory(candidate: Candidate) -> Option<UsableDirectory> {
    match classify_candidate(&candidate.directory) {
        CandidateFate::Usable { has_suite } => Some(UsableDirectory {
            candidate,
            has_suite,
        }),
        CandidateFate::Absent => None,
        CandidateFate::Unusable(reason) => {
            warn_unusable(&candidate.directory, &reason);
            None
        }
    }
}

/// Report a directory that exists but cannot be used.
fn warn_unusable(directory: &Utf8Path, reason: &str) {
    tracing::warn!(
        path = %directory,
        %reason,
        "dropping an unusable Dylint library path candidate"
    );
}

/// Join one usable candidate directory for each toolchain.
///
/// Candidates come in precedence order. A toolchain keeps its first directory
/// that holds the suite or, if none does, its first that holds any lint
/// library. A later copy of the suite is left out.
///
/// `current` is the latest installation, and takes precedence over every
/// candidate. If no directory holds the suite, it is used alone.
///
/// A candidate that is missing, is not a directory, or cannot be represented
/// in a platform path list is dropped rather than failing the whole
/// resolution: one stale or unrepresentable recorded path must not stop
/// forwarding for the directories that are still valid. Dropping every
/// candidate is the [`LibraryPath::NoCandidate`] case, unless a candidate
/// exists but could not be used — that is a real failure, and reporting it as
/// "nothing installed" would hide a broken data directory.
///
/// # Errors
///
/// Returns [`CliError::LibraryPathUnusable`] when no candidate survives and at
/// least one exists but cannot be used, and [`CliError::LibraryPath`] when the
/// surviving candidates cannot be joined. Each survivor is individually
/// representable, so the latter is a defensive report rather than an expected
/// outcome.
pub(super) fn join_existing_directories(
    current: Option<UsableDirectory>,
    candidates: Vec<Candidate>,
) -> Result<LibraryPath, CliError> {
    let fallback = current.clone();
    let mut set = CandidateSet::default();
    set.usable.extend(current);
    for candidate in candidates {
        set.add(candidate);
    }
    if let Some(latest) = fallback
        && !set.usable.iter().any(UsableDirectory::has_suite)
    {
        set.usable = vec![latest];
    }
    set.into_library_path()
}

/// The candidates a resolution kept, and why it dropped the rest.
#[derive(Default)]
struct CandidateSet {
    usable: Vec<UsableDirectory>,
    absent: usize,
    unusable: Vec<String>,
}

impl CandidateSet {
    /// Classify one candidate and file it under the fate it received.
    ///
    /// A candidate whose toolchain already has the suite is skipped.
    fn add(&mut self, candidate: Candidate) {
        if self.has_suite_for(&candidate.toolchain) {
            return;
        }
        match classify_candidate(&candidate.directory) {
            CandidateFate::Usable { has_suite } => self.keep(UsableDirectory {
                candidate,
                has_suite,
            }),
            CandidateFate::Absent => self.absent += 1,
            CandidateFate::Unusable(reason) => {
                self.record_unusable(&candidate.directory, &reason);
            }
        }
    }

    /// Report whether `toolchain` already has a directory with the suite.
    fn has_suite_for(&self, toolchain: &str) -> bool {
        self.usable
            .iter()
            .any(|kept| kept.has_suite && kept.candidate.toolchain == toolchain)
    }

    /// Keep `directory` if its toolchain has none, or has one without the suite
    /// that this one can replace.
    fn keep(&mut self, directory: UsableDirectory) {
        let toolchain = &directory.candidate.toolchain;
        let kept = self
            .usable
            .iter_mut()
            .find(|kept| &kept.candidate.toolchain == toolchain);
        match kept {
            None => self.usable.push(directory),
            Some(lints_only) if directory.has_suite => *lints_only = directory,
            Some(_) => {}
        }
    }

    /// Warn that several toolchains are installed and none is known to be current.
    ///
    /// Dylint's own message for this names library files but not the remedy.
    fn warn_if_ambiguous(&self) {
        if self.usable.len() < 2 {
            return;
        }
        let directories: Vec<&str> = self
            .usable
            .iter()
            .map(|kept| kept.candidate.directory.as_str())
            .collect();
        tracing::warn!(
            directories = %directories.join(", "),
            "lint libraries for several toolchains are installed and none can be \
             identified as current; run `whitaker install` to reinstall"
        );
    }

    /// Report and record a candidate that exists but cannot be used.
    fn record_unusable(&mut self, candidate: &Utf8Path, reason: &str) {
        warn_unusable(candidate, reason);
        self.unusable.push(format!("{candidate}: {reason}"));
    }

    /// Resolve the candidates seen into the path list to export.
    ///
    /// # Errors
    ///
    /// Returns [`CliError::LibraryPathUnusable`] when nothing survives and a
    /// candidate exists but cannot be used, and [`CliError::LibraryPath`] when
    /// the surviving candidates cannot be joined.
    fn into_library_path(self) -> Result<LibraryPath, CliError> {
        super::super::telemetry::record_dropped_candidates(self.absent, self.unusable.len());
        if self.usable.is_empty() {
            return self.no_survivor();
        }
        self.warn_if_ambiguous();
        let candidate_count = self.usable.len();
        std::env::join_paths(
            self.usable
                .iter()
                .map(|kept| kept.candidate.directory.as_std_path()),
        )
        .map(|path| LibraryPath::Resolved {
            path,
            candidates: candidate_count,
        })
        .map_err(|source| CliError::LibraryPath { source })
    }

    /// Report a resolution that kept no usable candidate.
    fn no_survivor(self) -> Result<LibraryPath, CliError> {
        if self.unusable.is_empty() {
            return Ok(LibraryPath::NoCandidate);
        }
        Err(CliError::LibraryPathUnusable {
            message: self.unusable.join("; "),
        })
    }
}
