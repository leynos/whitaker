//! Host Cargo and rustup homes a test's child process must keep visible.
//!
//! A fixture redirects its child's `HOME` so that what the child writes stays
//! in a temporary tree. Cargo and rustup find their own homes through `HOME`,
//! so the redirect also hides the installed toolchains. rustup then downloads
//! the pinned toolchain into the temporary home, inside the test's time limit,
//! or stops with `rustup is not installed at '<home>/.cargo'`. Naming the
//! host's homes keeps the installed toolchains in use.
//!
//! The rustup home is then the user's own, so this module also stops rustup
//! downloading. No test can download a toolchain or a component into it, even
//! through an explicit `rustup` command. Nothing here stops one being removed.
//!
//! Each integration target compiles this module through the fixture that needs
//! it, so it declares only what every such fixture uses.

use std::{ffi::OsString, path::PathBuf, process::Command};

/// The variables that stop rustup downloading, each with its value.
///
/// `RUSTUP_AUTO_INSTALL` covers only the toolchains rustup installs unasked.
/// Port 9 on the loopback address refuses connections, so an explicit
/// `rustup toolchain install` or `rustup component add` fails as well.
const NO_DOWNLOADS: [(&str, &str); 3] = [
    ("RUSTUP_AUTO_INSTALL", "0"),
    ("RUSTUP_DIST_SERVER", "http://127.0.0.1:9"),
    ("RUSTUP_UPDATE_ROOT", "http://127.0.0.1:9"),
];

/// Name the host's `homes` in `command`'s environment, and block downloads.
///
/// Each entry is a home variable and its conventional directory under the
/// user's home. An unset or empty variable resolves to that directory, as
/// Cargo and rustup resolve it themselves.
///
/// # Errors
///
/// Returns a description of the variable that cannot be resolved, because the
/// host names neither it nor a user home. Without it the child would look for
/// toolchains in its own temporary home.
pub fn pass_host_homes(command: &mut Command, homes: &[(&str, &str)]) -> Result<(), String> {
    command.envs(NO_DOWNLOADS);
    for &(variable, conventional) in homes {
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

    use std::{ffi::OsString, path::PathBuf, process::Command};

    use super::{NO_DOWNLOADS, pass_host_homes, resolve};

    /// The child sees the host's rustup home and cannot download into it.
    #[test]
    fn a_child_gets_the_host_home_and_no_downloads() {
        let mut command = Command::new("rustup");
        pass_host_homes(&mut command, &[("RUSTUP_HOME", ".rustup")])
            .expect("the host should have a rustup home");

        let value = |name: &str| {
            command
                .get_envs()
                .find_map(|(key, value)| (key == name).then_some(value).flatten())
        };
        assert!(value("RUSTUP_HOME").is_some_and(|home| !home.is_empty()));
        for (variable, blocked) in NO_DOWNLOADS {
            assert_eq!(value(variable), Some(blocked.as_ref()), "{variable}");
        }
    }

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
