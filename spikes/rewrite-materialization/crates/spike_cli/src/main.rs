//! The `rewrite-spike` binary: the composition root for the ADR 0007 spike.
//!
//! This is the only spike code that reads the environment, and the only place
//! where an adapter is chosen. Everything else takes its inputs as arguments:
//! the harness is a library with the backend injected, the backends see only a
//! source map and an intent, and the registry is a table.
//!
//! Subcommands:
//!
//! - `materialize` runs one backend once against one fixture and writes its outcome. This is what a
//!   backend process *is*: the harness spawns this binary with a backend name.
//! - `compare` runs the whole validation pipeline against every fixture.
//! - `fixtures` runs the authoring-time corpus check and the compiler checks.
//! - `backends` lists the registered names.

mod compare;
mod fixtures;
mod materialize;
mod registry;
mod reporter;
mod usage;

use std::{io::Write, process::ExitCode};

use camino::Utf8PathBuf;

/// The environment-derived paths and names the subcommands need.
///
/// Reading the environment happens once here, in the composition root. Every
/// other spike module receives its inputs as arguments.
pub struct Runtime {
    /// The Cargo executable to run nested compiles with.
    pub cargo: Utf8PathBuf,
    /// The compiler executable to probe with `rustc -vV`.
    pub rustc: Utf8PathBuf,
    /// The target directory nested builds and outcome files live under.
    pub target_dir: Utf8PathBuf,
    /// The names of environment variables inherited by this process, scrubbed
    /// from nested compiler runs when they carry a Cargo prefix.
    pub environment_names: Vec<String>,
    /// The running `rewrite-spike` binary, spawned as a backend process.
    pub executable: Utf8PathBuf,
}

impl Runtime {
    /// Read the runtime settings from the process environment.
    fn from_environment() -> Result<Self, String> {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| String::from("cargo"));
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| String::from("rustc"));
        let target_dir =
            std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| String::from("target"));
        let environment_names = std::env::vars_os()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        let current = std::env::current_exe()
            .map_err(|error| format!("cannot locate the running binary: {error}"))?;
        let executable = Utf8PathBuf::from_path_buf(current)
            .map_err(|raw| format!("the binary path `{}` is not UTF-8", raw.display()))?;
        Ok(Self {
            cargo: Utf8PathBuf::from(cargo),
            rustc: Utf8PathBuf::from(rustc),
            target_dir: Utf8PathBuf::from(target_dir),
            environment_names,
            executable,
        })
    }

    /// Construct the production compiler executor under this runtime.
    #[must_use]
    pub fn executor(&self) -> spike_harness::profile::CargoExecutor {
        spike_harness::profile::CargoExecutor::new(
            self.cargo.clone(),
            self.target_dir.join("runs"),
            self.target_dir.join("probe-packages"),
        )
        .with_rustc(self.rustc.clone())
        .with_environment_names(self.environment_names.clone())
    }
}

/// The subcommand name that runs one backend once.
pub const MATERIALIZE: &str = "materialize";

/// The subcommand name that runs the validation pipeline.
pub const COMPARE: &str = "compare";

/// The subcommand name that checks the fixture corpus.
pub const FIXTURES: &str = "fixtures";

/// The subcommand name that lists the registered backends.
pub const BACKENDS: &str = "backends";

fn main() -> ExitCode {
    // The environment is read here and nowhere else in the spike. Each
    // subcommand receives what it needs as an argument, and every child
    // process's environment is set with `Command::env`/`env_remove`, which
    // affects only the child.
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut reporter = reporter::Reporter::new(std::io::stdout(), std::io::stderr());
    let Some(subcommand) = arguments.first() else {
        reporter.error_text(usage::top_level());
        return ExitCode::from(2);
    };
    let rest = arguments.get(1..).unwrap_or_default();
    let runtime = match runtime_for(subcommand) {
        Ok(runtime) => runtime,
        Err(failure) => {
            reporter.error(&failure);
            return ExitCode::from(2);
        }
    };
    dispatch(subcommand, rest, runtime.as_ref(), &mut reporter)
}

/// Build the runtime only for subcommands that need the host environment.
fn runtime_for(subcommand: &str) -> Result<Option<Runtime>, String> {
    if matches!(subcommand, COMPARE | FIXTURES) {
        Runtime::from_environment().map(Some)
    } else {
        Ok(None)
    }
}

/// Dispatch one parsed subcommand to its handler.
fn dispatch<Out: Write, Err: Write>(
    subcommand: &str,
    rest: &[String],
    runtime: Option<&Runtime>,
    reporter: &mut reporter::Reporter<Out, Err>,
) -> ExitCode {
    match subcommand {
        MATERIALIZE => materialize::run(rest, reporter),
        COMPARE => compare::run(rest, runtime, reporter),
        FIXTURES => fixtures::run(rest, runtime, reporter),
        BACKENDS => print_backends(reporter),
        "--help" | "-h" | "help" => {
            reporter.text(usage::top_level());
            ExitCode::SUCCESS
        }
        other => unknown_subcommand(other, reporter),
    }
}

/// Print the registered backend names.
fn print_backends<Out: Write, Err: Write>(reporter: &mut reporter::Reporter<Out, Err>) -> ExitCode {
    for name in registry::names() {
        reporter.line(name);
    }
    ExitCode::SUCCESS
}

/// Report an unregistered subcommand and its usage.
fn unknown_subcommand<Out: Write, Err: Write>(
    other: &str,
    reporter: &mut reporter::Reporter<Out, Err>,
) -> ExitCode {
    reporter.error(&format!("no subcommand named `{other}` is registered"));
    reporter.error_text(usage::top_level());
    ExitCode::from(2)
}
