//! Environment-gated summary files for UI harnesses.
//!
//! Lint drivers stay diagnostic-silent for users while their UI harnesses
//! still need to observe what the pass computed. The harness points an
//! environment variable at a fresh file, the driver appends a summary at
//! crate-post, and the test reads the file back.
//!
//! The writer lives here rather than in one driver because
//! `AGENTS.md` forbids copying the same file-writing logic into a second
//! driver. Permitted call sites are lint driver `check_crate_post` methods and
//! the UI harnesses that read their output; production lints must not write
//! files for any other purpose.
//!
//! # Examples
//!
//! ```no_run
//! use whitaker_lint_core::testing::summary::append_summary_if_requested;
//!
//! // Appends only when the variable names a UTF-8 path.
//! let result = append_summary_if_requested("WHITAKER_EXAMPLE_SUMMARY", "count=3\n");
//! assert!(result.is_ok());
//! ```

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{
    ambient_authority,
    fs_utf8::{Dir, OpenOptions},
};

/// Appends `text` as one line to the file named by `env_key`, when it is set.
///
/// An unset variable is not an error: it means the caller is not a test run,
/// so nothing is written. A set variable must name a UTF-8 path with a parent
/// directory and a file name, and the file is created when absent.
///
/// # Errors
///
/// Returns [`io::ErrorKind::InvalidInput`] when the variable holds a non-UTF-8
/// path, a path with no file name, or a path whose parent is a root such as
/// `/`; that last case keeps the capability scoped to a directory the harness
/// created. Returns whatever the underlying open or write reports otherwise.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::testing::summary::append_summary_if_requested;
///
/// // An unset variable writes nothing and reports success.
/// let result = append_summary_if_requested("WHITAKER_UNSET_SUMMARY_VARIABLE", "ignored\n");
/// assert!(result.is_ok());
/// ```
pub fn append_summary_if_requested(env_key: &str, text: &str) -> io::Result<()> {
    let Some(path) = summary_path(env_key)? else {
        return Ok(());
    };
    append_summary_to(&path, text)
}

/// Appends `text` as one line to `path`, creating the file when absent.
///
/// The parent directory is opened through a capability, so the write cannot
/// escape the directory the harness created. A path with no parent directory,
/// a root parent, or no file name is rejected rather than repaired.
fn append_summary_to(path: &Utf8Path, text: &str) -> io::Result<()> {
    let (directory, file_name) = open_location(path)?;
    let mut file = directory.open_with(file_name, OpenOptions::new().create(true).append(true))?;
    writeln!(file, "{text}")
}

/// Reads the summary path from `env_key`, or `None` when it is unset.
fn summary_path(env_key: &str) -> io::Result<Option<Utf8PathBuf>> {
    env::var_os(env_key).map_or(Ok(None), |value| utf8_path(env_key, value).map(Some))
}

/// Converts a variable value into a UTF-8 path.
fn utf8_path(env_key: &str, value: OsString) -> io::Result<Utf8PathBuf> {
    match Utf8PathBuf::from_path_buf(value.into()) {
        Ok(path) => Ok(path),
        Err(path) => {
            let display = path.display();
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{env_key} names a non-UTF-8 path: {display}"),
            ))
        }
    }
}

/// Splits the path into a parent-directory capability and a file name.
///
/// A bare file name resolves against the current directory, which is what the
/// sibling's original writer did; keeping that fallback preserves its
/// behaviour across the extraction. A path directly inside a root is still
/// refused, because a capability on `/` or `C:\` would grant the whole
/// filesystem.
fn open_location(path: &Utf8Path) -> io::Result<(Dir, &str)> {
    let parent = path
        .parent()
        .filter(|candidate| !candidate.as_str().is_empty())
        .unwrap_or_else(|| Utf8Path::new("."));
    if parent.parent().is_none() && parent.as_str() != "." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("summary path is directly inside a root: {path}"),
        ));
    }
    let Some(file_name) = path.file_name() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("summary path has no file name: {path}"),
        ));
    };

    Ok((
        Dir::open_ambient_dir(parent, ambient_authority())?,
        file_name,
    ))
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
