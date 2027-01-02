//! Seeded faults: negative controls for the `brain_trait` gate proof.
//!
//! Each faulty gate is a plausible weakening of `spec_admits`. A witness
//! subject is shown to be excluded by the fault while the evaluator assigns a
//! non-`Pass` disposition, so soundness fails for that gate. The production
//! mutation controls recorded in the ExecPlan verify the same two faults
//! against the real predicate and bridge tests.

use vstd::prelude::*;
use super::*;

verus! {

// ---------------------------------------------------------------------------
// Non-vacuity: seeded faults
// ---------------------------------------------------------------------------

/// Fault (a): dropping admission via `methods_deny` from the gate.
///
/// This is the plan's first mutation control: the gate becomes
/// `method_count >= methods_warn` only.
pub open spec fn faulty_gate_drop_deny(thresholds: Thresholds, method_count: nat) -> bool {
    method_count >= thresholds.methods_warn
}

/// When the deny threshold is below the warn threshold, the dropped-deny gate
/// excludes a subject the evaluator denies.
pub proof fn lemma_fault_a_drop_deny_breaks_soundness()
    ensures
        !faulty_gate_drop_deny(
            Thresholds { methods_warn: 40, methods_deny: 10, default_cc_warn: 40 },
            10,
        ),
        spec_evaluate(
            Thresholds { methods_warn: 40, methods_deny: 10, default_cc_warn: 40 },
            10,
            0,
        ) == Disposition::Deny,
{
}

/// Fault (a′): dropping admission via `methods_warn` from the gate.
///
/// The symmetric counterpart: the gate becomes `method_count >= methods_deny`
/// only, excluding a warned subject below the deny threshold.
pub open spec fn faulty_gate_drop_warn(thresholds: Thresholds, method_count: nat) -> bool {
    method_count >= thresholds.methods_deny
}

/// The dropped-warn gate excludes a subject at the default warn boundary that
/// the evaluator warns on.
pub proof fn lemma_fault_a_drop_warn_breaks_soundness()
    ensures
        !faulty_gate_drop_warn(threshold_defaults(), 20),
        spec_evaluate(threshold_defaults(), 20, 40) == Disposition::Warn,
{
}

/// Fault (b): changing the inclusive boundary to strict in the gate.
///
/// This is the plan's second mutation control: both comparisons become `>`.
pub open spec fn faulty_gate_strict_boundary(thresholds: Thresholds, method_count: nat) -> bool {
    method_count > thresholds.methods_warn || method_count > thresholds.methods_deny
}

/// At the default warn boundary the strict gate excludes a warned subject.
pub proof fn lemma_fault_b_strict_boundary_breaks_soundness()
    ensures
        !faulty_gate_strict_boundary(threshold_defaults(), 20),
        spec_evaluate(threshold_defaults(), 20, 40) == Disposition::Warn,
{
}

/// Fault (c): a gate that admits everything is sound, so soundness alone does
/// not pin the gate to equality with `spec_admits`.
pub open spec fn faulty_gate_admit_all(thresholds: Thresholds, method_count: nat) -> bool { true }

/// The admit-all gate satisfies the soundness implication (it excludes
/// nothing) yet still admits a subject the sound gate excludes.
pub proof fn lemma_fault_c_admit_all_is_sound_but_not_pinned()
    ensures
        (forall|thresholds: Thresholds, method_count: nat, cc_sum: nat|
            !faulty_gate_admit_all(thresholds, method_count)
                ==> spec_evaluate(thresholds, method_count, cc_sum) == Disposition::Pass),
        faulty_gate_admit_all(threshold_defaults(), 0),
        !spec_admits(threshold_defaults(), 0),
{
}

} // verus!
