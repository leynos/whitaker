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

use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use spike_contract::Sha256Digest;

use crate::{
    fixture::loader::{LoadedFixtureTree, Side},
    profile::{CargoMessage, CommandExecutor, CompileReport},
    spike_error::HarnessError,
};

/// Environment variables a nested compile must not inherit.
///
/// Each entry is here because it changes which compiler runs, where output
/// goes, or how output is instrumented — none of which a fixture outcome may
/// depend on.
const SCRUBBED: &[&str] = &[
    "CARGO",
    "RUSTUP_TOOLCHAIN",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_INCREMENTAL",
    "CARGO_TARGET_DIR",
    "LLVM_PROFILE_FILE",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
];

/// The environment-variable prefixes a nested compile must not inherit.
const SCRUBBED_PREFIXES: &[&str] = &["CARGO_BUILD_", "CARGO_PROFILE_"];

/// A [`CommandExecutor`] that runs `cargo check` in a fresh target directory.
pub struct CargoExecutor {
    cargo: Utf8PathBuf,
    run_root: Utf8PathBuf,
    packages: Utf8PathBuf,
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
            run_root: run_root.into(),
            packages: packages.into(),
        }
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
        for (name, source) in [
            ("spike_control", CONTROL_SOURCE),
            ("spike_canary", CANARY_SOURCE),
        ] {
            let root = self.packages.join(name);
            write_file(&root.join("Cargo.toml"), &package_manifest(name))?;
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
        let root = self.packages.join(&package);
        for (path, text) in sources {
            if path.as_str() == "Cargo.toml" {
                write_file(&root.join("Cargo.toml"), &rename_package(text, &package))?;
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

/// The control package's source: a library every flag set must accept.
const CONTROL_SOURCE: &str = concat!(
    "//! A library every candidate flag set must accept.\n",
    "\n",
    "/// Doubles the input.\n",
    "pub const fn double(value: u32) -> u32 { value.saturating_mul(2) }\n",
);

/// The canary package's source: a conditional reborrow NLL rejects.
///
/// The shape is the one Polonius exists for. Under NLL the `else` branch's
/// mutable borrow is considered live across the `if`, so the whole function
/// fails with `E0499`; Polonius proves the branches disjoint and accepts it.
/// It is deliberately tiny so a failure cannot be attributed to anything else.
const CANARY_SOURCE: &str = concat!(
    "//! A conditional map access that ordinary non-lexical lifetimes reject.\n",
    "\n",
    "use std::collections::BTreeMap;\n",
    "\n",
    "/// Returns the value for `key`, inserting the default when it is absent.\n",
    "///\n",
    "/// This is the Polonius canary: the `get_mut` scrutinee is borrowed\n",
    "/// mutably for `'a`, and the `None` arm borrows the map mutably again,\n",
    "/// so NLL rejects the second borrow. Polonius proves the arms disjoint\n",
    "/// and accepts the same code.\n",
    "pub fn entry_or_default<'a>(\n",
    "    map: &'a mut BTreeMap<u32, String>,\n",
    "    key: u32,\n",
    ") -> &'a mut String {\n",
    "    // The conditional borrow that NLL rejects: `get_mut` in the `Some`\n",
    "    // arm and `entry` in the `None` arm both borrow `map` mutably for\n",
    "    // `'a`, and NLL treats the whole `match` scrutinee as live across\n",
    "    // both. Polonius proves the arms disjoint.\n",
    "    match map.get_mut(&key) {\n",
    "        Some(value) => value,\n",
    "        None => map.entry(key).or_insert_with(String::new),\n",
    "    }\n",
    "}\n",
    "\n",
    "/// Keeps the crate's public surface exercised without a caller.\n",
    "pub fn demo() -> String {\n",
    "    let mut map = BTreeMap::new();\n",
    "    entry_or_default(&mut map, 1).clone()\n",
    "}\n",
);

/// Return the first 16 characters of a digest, for a directory key.
fn short_digest(digest: &spike_contract::Sha256Digest) -> String {
    digest.to_string().chars().take(16).collect()
}

/// Return the manifest text for a probe package named `name`.
fn package_manifest(name: &str) -> String {
    format!(
        concat!(
            "[package]\n",
            "name = \"{name}\"\n",
            "version = \"0.0.0\"\n",
            "edition = \"2024\"\n",
            "publish = false\n",
            "\n",
            "[workspace]\n",
            "\n",
            "[dependencies]\n",
        ),
        name = name
    )
}

impl CommandExecutor for CargoExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        let package_root = self.packages.join(package);
        let target = self.fresh_target_dir(package, flags)?;
        let output = self.run_cargo(&package_root, &target, flags)?;
        Ok(parse_messages(&output))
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
        for name in SCRUBBED {
            command.env_remove(name);
        }
        let prefixed: Vec<String> = std::env::vars_os()
            .filter_map(|(name, _)| name.to_str().map(String::from))
            .filter(|name| {
                SCRUBBED_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            })
            .collect();
        for name in prefixed {
            command.env_remove(&name);
        }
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
