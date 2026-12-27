//! Host Cargo and rustup homes a test's child process must keep visible.
//!
//! A fixture redirects its child's `HOME` so that what the child writes stays
//! in a temporary tree. Cargo and rustup find their own homes through `HOME`,
//! so the redirect also hides the installed toolchains. rustup then downloads
//! the pinned toolchain into the temporary home, inside the test's time limit,
//! or stops with `rustup is not installed at '<home>/.cargo'`. Naming the
//! host's `CARGO_HOME` and `RUSTUP_HOME` keeps the installed toolchains in use.
//!
//! Each integration target compiles this module through the fixture that needs
//! it, so it declares only what every such fixture uses.

use std::{ffi::OsString, path::PathBuf, process::Command};

/// The home variables, each with its conventional directory under the user's home.
const HOMES: [(&str, &str); 2] = [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")];

/// Name the host's Cargo and rustup homes in `command`'s environment.
///
/// An unset or empty variable resolves to its conventional directory, as Cargo
/// and rustup resolve it themselves.
///
/// # Errors
///
/// Returns a description of the variable that cannot be resolved, because the
/// host names neither it nor a user home. Without it the child would install a
/// toolchain of its own.
pub fn pass_host_homes(command: &mut Command) -> Result<(), String> {
    for (variable, conventional) in HOMES {
        let home = resolve(non_empty_os(variable), user_home(), conventional).ok_or_else(|| {
            format!("the tests need {variable}, or a user home that holds {conventional}")
        })?;
        command.env(variable, home);
    }
    Ok(())
}

/// Apply the variable, then the conventional fallback, to the values read.
///
/// Separating the decision from the environment reads lets the precedence be
/// tested without mutating the process environment.
fn resolve(
    variable: Option<OsString>,
    home: Option<PathBuf>,
    conventional: &str,
) -> Option<PathBuf> {
    variable
        .map(PathBuf::from)
        .or_else(|| home.map(|user_home| user_home.join(conventional)))
}

/// Read a non-empty environment variable as an [`OsString`].
fn non_empty_os(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

/// Return the host's user home from either platform's variable.
fn user_home() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .find_map(non_empty_os)
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    //! Test host-home resolution precedence and its fallbacks.

    use std::{ffi::OsString, path::PathBuf};

    use super::resolve;

    /// A named variable wins even when the user's home is known.
    #[test]
    fn a_named_variable_takes_precedence() {
        let resolved = resolve(
            Some(OsString::from("/opt/cargo")),
            Some(PathBuf::from("/home/user")),
            ".cargo",
        );

        assert_eq!(resolved, Some(PathBuf::from("/opt/cargo")));
    }

    /// An unset variable falls back to the conventional directory under home.
    #[test]
    fn an_absent_variable_falls_back_to_the_users_home() {
        let home = PathBuf::from("/home/user");
        let expected = home.join(".rustup");

        assert_eq!(
            resolve(None, Some(home), ".rustup").as_deref(),
            Some(expected.as_path())
        );
    }

    /// A host naming neither a variable nor a home leaves the child alone.
    #[test]
    fn no_variable_and_no_home_resolve_to_nothing() {
        assert_eq!(resolve(None, None, ".cargo"), None);
    }
}
