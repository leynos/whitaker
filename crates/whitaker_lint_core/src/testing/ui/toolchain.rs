//! Toolchain preparation helpers for the Whitaker UI harness.
//!
//! The harness needs the compiled lint library to exist under a
//! toolchain-qualified filename so Dylint discovers the latest build each run.
//! This module owns the Cargo metadata queries and artefact management needed
//! to refresh that copy.

use std::{
    env,
    fmt,
    fs,
    io::Cursor,
    path::PathBuf,
    process::{Command, Output},
};

use cargo_metadata::{self, Message, Metadata, MetadataCommand};

use super::HarnessError;

#[derive(Debug, Clone)]
pub(super) struct CrateName(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CrateNameError;

impl CrateName {
    #[expect(
        clippy::missing_const_for_fn,
        reason = "String allocations require runtime heap access"
    )]
    fn new_unchecked(name: String) -> Self { Self(name) }

    pub const fn as_str(&self) -> &str { self.0.as_str() }
}

impl TryFrom<&str> for CrateName {
    type Error = CrateNameError;

    fn try_from(value: &str) -> Result<Self, Self::Error> { value.parse() }
}

impl std::str::FromStr for CrateName {
    type Err = CrateNameError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(CrateNameError);
        }
        Ok(Self::new_unchecked(trimmed.to_owned()))
    }
}

impl TryFrom<String> for CrateName {
    type Error = CrateNameError;

    fn try_from(value: String) -> Result<Self, Self::Error> { Self::try_from(value.as_str()) }
}

impl AsRef<str> for CrateName {
    fn as_ref(&self) -> &str { self.as_str() }
}

impl fmt::Display for CrateName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

pub(super) fn ensure_toolchain_library(crate_name: &CrateName) -> Result<(), HarnessError> {
    let metadata = fetch_metadata()?;

    if !workspace_has_package(&metadata, crate_name) {
        // The harness is being exercised with a synthetic crate name. In that case the caller
        // controls the build and we should not attempt to prepare artefacts.
        return Ok(());
    }

    let package = package_for_crate(&metadata, crate_name)?;
    let needs_driver_feature = package.features.contains_key("dylint-driver");
    let source = build_and_locate_cdylib(crate_name, &metadata, &package.id, needs_driver_feature)?;
    let parent = source
        .parent()
        .ok_or_else(|| HarnessError::LibraryMissing {
            path: source.display().to_string(),
        })?;

    let toolchain = env::var("RUSTUP_TOOLCHAIN")
        .ok()
        .or_else(|| option_env!("RUSTUP_TOOLCHAIN").map(String::from))
        .unwrap_or_else(|| "unknown-toolchain".to_owned());
    let file_name = source
        .file_name()
        .ok_or_else(|| HarnessError::LibraryMissing {
            path: source.display().to_string(),
        })?
        .to_string_lossy()
        .into_owned();
    let target_name = build_target_name(&file_name, &toolchain);
    let target = parent.join(&target_name);

    // Always refresh the toolchain-qualified artefact so UI tests exercise the latest build.
    fs::copy(&source, &target).map_err(|error| HarnessError::LibraryCopyFailed {
        source: source.display().to_string(),
        target: target.display().to_string(),
        message: error.to_string(),
    })?;

    Ok(())
}

fn build_target_name(file_name: &str, toolchain: &str) -> String {
    let suffix = env::consts::DLL_SUFFIX;
    file_name.strip_suffix(suffix).map_or_else(
        || format!("{file_name}@{toolchain}"),
        |stripped| format!("{stripped}@{toolchain}{suffix}"),
    )
}

fn build_and_locate_cdylib(
    crate_name: &CrateName,
    metadata: &Metadata,
    package_id: &cargo_metadata::PackageId,
    needs_driver_feature: bool,
) -> Result<PathBuf, HarnessError> {
    let output = execute_build_command(crate_name, metadata, needs_driver_feature)?;
    find_cdylib_in_artefacts(&output.stdout, package_id, crate_name)
}

/// Select the variables the harness's own library build needs and the process
/// does not already set.
///
/// Passing them to the build command, rather than setting them on the process,
/// leaves the test process's environment unchanged; the vendored
/// `dylint_testing` does the same for the build it starts later.
///
/// - `DYLINT_LINK_ENABLE_COPY_LIBRARY` is `1`, so `dylint_link` leaves the toolchain-qualified copy
///   this harness refreshes alone.
/// - `VCPKG_ROOT` (Windows only) is `C:\vcpkg` when that directory exists, so `cargo` resolves
///   vcpkg.
///
/// A value the caller or CI already supplied is never replaced.
pub(super) fn build_env_defaults(
    is_set: impl Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    let mut wanted = vec![("DYLINT_LINK_ENABLE_COPY_LIBRARY", "1")];
    if cfg!(windows) && std::path::Path::new(r"C:\vcpkg").is_dir() {
        wanted.push(("VCPKG_ROOT", r"C:\vcpkg"));
    }
    wanted.retain(|(key, _)| !is_set(key));
    wanted
}

fn execute_build_command(
    crate_name: &CrateName,
    metadata: &Metadata,
    needs_driver_feature: bool,
) -> Result<Output, HarnessError> {
    let output = Command::new("cargo")
        .args(lint_library_build_arguments(
            crate_name,
            needs_driver_feature,
        ))
        .current_dir(metadata.workspace_root.as_std_path())
        .envs(build_env_defaults(|key| env::var_os(key).is_some()))
        .output()
        .map_err(|error| HarnessError::LibraryBuildFailed {
            crate_name: crate_name.as_str().to_owned(),
            message: error.to_string(),
        })?;

    if !output.status.success() {
        return Err(HarnessError::LibraryBuildFailed {
            crate_name: crate_name.as_str().to_owned(),
            message: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(output)
}

/// Return the arguments of the frozen `cargo` build that compiles a lint library.
///
/// The tests check these arguments; no test starts the build itself.
fn lint_library_build_arguments(crate_name: &CrateName, needs_driver_feature: bool) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "build",
        "--frozen",
        "--lib",
        "--quiet",
        "--message-format=json",
        "--package",
        crate_name.as_str(),
    ]
    .map(str::to_owned)
    .into();

    if needs_driver_feature {
        arguments.extend(["--features", "dylint-driver"].map(str::to_owned));
    }

    arguments
}

pub(super) fn package_for_crate<'a>(
    metadata: &'a Metadata,
    crate_name: &CrateName,
) -> Result<&'a cargo_metadata::Package, HarnessError> {
    metadata
        .packages
        .iter()
        .find(|package| {
            package.name == crate_name.as_str()
                && metadata
                    .workspace_members
                    .iter()
                    .any(|member| member == &package.id)
        })
        .ok_or_else(|| HarnessError::LibraryBuildFailed {
            crate_name: crate_name.as_str().to_owned(),
            message: format!(
                "package metadata missing for {crate_name}; unable to locate cdylib artefact"
            ),
        })
}

fn find_cdylib_in_artefacts(
    stdout: &[u8],
    package_id: &cargo_metadata::PackageId,
    crate_name: &CrateName,
) -> Result<PathBuf, HarnessError> {
    for message in Message::parse_stream(Cursor::new(stdout)) {
        let Ok(Message::CompilerArtifact(artefact)) = message else {
            // Ignore unrelated output and parse errors; the build succeeded so any
            // remaining noise should not block locating the compiled artefact.
            continue;
        };

        if let Some(path) = extract_cdylib_path(&artefact, package_id) {
            return Ok(path);
        }
    }

    Err(HarnessError::LibraryMissing {
        path: format!("cdylib for {crate_name} not reported by cargo"),
    })
}

fn extract_cdylib_path(
    artefact: &cargo_metadata::Artifact,
    package_id: &cargo_metadata::PackageId,
) -> Option<PathBuf> {
    if artefact.package_id != *package_id {
        return None;
    }

    if !artefact.target.is_cdylib() {
        return None;
    }

    artefact
        .filenames
        .iter()
        .find(|candidate| candidate.as_str().ends_with(env::consts::DLL_SUFFIX))
        .map(|path| path.clone().into_std_path_buf())
}

pub(super) fn fetch_metadata() -> Result<Metadata, HarnessError> {
    MetadataCommand::new()
        .no_deps()
        .other_options(vec!["--frozen".to_owned()])
        .exec()
        .map_err(|error| HarnessError::MetadataFailed {
            message: error.to_string(),
        })
}

fn workspace_has_package(metadata: &Metadata, crate_name: &CrateName) -> bool {
    metadata
        .packages
        .iter()
        .any(|package| is_workspace_member(metadata, package, crate_name))
}

fn is_workspace_member(
    metadata: &Metadata,
    package: &cargo_metadata::Package,
    crate_name: &CrateName,
) -> bool {
    package.name == crate_name.as_str()
        && metadata
            .workspace_members
            .iter()
            .any(|member| member == &package.id)
}

#[cfg(test)]
mod tests {
    //! Check the UI harness's frozen Cargo build command.

    use super::{CrateName, lint_library_build_arguments};

    /// Require the UI library build to use frozen Cargo resolution.
    #[test]
    fn library_build_command_is_frozen() {
        let crate_name = CrateName::try_from("no_std_fs_operations")
            .expect("the fixture crate name should be valid");
        let arguments = lint_library_build_arguments(&crate_name, false);

        assert_eq!(
            arguments,
            [
                "build",
                "--frozen",
                "--lib",
                "--quiet",
                "--message-format=json",
                "--package",
                "no_std_fs_operations",
            ]
        );
    }

    /// Add the Dylint driver feature only for crates that declare it.
    #[test]
    fn library_build_command_adds_driver_feature_conditionally() {
        let crate_name = CrateName::try_from("no_std_fs_operations")
            .expect("the fixture crate name should be valid");
        let arguments = lint_library_build_arguments(&crate_name, true);

        assert!(
            arguments
                .windows(2)
                .any(|pair| pair == ["--features", "dylint-driver"])
        );
        assert!(arguments.iter().any(|argument| argument == "--frozen"));
    }
}
