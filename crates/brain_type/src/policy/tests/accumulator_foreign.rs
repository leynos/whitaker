//! Foreign-reach accumulation across a subject's methods.
//!
//! Split from the main accumulator tests so each file stays under the module
//! line cap. The fixtures are shared through `super::tests`.

use pretty_assertions::assert_eq;

use super::{
    SubjectAccumulator,
    tests::{Recording, declare, low_settings},
};
use crate::policy::PhaseOneMethod;

/// Check foreign references accumulate across a subject's methods.
#[test]
fn foreign_references_accumulate_across_methods() {
    let mut accumulator = SubjectAccumulator::new();
    declare(&mut accumulator, 0, "Parser");
    {
        let record = accumulator.record(0);
        record.add_method(PhaseOneMethod::new(1, "parse_all", 96, true));
        record.add_method(PhaseOneMethod::new(2, "emit", 10, true));
    }
    // Each method contributes its own reference, so the metric is their union.
    let mut capture = Recording::new(|_| 25)
        .with_foreign_for("parse_all", "std::fs")
        .with_foreign_for("emit", "serde::json");
    let findings = accumulator.finalize(&low_settings(), &mut capture);
    let finding = findings.findings().first().expect("Parser warns");
    assert_eq!(
        finding.metrics.foreign_reach(),
        2,
        "references from both methods accumulate into the subject's reach"
    );
}
