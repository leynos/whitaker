//! The production [`CommandExecutor`]: a nested, offline `cargo check`.
//!
//! Nested Cargo runs inherit the environment the enclosing gate set up, and
//! that environment is full of things that change which compiler runs and
//! where it writes: `RUSTUP_TOOLCHAIN` and `CARGO`, three kinds of
//! `RUSTFLAGS`, `CARGO_TARGET_DIR`, profile overrides, and a coverage profile
//! file. Any of them could falsify a fixture outcome, so the scrub list below
//! is explicit rather than inherited-and-hoped-for.
//!
//! Two things are deliberately kept. `RUSTC_WRAPPER` stays, because this
//! repository admits every compiler through a shared build-limits wrapper and
//! bypassing it is forbidden. `CARGO_NET_OFFLINE` stays set: a fixture has no
//! dependencies and must never reach the network.
//!
//! Each compile gets a fresh target directory inside a per-invocation
//! temporary directory under `target/rewrite-spike/`. Cargo's freshness check
//! is timestamp-based, so a shared target directory could serve an earlier
//! result; the fixtures have no dependencies, so a fresh one costs almost
//! nothing.

use std::{collections::BTreeMap, path::Path, time::Duration};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::Sha256Digest;

use crate::{
    fixture::loader::{LoadedFixtureTree, Side},
    process::{STREAM_CAP, run_command},
    profile::{
        CommandExecutor,
        CompileReport,
        FormatReport,
        executor_env::{parse_messages, probe_packages, sanitize_output, scrub_environment},
    },
    spike_error::HarnessError,
};

/// How long one nested compiler invocation may run.
///
/// The value is deliberately far above a normal fixture compile, and below the
/// 75-minute nextest allowance for the real-compiler test binary. A compile
/// that stalls therefore becomes an `Inconclusive` deadline outcome that the
/// harness can report, rather than a test killed by the outer timer.
pub const COMPILE_DEADLINE: Duration = Duration::from_hours(1);

/// A [`CommandExecutor`] that runs `cargo check` in a fresh target directory.
pub struct CargoExecutor {
    cargo: Utf8PathBuf,
    rustc: Option<Utf8PathBuf>,
    run_root: Utf8PathBuf,
    packages: Utf8PathBuf,
    environment_names: Vec<String>,
    compile_deadline: Duration,
    cache: BTreeMap<(String, Vec<String>, Sha256Digest), CompileReport>,
}

impl CargoExecutor {
    /// Construct an executor.
    ///
    /// `run_root` is a directory this invocation owns, conventionally an
    /// [`crate::profile::Invocation`] root under `target/rewrite-spike/runs/`. `packages` is
    /// the directory holding the control and canary packages, which the
    /// caller writes before the probe. The compiler binary used for the
    /// read-only toolchain identity query is the `rustc` sibling of `cargo`
    /// when that sibling exists; otherwise the composition root supplies it
    /// through [`CargoExecutor::with_rustc`], and a build without one reports
    /// no commit.
    #[must_use]
    pub fn new(
        cargo: impl Into<Utf8PathBuf>,
        run_root: impl Into<Utf8PathBuf>,
        packages: impl Into<Utf8PathBuf>,
    ) -> Self {
        let cargo_path = cargo.into();
        let rustc = default_rustc(&cargo_path);
        Self {
            cargo: cargo_path,
            rustc,
            run_root: run_root.into(),
            packages: packages.into(),
            environment_names: Vec::new(),
            compile_deadline: COMPILE_DEADLINE,
            cache: BTreeMap::new(),
        }
    }

    /// Set the `rustc` binary the read-only toolchain identity query runs.
    ///
    /// The query runs this binary with `-vV` directly, so it writes no files.
    /// The composition root supplies the binary of the toolchain that the
    /// `cargo` in this executor belongs to.
    #[must_use]
    pub fn with_rustc(mut self, rustc: impl Into<Utf8PathBuf>) -> Self {
        self.rustc = Some(rustc.into());
        self
    }

    /// Set the deadline that bounds each nested compiler invocation.
    #[must_use]
    pub const fn with_compile_deadline(mut self, deadline: Duration) -> Self {
        self.compile_deadline = deadline;
        self
    }

    /// Record the inherited environment-variable names the composition root
    /// read, so prefixed Cargo variables can be scrubbed without this module
    /// reading the environment itself.
    #[must_use]
    pub fn with_environment_names(mut self, names: Vec<String>) -> Self {
        self.environment_names = names;
        self
    }

    /// Return the package directory the control and canary live in.
    #[must_use]
    pub fn packages(&self) -> &Utf8Path { &self.packages }

    /// Write the control and canary packages under `packages`.
    ///
    /// The control is a trivial library; the canary is a minimal conditional
    /// reborrow, which NLL rejects with `E0499` and Polonius accepts. Both are
    /// written at run time rather than checked in, because they are harness
    /// infrastructure rather than fixture data. This is the probe's only write
    /// step; [`CommandExecutor::compiler_commit`] runs the `rustc` binary
    /// directly and writes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Write`] for an unwritable path.
    pub fn write_probe_packages(&self) -> Result<(), HarnessError> {
        for (name, manifest, source) in probe_packages() {
            let root = self.packages.join(name);
            write_file(&root.join("Cargo.toml"), &manifest)?;
            write_file(&root.join("src/lib.rs"), source)?;
        }
        Ok(())
    }

    /// Write one side of a fixture as a package named `<fixture>-<side>`.
    ///
    /// The package is renamed so that two fixtures can be compiled in one
    /// invocation without sharing a target directory, and so a report's
    /// package name says which fixture and side it came from. The source
    /// bytes are copied verbatim: renaming must not touch a byte a digest
    /// covers, and only the manifest's `name` changes.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Write`] for an unwritable path.
    pub fn write_fixture_package(
        &self,
        fixture: &LoadedFixtureTree,
        side: Side,
    ) -> Result<Utf8PathBuf, HarnessError> {
        let fixture_name = &fixture.fixture.manifest.fixture;
        let package = format!("{fixture_name}-{}", side.directory());
        let sources = match side {
            Side::After => fixture.after.as_ref().unwrap_or(&fixture.before),
            Side::Before => &fixture.before,
        };
        self.write_sources(&package, sources)
    }

    /// Write `sources` as a package named `package`, renaming its manifest.
    fn write_sources(
        &self,
        package: &str,
        sources: &spike_contract::SourceMap,
    ) -> Result<Utf8PathBuf, HarnessError> {
        let root = self.packages.join(package);
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(|error| HarnessError::write(&root, error))?;
        }
        for (path, text) in sources {
            if path.as_str() == "Cargo.toml" {
                write_file(&root.join("Cargo.toml"), &rename_package(text, package))?;
            } else {
                write_file(&root.join(path.as_str()), text)?;
            }
        }
        Ok(root)
    }
}

/// Rewrite a fixture manifest's `name` to `package`.
///
/// The manifest is edited by replacing the value on its `name =` line rather
/// than by parsing and re-serializing it, because re-serializing would reorder
/// keys and change bytes a digest in the fixture's own manifest covers.
fn rename_package(manifest: &str, package: &str) -> String {
    manifest
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("name =") {
                format!("name = \"{package}\"")
            } else {
                String::from(line)
            }
        })
        .collect::<Vec<String>>()
        .join("\n")
        + "\n"
}

impl CommandExecutor for CargoExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        let package_root = self.packages.join(package);
        let target = self.fresh_target_dir(package, flags)?;
        Ok(self.run_cargo(&package_root, &target, flags))
    }

    fn compile_sources(
        &mut self,
        package: &str,
        sources: &spike_contract::SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError> {
        let key = cache_key(package, sources, flags);
        if let Some(cached) = self.cache.get(&key) {
            return Ok(cached.clone());
        }
        self.write_sources(package, sources)?;
        let report = self.compile(package, flags)?;
        self.cache.insert(key, report.clone());
        Ok(report)
    }

    fn check_formatting(
        &mut self,
        package: &str,
        sources: &spike_contract::SourceMap,
    ) -> Result<FormatReport, HarnessError> {
        let root = self.write_sources(package, sources)?;
        let mut command = std::process::Command::new(Path::new(self.cargo.as_str()));
        command
            .arg("fmt")
            .arg("--manifest-path")
            .arg(root.join("Cargo.toml").as_str())
            .arg("--")
            .arg("--check");
        scrub_environment(&mut command, &self.environment_names);
        match run_command(command, self.compile_deadline, STREAM_CAP) {
            Ok(outcome) => Ok(FormatReport {
                exit_code: outcome.exit_status.code(),
                stdout: sanitize_output(&outcome.stdout, root.as_str()),
                stderr: sanitize_output(&outcome.stderr, root.as_str()),
            }),
            Err(failure) => Ok(FormatReport {
                exit_code: None,
                stdout: String::new(),
                stderr: failure.cause(),
            }),
        }
    }

    fn prepare_probe(&mut self) -> Result<(), HarnessError> { self.write_probe_packages() }

    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError> {
        // Run the `rustc` sibling of the Cargo binary directly with `-vV`.
        // This is a pure query that writes no files: a `cargo rustc ... -- -vV`
        // invocation enters Cargo's compile path, which writes the package's
        // `Cargo.lock` and prepares build directories. The sibling binary is
        // chosen by the same toolchain directory as `cargo`, so it is the
        // compiler that Cargo invocation would select, and it does not read
        // an inherited `RUSTC` or `RUSTUP_TOOLCHAIN`.
        let Some(rustc) = self.rustc.as_ref() else {
            return Ok(None);
        };
        let mut command = std::process::Command::new(Path::new(rustc.as_str()));
        command.arg("-vV");
        scrub_environment(&mut command, &self.environment_names);
        let outcome =
            run_command(command, self.compile_deadline, STREAM_CAP).map_err(|failure| {
                HarnessError::Compiler {
                    message: format!(
                        "cannot run `{rustc}` for the toolchain identity: {}",
                        failure.cause()
                    ),
                }
            })?;
        let text = String::from_utf8_lossy(&outcome.stdout);
        Ok(text
            .lines()
            .find_map(|line| line.strip_prefix("commit-hash: "))
            .map(|hash| String::from(hash.trim())))
    }
}

/// Return the `rustc` sibling of `cargo` when it can be resolved.
///
/// The toolchain that provides `cargo` also provides `rustc` next to it; using
/// the sibling keeps the identity query on the compiler that the same Cargo
/// would select, without letting Cargo run a compile path. A bare `cargo` name
/// (which `Utf8Path::parent` reports as the empty path) resolves both programs
/// on `PATH`, so its `rustc` sibling is returned directly. Where the sibling
/// does not exist (a test fake, or a wrapper that is not a toolchain directory)
/// `None` is returned and the composition root supplies the compiler through
/// [`CargoExecutor::with_rustc`].
fn default_rustc(cargo: &Utf8Path) -> Option<Utf8PathBuf> {
    let sibling = cargo.with_file_name("rustc");
    let is_bare_name = cargo
        .parent()
        .is_none_or(|parent| parent.as_str().is_empty());
    (sibling.exists() || is_bare_name).then_some(sibling)
}

impl CargoExecutor {
    /// Create a fresh, empty target directory for one compile.
    fn fresh_target_dir(
        &self,
        package: &str,
        flags: &[String],
    ) -> Result<Utf8PathBuf, HarnessError> {
        // The directory name includes the flags' digest, so two profiles
        // cannot share a directory even within one invocation.
        let key = Sha256Digest::of_bytes(format!("{package}|{flags:?}").as_bytes());
        let path = self
            .run_root
            .join("targets")
            .join(format!("{package}-{}", short_digest(&key)));
        Dir::create_ambient_dir_all(self.run_root.join("targets"), ambient_authority())
            .map_err(|error| HarnessError::write(self.run_root.join("targets"), error))?;
        if path.exists() {
            std::fs::remove_dir_all(&path).map_err(|error| HarnessError::write(&path, error))?;
        }
        Dir::create_ambient_dir_all(&path, ambient_authority())
            .map_err(|error| HarnessError::write(&path, error))?;
        Ok(path)
    }

    /// Run a bounded `cargo check` and classify its JSON output.
    fn run_cargo(
        &self,
        package_root: &Utf8Path,
        target: &Utf8Path,
        flags: &[String],
    ) -> CompileReport {
        let mut command = std::process::Command::new(Path::new(self.cargo.as_str()));
        command
            .arg("check")
            .arg("--offline")
            .arg("--message-format=json")
            .arg("--manifest-path")
            .arg(package_root.join("Cargo.toml").as_str());
        // Scrub inherited variables first, then set the ones this compile
        // chooses. `env_remove` after `env` would delete the value we just
        // set, which silently dropped `-Zpolonius=next` and made both
        // profiles compile under NLL.
        scrub_environment(&mut command, &self.environment_names);
        command
            .env("CARGO_TARGET_DIR", target.as_str())
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"));
        match run_command(command, self.compile_deadline, STREAM_CAP) {
            Ok(outcome) => parse_messages(&outcome.stdout, outcome.exit_status.code(), None),
            Err(failure) => CompileReport {
                messages: Vec::new(),
                exit_code: None,
                failure: Some(failure.cause()),
            },
        }
    }
}

/// Return the compiler cache key for one package's sources and flags.
///
/// `write_sources` renames the manifest to `package`, so identical sources
/// under two package names can compile differently (`env!("CARGO_PKG_NAME")`).
fn cache_key(
    package: &str,
    sources: &spike_contract::SourceMap,
    flags: &[String],
) -> (String, Vec<String>, Sha256Digest) {
    (
        String::from(package),
        flags.to_vec(),
        sources_digest(sources),
    )
}

/// Return a stable digest over a source map's paths and bytes.
fn sources_digest(sources: &spike_contract::SourceMap) -> Sha256Digest {
    let mut bytes = Vec::new();
    for (path, text) in sources {
        bytes.extend_from_slice(path.as_str().as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
    }
    Sha256Digest::of_bytes(&bytes)
}

/// Return the first 16 characters of a digest, for a directory key.
fn short_digest(digest: &Sha256Digest) -> String { digest.to_string().chars().take(16).collect() }

/// Write a file, creating its parent directories.
fn write_file(path: &Utf8Path, contents: &str) -> Result<(), HarnessError> {
    let Some(parent) = path.parent() else {
        return Err(HarnessError::Write {
            path: path.to_owned(),
            source: std::io::Error::other("the path has no parent directory"),
        });
    };
    Dir::create_ambient_dir_all(parent, ambient_authority())
        .map_err(|error| HarnessError::write(parent, error))?;
    std::fs::write(path, contents).map_err(|error| HarnessError::write(path, error))
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;
