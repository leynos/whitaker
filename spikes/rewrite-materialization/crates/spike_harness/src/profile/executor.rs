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

use std::{collections::BTreeMap, path::Path};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::Sha256Digest;

use crate::{
    fixture::loader::{LoadedFixtureTree, Side},
    profile::{
        CargoMessage,
        CommandExecutor,
        CompileReport,
        FormatReport,
        executor_env::{probe_packages, sanitize_output, scrub_environment},
    },
    spike_error::HarnessError,
};

/// A [`CommandExecutor`] that runs `cargo check` in a fresh target directory.
pub struct CargoExecutor {
    cargo: Utf8PathBuf,
    rustc: Utf8PathBuf,
    run_root: Utf8PathBuf,
    packages: Utf8PathBuf,
    environment_names: Vec<String>,
    cache: BTreeMap<(Vec<String>, Sha256Digest), CompileReport>,
}

impl CargoExecutor {
    /// Construct an executor.
    ///
    /// `run_root` is a directory this invocation owns, conventionally under
    /// `target/rewrite-spike/runs/`. `packages` is the directory holding the
    /// control and canary packages, which the caller writes before the probe.
    #[must_use]
    pub fn new(
        cargo: impl Into<Utf8PathBuf>,
        run_root: impl Into<Utf8PathBuf>,
        packages: impl Into<Utf8PathBuf>,
    ) -> Self {
        Self {
            cargo: cargo.into(),
            rustc: Utf8PathBuf::from("rustc"),
            run_root: run_root.into(),
            packages: packages.into(),
            environment_names: Vec::new(),
            cache: BTreeMap::new(),
        }
    }

    /// Set the compiler executable used for the toolchain identity check.
    #[must_use]
    pub fn with_rustc(mut self, rustc: impl Into<Utf8PathBuf>) -> Self {
        self.rustc = rustc.into();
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
    /// infrastructure rather than fixture data.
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
        let output = self.run_cargo(&package_root, &target, flags)?;
        Ok(parse_messages(&output))
    }

    fn compile_sources(
        &mut self,
        package: &str,
        sources: &spike_contract::SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError> {
        let digest = sources_digest(sources);
        let key = (flags.to_vec(), digest);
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
        let output = command.output().map_err(|error| HarnessError::Compiler {
            message: format!("cannot run `{} fmt`: {error}", self.cargo),
        })?;
        Ok(FormatReport {
            exit_code: output.status.code(),
            stdout: sanitize_output(&output.stdout, root.as_str()),
            stderr: sanitize_output(&output.stderr, root.as_str()),
        })
    }

    fn prepare_probe(&mut self) -> Result<(), HarnessError> { self.write_probe_packages() }

    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError> {
        Dir::create_ambient_dir_all(&self.run_root, ambient_authority())
            .map_err(|error| HarnessError::write(&self.run_root, error))?;
        let mut command = std::process::Command::new(Path::new(self.rustc.as_str()));
        command
            .arg("-vV")
            .current_dir(Path::new(self.run_root.as_str()));
        scrub_environment(&mut command, &self.environment_names);
        let output = command.output().map_err(|error| HarnessError::Compiler {
            message: format!("cannot run `rustc -vV`: {error}"),
        })?;
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(text
            .lines()
            .find_map(|line| line.strip_prefix("commit-hash: "))
            .map(|hash| String::from(hash.trim())))
    }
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

    /// Run `cargo check` and return its combined JSON output.
    fn run_cargo(
        &self,
        package_root: &Utf8Path,
        target: &Utf8Path,
        flags: &[String],
    ) -> Result<CargoOutput, HarnessError> {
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
        let output = command.output().map_err(|error| HarnessError::Compiler {
            message: format!("cannot run `{}`: {error}", self.cargo),
        })?;
        Ok(CargoOutput {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            exit_code: output.status.code(),
        })
    }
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

/// One Cargo run's combined output.
struct CargoOutput {
    stdout: String,
    exit_code: Option<i32>,
}

/// Parse Cargo's JSON message stream into the messages the probe needs.
///
/// Parsing is tolerant: a line that is not JSON, or that carries a message
/// kind the probe does not use, is skipped. Cargo interleaves build-script
/// output with JSON on stdout, and a build script's noise is not evidence
/// about the crate under test.
fn parse_messages(output: &CargoOutput) -> CompileReport {
    let messages = output.stdout.lines().filter_map(parse_line).collect();
    CompileReport {
        messages,
        exit_code: output.exit_code,
    }
}

/// Parse one line of Cargo's JSON stream.
fn parse_line(line: &str) -> Option<CargoMessage> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let reason = value.get("reason")?.as_str()?;
    match reason {
        "compiler-artifact" => Some(CargoMessage::Artefact {
            package: String::from(value.get("package_id")?.as_str()?.split(' ').next()?),
        }),
        "compiler-message" => Some(parse_diagnostic(&value)),
        "build-finished" => Some(CargoMessage::BuildFinished {
            success: value.get("success")?.as_bool()?,
        }),
        _ => None,
    }
}

/// Extract a diagnostic's code and level from a `compiler-message`.
fn parse_diagnostic(value: &serde_json::Value) -> CargoMessage {
    let message = value.get("message");
    CargoMessage::Diagnostic {
        code: message
            .and_then(|diagnostic| diagnostic.get("code"))
            .and_then(|code| code.get("code"))
            .and_then(serde_json::Value::as_str)
            .map(String::from),
        level: message
            .and_then(|diagnostic| diagnostic.get("level"))
            .and_then(serde_json::Value::as_str)
            .map_or_else(|| String::from("error"), String::from),
    }
}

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
