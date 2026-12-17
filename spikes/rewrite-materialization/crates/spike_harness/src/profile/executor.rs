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
        fixture: &crate::fixture::loader::LoadedFixtureTree,
        side: &str,
    ) -> Result<Utf8PathBuf, HarnessError> {
        let fixture_name = &fixture.fixture.manifest.fixture;
        let package = format!("{fixture_name}-{side}");
        let sources = if side == "after" {
            fixture.after.as_ref().unwrap_or(&fixture.before)
        } else {
            &fixture.before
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
    "//! A conditional reborrow that ordinary non-lexical lifetimes reject.\n",
    "\n",
    "/// Returns the first or second slot, creating the second if absent.\n",
    "pub fn pick<'a>(\n",
    "    first: &'a mut Option<String>,\n",
    "    second: &'a mut Option<String>,\n",
    ") -> &'a mut String {\n",
    "    if first.is_some() {\n",
    "        first.as_mut().expect(\"just checked\")\n",
    "    } else {\n",
    "        second.get_or_insert_with(String::new)\n",
    "    }\n",
    "}\n",
    "\n",
    "/// Keeps the crate's public surface exercised without a caller.\n",
    "pub fn demo() -> String {\n",
    "    let mut first: Option<String> = None;\n",
    "    let mut second: Option<String> = None;\n",
    "    pick(&mut first, &mut second).clone()\n",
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
            .arg(package_root.join("Cargo.toml").as_str())
            .env("CARGO_TARGET_DIR", target.as_str())
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"));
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
mod tests {
    use super::*;

    #[test]
    fn an_artefact_message_names_its_package() {
        // Cargo's `package_id` is `name version (source)`, so the parser must
        // take the first whitespace-separated field.
        let line = concat!(
            "{\"reason\":\"compiler-artifact\",",
            "\"package_id\":\"spike_control 0.0.0 (path+file:///x)\"}",
        );
        assert_eq!(
            parse_line(line),
            Some(CargoMessage::Artefact {
                package: String::from("spike_control")
            }),
            "the package name must be extracted"
        );
    }

    #[test]
    fn a_diagnostic_carries_its_code_and_level() {
        let line = concat!(
            "{\"reason\":\"compiler-message\",\"message\":{",
            "\"code\":{\"code\":\"E0499\"},\"level\":\"error\"}}",
        );
        assert_eq!(
            parse_line(line),
            Some(CargoMessage::Diagnostic {
                code: Some(String::from("E0499")),
                level: String::from("error")
            }),
            "the code and level must be extracted"
        );
    }

    #[test]
    fn a_codeless_diagnostic_has_no_code() {
        let line = concat!(
            "{\"reason\":\"compiler-message\",\"message\":{",
            "\"code\":null,\"level\":\"error\"}}",
        );
        assert_eq!(
            parse_line(line),
            Some(CargoMessage::Diagnostic {
                code: None,
                level: String::from("error")
            }),
            "a codeless diagnostic must report no code"
        );
    }

    #[test]
    fn a_build_finished_message_carries_success() {
        let line = "{\"reason\":\"build-finished\",\"success\":true}";
        assert_eq!(
            parse_line(line),
            Some(CargoMessage::BuildFinished { success: true }),
            "the success flag must be read"
        );
    }

    #[test]
    fn a_non_json_line_is_skipped() {
        // A build script's human output is interleaved with the JSON stream.
        assert_eq!(
            parse_line("Compiling spike_control v0.0.0"),
            None,
            "a non-JSON line must be skipped rather than faulted"
        );
        assert_eq!(
            parse_line("{\"reason\":\"build-script-executed\"}"),
            None,
            "an unused message kind must be skipped"
        );
    }

    #[test]
    fn the_scrub_list_covers_every_variable_the_gates_set() {
        // A gate that sets one of these and is not scrubbed would let a
        // fixture compile under a different compiler than the probe chose.
        for required in [
            "RUSTUP_TOOLCHAIN",
            "CARGO",
            "CARGO_TARGET_DIR",
            "RUSTFLAGS",
            "RUSTDOCFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
            "LLVM_PROFILE_FILE",
            "CARGO_INCREMENTAL",
        ] {
            assert!(
                SCRUBBED.contains(&required),
                "{required} must be scrubbed from a fixture compile"
            );
        }
    }

    #[test]
    fn the_scrub_list_keeps_the_admission_wrapper() {
        // Compiler admission must not be bypassed, so the wrapper stays.
        assert!(
            !SCRUBBED.contains(&"RUSTC_WRAPPER"),
            "RUSTC_WRAPPER must be kept so admission is not bypassed"
        );
    }

    #[test]
    fn the_canary_really_is_a_conditional_reborrow() {
        // The canary is the whole basis of the capability probe; a canary
        // that no longer has this shape would make the probe vacuous.
        assert!(
            CANARY_SOURCE.contains("if first.is_some()"),
            "the canary must branch on the first slot"
        );
        assert!(
            CANARY_SOURCE.contains("second.get_or_insert_with"),
            "the canary must borrow the second slot in the other branch"
        );
        assert_eq!(
            CANARY_SOURCE.matches("&'a mut Option<String>").count(),
            2,
            "the canary must take two same-lifetime mutable borrows"
        );
    }

    #[test]
    fn the_probe_packages_declare_their_own_workspace() {
        // Without an empty `[workspace]` table, Cargo would look upward, find
        // the spike workspace, and refuse the package as a second root.
        for name in ["spike_control", "spike_canary"] {
            let manifest = package_manifest(name);
            assert!(
                manifest.contains("[workspace]"),
                "{name} must declare its own workspace root"
            );
            assert!(
                manifest.contains("edition = \"2024\""),
                "{name} must use the fixtures' edition"
            );
        }
    }
}
