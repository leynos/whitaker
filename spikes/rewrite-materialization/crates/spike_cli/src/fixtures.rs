//! `rewrite-spike fixtures`: check the corpus and the compiler outcomes.
//!
//! This is the command `make spike-rewrite-fixtures` runs. It answers the
//! question the spike's correctness rests on: *is the answer we will judge a
//! backend against even right?* It therefore checks the corpus (every capture's
//! text, range, and digest; the declared edits reproducing `after/`), then the
//! toolchain identity, then the capability probe, then each fixture's compiler
//! outcomes under both profiles.
//!
//! It prints one line per fixture and exits zero only when every expectation
//! holds. A capability probe that cannot distinguish the profiles makes every
//! profile expectation `Inconclusive`, which fails the run rather than
//! reporting a misleading outcome.

use std::{io::Write, process::ExitCode};

use camino::{Utf8Path, Utf8PathBuf};

use crate::{Runtime, reporter::Reporter};

/// The subcommand's exit code when an expectation did not hold.
const FAILED: u8 = 1;

/// Run the subcommand with `arguments` and return the process exit code.
pub fn run<Out: Write, Err: Write>(
    arguments: &[String],
    runtime: Option<&Runtime>,
    reporter: &mut Reporter<Out, Err>,
) -> ExitCode {
    match fixtures(arguments, runtime, reporter) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            reporter.error(&format!("rewrite-spike fixtures: {failure}"));
            ExitCode::from(FAILED)
        }
    }
}

/// Execute the corpus and compiler checks.
fn fixtures<Out: Write, Err: Write>(
    arguments: &[String],
    runtime: Option<&Runtime>,
    reporter: &mut Reporter<Out, Err>,
) -> Result<(), String> {
    let root = root_from(arguments)?;
    let env = runtime.ok_or_else(|| String::from("the runtime environment is unavailable"))?;
    let invocation = env.invocation()?;
    let mut executor = env.executor(&invocation);
    let report =
        spike_harness::fixture_run::run(&root, &mut executor).map_err(|error| error.to_string())?;
    reporter.text(&report.text);
    if report.passed {
        Ok(())
    } else {
        Err(report.reason)
    }
}

/// Read `--root` from `arguments`, defaulting to the corpus beside the manifest.
fn root_from(arguments: &[String]) -> Result<Utf8PathBuf, String> {
    let mut iterator = arguments.iter();
    while let Some(flag) = iterator.next() {
        if flag == "--root" {
            let Some(value) = iterator.next() else {
                return Err(String::from("`--root` needs a value"));
            };
            return Ok(Utf8PathBuf::from(value).join("fixtures"));
        }
    }
    default_root()
}

/// Return the fixture directory beside the spike's manifest.
fn default_root() -> Result<Utf8PathBuf, String> {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .map(|spike| spike.join("fixtures"))
        .ok_or_else(|| String::from("cannot locate the fixture directory"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_root_is_joined_with_fixtures() {
        let root = root_from(&[String::from("--root"), String::from("/spike")])
            .expect("the root must resolve");
        assert_eq!(
            root,
            Utf8PathBuf::from("/spike/fixtures"),
            "the root option names the spike directory, not the fixture directory"
        );
    }

    #[test]
    fn the_default_root_is_the_spike_fixture_directory() {
        let root = default_root().expect("the default root must resolve");
        assert!(
            root.ends_with("fixtures"),
            "the default must be `fixtures/`, got {root}"
        );
    }

    #[test]
    fn a_root_without_a_value_is_refused() {
        assert!(
            root_from(&[String::from("--root")]).is_err(),
            "a root flag without a value must be refused"
        );
    }
}
