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

use std::process::ExitCode;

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
    match subcommand.as_str() {
        MATERIALIZE => materialize::run(rest, &mut reporter),
        COMPARE => compare::run(rest, &mut reporter),
        FIXTURES => fixtures::run(rest, &mut reporter),
        BACKENDS => {
            for name in registry::names() {
                reporter.line(name);
            }
            ExitCode::SUCCESS
        }
        "--help" | "-h" | "help" => {
            reporter.text(usage::top_level());
            ExitCode::SUCCESS
        }
        other => {
            reporter.error(&format!("no subcommand named `{other}` is registered"));
            reporter.error_text(usage::top_level());
            ExitCode::from(2)
        }
    }
}
