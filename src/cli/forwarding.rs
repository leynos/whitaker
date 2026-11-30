//! The legacy route: forwarding every argument to `cargo dylint`.
//!
//! The compatibility route keeps its arguments, its order, and the child's exit
//! status exactly as they were before `whitaker check` existed. The one
//! addition is a notice when the route carries `--all`, because the same
//! spelling selects the workspace in `whitaker check` and loads every lint
//! library here; `-q` suppresses the notice like every other Whitaker
//! diagnostic.

use std::{
    ffi::{OsStr, OsString},
    io::Write,
};

use crate::{
    adapters::telemetry::{self, DiagnosticStream},
    cli::{diagnostic_settings, exit::Outcome},
    ports::{CliError, Services},
};

/// Forwards legacy lint arguments to cargo-dylint and preserves its status.
///
/// The legacy route keeps its arguments and exit status unchanged. When its
/// own arguments — those before the `--` that introduces driver arguments —
/// carry `--all`, a notice names the difference from `whitaker check --all`:
/// here the flag loads every lint library, while in `check` it is Cargo's
/// workspace alias. `-q` suppresses the notice like every other Whitaker
/// diagnostic.
pub(super) fn forward_arguments(
    raw: &[OsString],
    services: &Services<'_>,
    stderr: &mut dyn Write,
) -> Outcome {
    let arguments: Vec<OsString> = raw.iter().skip(1).cloned().collect();
    announce_legacy_all(raw, &arguments, stderr);
    match services.lint_runner.forward(&arguments, stderr) {
        Ok(code) => Outcome::Forwarded(code),
        Err(error) => print_cli_error(&error, stderr),
    }
}

/// Name the selection difference when the legacy route carries `--all`.
fn announce_legacy_all(raw: &[OsString], arguments: &[OsString], stderr: &mut dyn Write) {
    if !should_announce_legacy_all(raw, arguments) {
        return;
    }
    write_legacy_notice(stderr);
}

/// Report whether the notice is wanted: a legacy `--all` and no `-q`.
fn should_announce_legacy_all(raw: &[OsString], arguments: &[OsString]) -> bool {
    !diagnostic_settings(raw).quiet && forwards_all(arguments)
}

/// Write the legacy notice, tolerating a closed diagnostic stream.
fn write_legacy_notice(stderr: &mut dyn Write) {
    if let Err(error) = writeln!(stderr, "{LEGACY_ALL_NOTICE}") {
        tracing::error!(%error, "failed to write the legacy --all notice");
    }
}

/// The notice the legacy route prints when it carries `--all`.
pub const LEGACY_ALL_NOTICE: &str = concat!(
    "warning: legacy `whitaker --all` loads every lint library; ",
    "`whitaker check --all` selects the whole workspace"
);

/// Write an operational CLI error and return its failure outcome.
///
/// A failed write cannot change the outcome, because the command has already
/// failed. It is still reported through `tracing` and counted as a failed
/// diagnostic so a broken stream is visible rather than silently discarded.
pub(super) fn print_cli_error(error: &CliError, stderr: &mut dyn Write) -> Outcome {
    let written = writeln!(stderr, "{error}");
    if let Err(source) = &written {
        tracing::error!(%source, "failed to write the CLI error to stderr");
    }
    telemetry::record_diagnostic_write(DiagnosticStream::Stderr, written.is_ok());
    Outcome::OperationalFailure
}

/// Report whether the forwarded arguments contain the `--all` spelling.
///
/// Only the arguments before the first `--` are Dylint's own. Dylint appends
/// everything after it to the `cargo check` it runs, so a `--all` there is
/// Cargo's workspace alias for that child rather than the lint-selection flag
/// this notice describes; it is not the legacy route's `--all` and must not
/// trigger the notice.
fn forwards_all(arguments: &[OsString]) -> bool {
    let is_separator = |argument: &OsString| argument == OsStr::new("--");
    arguments
        .iter()
        .take_while(|argument| !is_separator(argument))
        .any(|argument| argument == OsStr::new("--all"))
}

#[cfg(test)]
mod tests {
    //! The notice's trigger, independent of any subprocess.

    use std::{ffi::OsString, io};

    use rstest::rstest;

    use super::{forwards_all, print_cli_error};
    use crate::{cli::exit::Outcome, ports::CliError};

    /// A stream that refuses every write, standing in for a closed stderr.
    struct FailingWriter;

    impl io::Write for FailingWriter {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("stderr is closed"))
        }

        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    /// A failed diagnostic cannot mask the failure it was describing.
    #[test]
    fn a_failing_diagnostic_stream_still_reports_operational_failure() {
        let error = CliError::Inventory {
            message: "the inventory is unavailable".to_owned(),
        };
        let mut stderr = FailingWriter;

        assert_eq!(
            print_cli_error(&error, &mut stderr),
            Outcome::OperationalFailure,
            "the command has already failed, so a lost diagnostic cannot change the outcome"
        );
    }

    /// Recognize only the exact `--all` spelling on Dylint's side.
    #[rstest]
    #[case::all(&["--all"], true)]
    #[case::before_separator(&["--all", "--", "--all"], true)]
    #[case::after_separator(&["--", "--all"], false)]
    #[case::all_targets(&["--all-targets"], false)]
    #[case::all_features(&["--all-features"], false)]
    #[case::none(&[], false)]
    fn the_legacy_notice_triggers_on_cargo_s_all(#[case] raw: &[&str], #[case] expected: bool) {
        let arguments: Vec<OsString> = raw.iter().map(OsString::from).collect();

        assert_eq!(forwards_all(&arguments), expected, "arguments {raw:?}");
    }
}
