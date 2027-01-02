//! Formatting gate: run the formatter over the rewritten copy.
//!
//! The gate records formatting-only differences as diagnostics without
//! failing the fixture, fails malformed Rust hard, and keeps the bounded
//! runner's cause when the formatter could not produce an exit status at all.

use spike_contract::SourceMap;

use crate::{
    profile::{CommandExecutor, FormatReport},
    report::GateOutcome,
    spike_error::HarnessError,
};

/// Step 9: run the formatter over the rewritten copy.
///
/// Formatting-only differences are recorded in the gate detail as diagnostics
/// and do not fail the fixture; malformed Rust is a hard failure.
///
/// # Errors
///
/// Returns a [`HarnessError`] when the formatter package cannot be written or
/// the formatter cannot be started. A bounded run without an exit status is
/// recorded as an inconclusive gate with its cause.
pub(super) fn gate_formatting<E: CommandExecutor>(
    executor: &mut E,
    fixture: &str,
    applied: &SourceMap,
) -> Result<Vec<GateOutcome>, HarnessError> {
    let report = executor.check_formatting(&format!("{fixture}-format"), applied)?;
    Ok(evaluate_formatting(&report))
}

/// Classify one formatter report into gate outcomes.
fn evaluate_formatting(report: &FormatReport) -> Vec<GateOutcome> {
    let Some(exit_code) = report.exit_code else {
        let detail = if report.stderr.trim().is_empty() {
            String::from("the formatter could not be run")
        } else {
            format!(
                "the formatter could not be run: {}",
                first_line(&report.stderr)
            )
        };
        return vec![GateOutcome::inconclusive("formatting", detail)];
    };
    if exit_code == 0 {
        return vec![GateOutcome::passed(
            "formatting",
            String::from("no formatting differences"),
        )];
    }
    if !report.stderr.trim().is_empty() {
        return vec![GateOutcome::failed(
            "formatting",
            format!("malformed Rust: {}", first_line(&report.stderr)),
        )];
    }
    if report.stdout.trim().is_empty() {
        return vec![GateOutcome::failed(
            "formatting",
            format!("the formatter exited {exit_code} without diagnostics"),
        )];
    }
    vec![
        GateOutcome::passed(
            "formatting",
            format!(
                "formatting-only differences recorded as diagnostics: {}",
                first_line(&report.stdout)
            ),
        )
        .with_note(String::from("formatting does not affect eligibility")),
    ]
}

/// Return the first line of `text`, trimmed.
fn first_line(text: &str) -> String { String::from(text.lines().next().unwrap_or_default().trim()) }

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a formatter report with the given fields.
    fn report(exit_code: Option<i32>, stdout: &str, stderr: &str) -> FormatReport {
        FormatReport {
            exit_code,
            stdout: String::from(stdout),
            stderr: String::from(stderr),
        }
    }

    #[test]
    fn a_bounded_runner_failure_keeps_its_cause() {
        let outcomes = evaluate_formatting(&report(
            None,
            "",
            "the command did not finish within the 3600-second deadline",
        ));
        let outcome = outcomes
            .first()
            .expect("one formatting gate outcome must be produced");
        assert_eq!(
            outcome.verdict,
            crate::report::Verdict::Inconclusive,
            "a missing exit code must be inconclusive"
        );
        assert!(
            outcome.detail.contains("the formatter could not be run")
                && outcome
                    .detail
                    .contains("the command did not finish within the 3600-second deadline"),
            "the inconclusive detail must keep the bounded runner cause, got `{}`",
            outcome.detail
        );
    }

    #[test]
    fn a_missing_exit_code_without_a_cause_still_reads_cleanly() {
        let outcomes = evaluate_formatting(&report(None, "", ""));
        let outcome = outcomes
            .first()
            .expect("one formatting gate outcome must be produced");
        assert_eq!(
            outcome.detail, "the formatter could not be run",
            "an absent cause must not leave a dangling separator"
        );
    }

    #[test]
    fn a_clean_exit_passes_and_malformed_rust_fails() {
        let clean = evaluate_formatting(&report(Some(0), "", ""));
        assert!(
            clean.first().is_some_and(GateOutcome::is_passed),
            "a zero exit must pass the formatting gate"
        );
        let malformed = evaluate_formatting(&report(Some(1), "", "error: expected `;`"));
        let outcome = malformed
            .first()
            .expect("one formatting gate outcome must be produced");
        assert_eq!(
            outcome.verdict,
            crate::report::Verdict::Failed,
            "a formatter error must fail the gate"
        );
        assert!(
            outcome
                .detail
                .contains("malformed Rust: error: expected `;`"),
            "the failure must name the malformed Rust, got `{}`",
            outcome.detail
        );
    }
}
