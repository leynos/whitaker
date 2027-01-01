//! Resolution of the Dylint library path used when forwarding a command.
//!
//! A forwarded invocation needs `DYLINT_LIBRARY_PATH` to name the installed
//! lint suite once. Dylint does not select among the directories it is given:
//! `--all` runs the suite of every toolchain it finds, and `--lib` fails when
//! two libraries share the name. An explicit `DYLINT_LIBRARY_PATH` is used as
//! it stands. Otherwise the directory the bootstrap record names is used alone,
//! because the Clippy snapshot and driver exported beside it belong to that
//! installation. A host where that directory is gone, or lacks the suite, falls
//! back to one directory for each toolchain: the one an earlier installation
//! recorded, then the one this build or a prebuilt release would have produced.
//! A directory with the suite is preferred to one with individual lints.
//!
//! The result is an explicit [`LibraryPath`] rather than an `Option`, so the
//! caller can tell an authoritative user setting from a resolved list and from
//! the normal "nothing installed yet" case. Only the last of those leaves
//! Dylint to find its own libraries.
//!
//! The read-only listing seam lives in `listing`. It answers what a path-list
//! entry is, and both `candidates` and the `check` preflight ask it, so one
//! metadata classification serves every caller.

use std::ffi::{OsStr, OsString};

use camino::Utf8PathBuf;
use whitaker_installer::{
    bootstrap::{BootstrapLayout, BootstrapMetadata},
    dependency_binaries::host_target,
    dirs::BaseDirs,
    installation_record::read_installation_record,
    list::try_detect_active_toolchain,
    prebuilt_path::prebuilt_library_dir,
    stager::default_target_dir,
};

use self::candidates::{Candidate, UsableDirectory, join_existing_directories, usable_directory};
use super::telemetry::RecordReadOutcome;
use crate::ports::CliError;

mod candidates;
mod listing;

pub(crate) use self::listing::inspect;

/// The library path a forwarded invocation resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryPath {
    /// The user set `DYLINT_LIBRARY_PATH`; it stays authoritative.
    Explicit(OsString),
    /// One or more existing directories, joined for Dylint to select from.
    Resolved {
        /// The joined platform path list exported to Dylint.
        path: OsString,
        /// How many directories survived the existence and representability
        /// filters.
        candidates: usize,
    },
    /// No candidate directory exists, so Dylint must find its own libraries.
    NoCandidate,
}

/// Which resolution outcome produced a [`LibraryPath`].
///
/// The kind is a bounded label for diagnostics and metrics; it deliberately
/// carries no paths, so it is safe to record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryPathKind {
    /// An explicit `DYLINT_LIBRARY_PATH` setting.
    Explicit,
    /// Directories resolved from the installation record and defaults.
    Resolved,
    /// No candidate directory exists.
    NoCandidate,
    /// The resolution failed before producing a path.
    Failed,
}

impl LibraryPathKind {
    /// The bounded label recorded for this outcome.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker::adapters::library_path::LibraryPathKind;
    ///
    /// assert_eq!(LibraryPathKind::Resolved.label(), "resolved");
    /// assert_eq!(LibraryPathKind::NoCandidate.label(), "no_candidate");
    /// ```
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Explicit => "explicit",
            Self::Resolved => "resolved",
            Self::NoCandidate => "no_candidate",
            Self::Failed => "failed",
        }
    }
}

impl LibraryPath {
    /// Borrow the value to export as `DYLINT_LIBRARY_PATH`, if there is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::ffi::OsString;
    ///
    /// use whitaker::adapters::library_path::LibraryPath;
    ///
    /// let path = LibraryPath::Resolved {
    ///     path: OsString::from("/lints"),
    ///     candidates: 1,
    /// };
    /// assert_eq!(path.as_deref(), Some(std::ffi::OsStr::new("/lints")));
    /// assert_eq!(LibraryPath::NoCandidate.as_deref(), None);
    /// ```
    #[must_use]
    pub fn as_deref(&self) -> Option<&OsStr> {
        match self {
            Self::Explicit(path) | Self::Resolved { path, .. } => Some(path.as_os_str()),
            Self::NoCandidate => None,
        }
    }

    /// Count the directories this resolution contributed.
    ///
    /// An explicit setting counts as one source however many entries it
    /// names, because the value is passed through untouched rather than
    /// assembled here.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker::adapters::library_path::LibraryPath;
    ///
    /// assert_eq!(LibraryPath::NoCandidate.candidate_count(), 0);
    /// ```
    #[must_use]
    pub const fn candidate_count(&self) -> usize {
        match self {
            Self::Explicit(_) => 1,
            Self::Resolved { candidates, .. } => *candidates,
            Self::NoCandidate => 0,
        }
    }

    /// Report which outcome produced this value.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::ffi::OsString;
    ///
    /// use whitaker::adapters::library_path::{LibraryPath, LibraryPathKind};
    ///
    /// assert_eq!(
    ///     LibraryPath::Explicit(OsString::from("/lints")).kind(),
    ///     LibraryPathKind::Explicit
    /// );
    /// ```
    #[must_use]
    pub const fn kind(&self) -> LibraryPathKind {
        match self {
            Self::Explicit(_) => LibraryPathKind::Explicit,
            Self::Resolved { .. } => LibraryPathKind::Resolved,
            Self::NoCandidate => LibraryPathKind::NoCandidate,
        }
    }
}

/// Resolve the library path for a forwarded invocation.
///
/// `explicit` is the `DYLINT_LIBRARY_PATH` the composition root snapshotted.
/// It is a parameter rather than a read so the resolution this function
/// performs is the same one a test can drive with a value it chose; the
/// process environment is read only by the forwarding composition root, which
/// is where `SystemServices` snapshots it.
///
/// # Errors
///
/// Returns [`CliError::InstallationRecord`] when an installation record exists
/// but cannot be locked, read, or parsed, [`CliError::ToolchainDetection`] when
/// a `rust-toolchain.toml` exists but cannot be read or parsed,
/// [`CliError::PrebuiltLibraryPath`] when the prebuilt directory cannot be
/// derived, [`CliError::LibraryPathUnusable`] when every candidate exists but
/// none can be used, and [`CliError::LibraryPath`] when the surviving
/// candidates cannot be joined. A missing record, and a directory that declares
/// no toolchain, are not errors: they simply mean nothing has been installed
/// for this project yet.
pub(super) fn active_library_path(
    dirs: Option<&dyn BaseDirs>,
    explicit: Option<&OsStr>,
) -> Result<LibraryPath, CliError> {
    active_library_path_with(explicit.map(OsStr::to_owned), dirs)
}

/// Resolve the library path from a `DYLINT_LIBRARY_PATH` value and directories.
///
/// `explicit` is the variable as the caller read it, so a test supplies each
/// case without changing the process environment. See [`active_library_path`]
/// for the errors.
fn active_library_path_with(
    explicit: Option<OsString>,
    dirs: Option<&dyn BaseDirs>,
) -> Result<LibraryPath, CliError> {
    if let Some(path) = explicit_library_path(explicit) {
        return Ok(LibraryPath::Explicit(path));
    }
    let current = dirs.and_then(bootstrapped_directory);
    if current.as_ref().is_some_and(UsableDirectory::has_suite) {
        return join_existing_directories(current, Vec::new());
    }
    let recorded = recorded_candidates(dirs)?;
    let toolchain =
        try_detect_active_toolchain().map_err(|source| CliError::ToolchainDetection { source })?;
    let defaults = toolchain
        .as_deref()
        .map(|active| default_candidates(dirs, active))
        .transpose()?
        .unwrap_or_default();
    resolve_library_path(current, recorded, defaults)
}

/// Resolve the library directory of the installation the bootstrap record names.
///
/// This is the most recent installation, and the one `whitaker check` runs. A
/// record that cannot be read yields `None` here and is reported by the
/// bootstrap, which reads it again before it starts Dylint. A directory that
/// has gone, or holds no library, also yields `None`, so an earlier
/// installation can still be used.
fn bootstrapped_directory(dirs: &dyn BaseDirs) -> Option<UsableDirectory> {
    let layout = BootstrapLayout::from_dirs(dirs).ok()?;
    let metadata = BootstrapMetadata::read(&layout.metadata_path()).ok()?;
    let directory = metadata.library_dir.resolve(layout.data_root());
    usable_directory(Candidate {
        toolchain: metadata.toolchain,
        directory,
    })
}

/// List the directories an installation for `toolchain` uses by default.
///
/// The source-build directory comes before the prebuilt one.
///
/// # Errors
///
/// As for [`prebuilt_library_path`].
fn default_candidates(
    dirs: Option<&dyn BaseDirs>,
    toolchain: &str,
) -> Result<Vec<Candidate>, CliError> {
    let build = build_library_path(toolchain);
    let prebuilt = prebuilt_library_path(dirs, toolchain)?;
    Ok(build
        .into_iter()
        .chain(prebuilt)
        .map(|directory| Candidate {
            toolchain: toolchain.to_owned(),
            directory,
        })
        .collect())
}

/// Keep an explicit `DYLINT_LIBRARY_PATH`, ignoring an empty setting.
///
/// An empty value is what a shell leaves behind for `VAR=`, and treating it as
/// authoritative would suppress every resolved directory.
fn explicit_library_path(value: Option<OsString>) -> Option<OsString> {
    value.filter(|path| !path.is_empty())
}

/// Reads the per-toolchain staging directories recorded by earlier installs.
///
/// An unavailable platform data directory yields no recorded paths, matching
/// the "nothing installed" case. A record that exists but fails to load is
/// propagated so the caller can report it instead of silently forwarding with
/// an empty library path.
///
/// The recorded paths are returned without an existence check. Resolution
/// inspects each one, and that inspection is what separates a directory that
/// has gone away from one that exists but cannot be read; filtering here would
/// report the second case as "nothing installed" and hide a broken data
/// directory.
///
/// The directory provider is a parameter so callers pass one resolved view,
/// and so the record's error paths can be exercised with a directory a test
/// owns. An environment-driven redirect is not portable: Windows resolves the
/// data directory from the known-folder API and ignores `XDG_DATA_HOME`.
fn recorded_candidates(dirs: Option<&dyn BaseDirs>) -> Result<Vec<Candidate>, CliError> {
    // No provider means no record to read, so there is no read outcome to
    // report either.
    let Some(provider) = dirs else {
        return Ok(Vec::new());
    };
    let read = read_installation_record(provider);
    let outcome = read.as_ref().map_or(RecordReadOutcome::Failed, |record| {
        RecordReadOutcome::from(record.contents())
    });
    super::telemetry::record_installation_record_read(outcome);
    read.map(|record| {
        record
            .into_absolute_entries()
            .into_iter()
            .map(|(toolchain, directory)| Candidate {
                toolchain,
                directory,
            })
            .collect()
    })
    .map_err(|source| CliError::InstallationRecord { source })
}

/// The default target directory's release output for `toolchain`.
///
/// A host with no resolvable target directory simply has no build candidate;
/// that is a normal state rather than a failure.
fn build_library_path(toolchain: &str) -> Option<Utf8PathBuf> {
    default_target_dir().map(|target_dir| target_dir.join(toolchain).join("release"))
}

/// Resolves the prebuilt library directory for the active host and toolchain.
///
/// # Errors
///
/// Returns [`CliError::PrebuiltLibraryPath`] when the data directory is
/// unavailable or not UTF-8. A host whose target triple is unknown has no
/// prebuilt candidate, which is not an error.
fn prebuilt_library_path(
    dirs: Option<&dyn BaseDirs>,
    toolchain: &str,
) -> Result<Option<Utf8PathBuf>, CliError> {
    let Some(target) = host_target() else {
        return Ok(None);
    };
    let Some(provider) = dirs else {
        return Ok(None);
    };
    prebuilt_library_dir(provider, toolchain, target.as_str())
        .map(Some)
        .map_err(|error| CliError::PrebuiltLibraryPath {
            message: error.to_string(),
        })
}

/// Combine the current, recorded and default directories, keeping one for each
/// toolchain.
///
/// # Errors
///
/// Returns [`CliError::LibraryPathUnusable`] when every candidate exists but
/// none can be used, and [`CliError::LibraryPath`] when the surviving
/// candidates cannot be joined into one platform path list.
fn resolve_library_path(
    current: Option<UsableDirectory>,
    recorded: Vec<Candidate>,
    defaults: Vec<Candidate>,
) -> Result<LibraryPath, CliError> {
    join_existing_directories(current, recorded.into_iter().chain(defaults).collect())
}

#[cfg(test)]
mod explicit_tests;

#[cfg(test)]
mod selection_tests;

#[cfg(test)]
mod tests;
// weave: run 'weave explain src/adapters/library_path/mod.rs' for per-hunk detail, 'weave check' to
// verify your resolution
