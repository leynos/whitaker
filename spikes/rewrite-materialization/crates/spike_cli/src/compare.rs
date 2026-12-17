//! `rewrite-spike compare`: run the validation pipeline against every fixture.
//!
//! The pipeline's shape is ADR 0007 §Validation pipeline. This subcommand
//! orchestrates it: it loads the corpus, spawns a fresh backend process per
//! run, compares raw plans for determinism, canonicalizes, applies, and writes
//! the report.
//!
//! The pipeline itself lives in [`spike_harness`] so that a test can drive it
//! with a fake process runner; this module supplies the real one.

use std::{io::Write, process::ExitCode};

use camino::Utf8PathBuf;

use crate::{registry, reporter::Reporter};

/// The subcommand's default run count, which is the evidential one.
const DEFAULT_RUNS: usize = spike_harness::determinism::EVIDENTIAL_RUNS;

/// Run the subcommand with `arguments` and return the process exit code.
pub fn run<Out: Write, Err: Write>(
    arguments: &[String],
    reporter: &mut Reporter<Out, Err>,
) -> ExitCode {
    match compare(arguments) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(failure) => {
            reporter.error(&format!("rewrite-spike compare: {failure}"));
            ExitCode::from(2)
        }
    }
}

/// Execute the comparison and report whether every gate passed.
fn compare(arguments: &[String]) -> Result<bool, String> {
    let options = Options::parse(arguments)?;
    let fixture_root = fixture_root()?;
    if registry::backend(&options.backend).is_none() {
        return Err(format!(
            "no backend named `{}` is registered",
            options.backend
        ));
    }
    let report = spike_harness::pipeline::run_pipeline(
        &options.backend,
        &fixture_root,
        options.runs,
        executable()?.as_path(),
    )
    .map_err(|error| error.to_string())?;
    spike_harness::report::write(&options.report, &report)
        .map_err(|error| format!("cannot write `{}`: {error}", options.report))?;
    Ok(report.all_gates_passed())
}

/// Return the fixture root relative to the Cargo manifest the binary ran from.
///
/// The binary is run through `cargo run --manifest-path
/// spikes/rewrite-materialization/Cargo.toml`, so its own manifest directory
/// is the spike root and `fixtures/` sits beside it. `CARGO_MANIFEST_DIR` is
/// compile-time, which keeps the lookup independent of the working directory.
fn fixture_root() -> Result<Utf8PathBuf, String> {
    let root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|crates| crates.parent())
        .map(|spike| spike.join("fixtures"))
        .ok_or_else(|| String::from("cannot locate the fixture directory"))?;
    Ok(root)
}

/// Return this binary's own path, for spawning backend processes.
fn executable() -> Result<Utf8PathBuf, String> {
    let path = std::env::current_exe()
        .map_err(|error| format!("cannot locate the running binary: {error}"))?;
    Utf8PathBuf::from_path_buf(path)
        .map_err(|raw| format!("the binary path `{}` is not UTF-8", raw.display()))
}

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    backend: String,
    report: Utf8PathBuf,
    runs: usize,
}

impl Options {
    /// Parse `--backend`, `--report`, and the optional `--runs`.
    fn parse(arguments: &[String]) -> Result<Self, String> {
        let mut backend = None;
        let mut report = None;
        let mut runs = DEFAULT_RUNS;
        let mut iterator = arguments.iter();
        while let Some(flag) = iterator.next() {
            let Some(value) = iterator.next() else {
                return Err(format!("`{flag}` needs a value"));
            };
            match flag.as_str() {
                "--backend" => backend = Some(value.clone()),
                "--report" => report = Some(Utf8PathBuf::from(value)),
                "--runs" => {
                    runs = value
                        .parse()
                        .map_err(|_| format!("`--runs {value}` is not a number"))?;
                }
                other => return Err(format!("unknown option `{other}`")),
            }
        }
        Ok(Self {
            backend: backend.ok_or("`--backend` is required")?,
            report: report.ok_or("`--report` is required")?,
            runs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_required_options_are_required() {
        assert!(
            Options::parse(&[String::from("--backend")]).is_err(),
            "a flag without a value must be refused"
        );
        assert!(
            Options::parse(&[]).is_err(),
            "a missing backend must be refused"
        );
        assert!(
            Options::parse(&[String::from("--backend"), String::from("double-replay"),]).is_err(),
            "a missing report must be refused"
        );
    }

    #[test]
    fn the_default_run_count_is_the_evidential_one() {
        let options = Options::parse(&[
            String::from("--backend"),
            String::from("double-replay"),
            String::from("--report"),
            String::from("report.json"),
        ])
        .expect("the options must parse");
        assert_eq!(
            options.runs, DEFAULT_RUNS,
            "the default must be the evidential count"
        );
        assert_eq!(
            DEFAULT_RUNS, 100,
            "ADR 0007 requires exactly 100 fresh processes"
        );
    }

    #[test]
    fn an_explicit_run_count_is_honoured() {
        let options = Options::parse(&[
            String::from("--backend"),
            String::from("double-replay"),
            String::from("--report"),
            String::from("report.json"),
            String::from("--runs"),
            String::from("3"),
        ])
        .expect("the options must parse");
        assert_eq!(options.runs, 3, "an explicit count must be used");
    }

    #[test]
    fn a_non_numeric_run_count_is_refused() {
        assert!(
            Options::parse(&[
                String::from("--backend"),
                String::from("double-replay"),
                String::from("--report"),
                String::from("report.json"),
                String::from("--runs"),
                String::from("many"),
            ])
            .is_err(),
            "a non-numeric count must be refused"
        );
    }

    #[test]
    fn the_fixture_root_sits_beside_the_spike_manifest() {
        let root = fixture_root().expect("the fixture root must resolve");
        assert!(
            root.ends_with("fixtures"),
            "the fixture root must be the spike's `fixtures/` directory, got {root}"
        );
    }
}
