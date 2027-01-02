//! Unit tests for the determinism gate's report details.

use super::*;
use crate::spike_error::HarnessError;

#[test]
fn an_inconclusive_determinism_run_keeps_its_cause() {
    let error = HarnessError::CapExceeded {
        backend: String::from("double-flood"),
        stream: "stderr",
        cap: 65536,
    };
    let outcome = gate_determinism(&Determinism::Inconclusive { run: 4, error }, 100);
    assert_eq!(
        outcome.verdict,
        crate::report::Verdict::Inconclusive,
        "an infrastructure failure must be inconclusive"
    );
    assert!(
        outcome.detail.contains("run 4")
            && outcome.detail.contains("spike.harness.process.cap")
            && outcome
                .detail
                .contains("exceeded the 65536-byte cap on stderr"),
        "the detail must name the run, key, and cause, got `{}`",
        outcome.detail
    );
}

#[test]
fn a_100_run_agreement_has_no_evidential_note_and_101_does() {
    let agreed = |runs| Determinism::Agreed {
        runs,
        reference_bytes: vec![1, 2, 3],
        exit_status: String::from("exit status: 0"),
    };
    let evidential = gate_determinism(&agreed(EVIDENTIAL_RUNS), EVIDENTIAL_RUNS);
    assert!(
        evidential.is_passed() && evidential.note.is_empty(),
        "exactly 100 runs must pass without a caveat, got {evidential:?}"
    );
    let extended = gate_determinism(&agreed(EVIDENTIAL_RUNS + 1), EVIDENTIAL_RUNS + 1);
    assert!(
        extended.is_passed() && extended.note.contains("exactly 100 required"),
        "an extended run count must carry the exact-run caveat, got {extended:?}"
    );
}
