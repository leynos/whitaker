//! Verus model for the `brain_trait` phase-one gate.
//!
//! The gate decides, from the trait's total method count alone, whether phase
//! two should walk its bodies and enumerate its declarations. The model
//! mirrors the shipped `evaluate_brain_trait` rules:
//!
//! - **Deny** when `method_count >= methods_deny`, regardless of complexity.
//! - **Warn** when `method_count >= methods_warn` and
//!   `default_cc_sum >= default_cc_warn`, simultaneously.
//! - **Pass** otherwise.
//!
//! Two properties are proved over unbounded method counts and complexity sums:
//!
//! - **Soundness.** A subject the gate excludes evaluates to `Pass` for every
//!   possible default-method complexity sum.
//! - **Gated-equals-unconditional.** Returning `Pass` on a skip and evaluating
//!   survivors equals evaluating every subject unconditionally.
//!
//! No claim of optimal filtering is made: the gate admits a subject whenever
//! its count already reaches either count threshold, and admission can still
//! yield `Pass` when the warn rule's complexity condition does not hold.
//!
//! The model is independent of the production code. A `#[path]` include would
//! need a trusted specification, which the repository's constraints forbid, so
//! the production `policy::gate::admits` mirrors `spec_admits` and an `rstest`
//! table plus generated comparisons pin the mirror against the shipped
//! evaluator.
//!
//! This proof says nothing about the HIR adapter, the capture sinks, or the
//! decomposition advice; those are covered by the policy, behaviour and UI
//! tests.

use vstd::prelude::*;

verus! {

/// The threshold configuration the gate and the rules read.
pub struct Thresholds {
    /// Total method count at or above which the warn rule's method condition
    /// is met.
    pub methods_warn: nat,
    /// Total method count at or above which the deny rule triggers.
    pub methods_deny: nat,
    /// Default method CC sum at or above which the warn rule's complexity
    /// condition is met.
    pub default_cc_warn: nat,
}

/// The three dispositions the shipped evaluator can return.
pub enum Disposition {
    /// Both the warn and deny rules fail.
    Pass,
    /// The deny rule fails and both warn conditions hold.
    Warn,
    /// The deny rule holds.
    Deny,
}

/// The shipped defaults: `methods_warn = 20`, `methods_deny = 30`,
/// `default_cc_warn = 40`.
pub open spec fn threshold_defaults() -> Thresholds {
    Thresholds { methods_warn: 20, methods_deny: 30, default_cc_warn: 40 }
}

/// The deny rule: total method count at or above `methods_deny`.
pub open spec fn spec_deny(thresholds: Thresholds, method_count: nat) -> bool {
    method_count >= thresholds.methods_deny
}

/// The warn rule: both warn conditions hold simultaneously.
pub open spec fn spec_warn(thresholds: Thresholds, method_count: nat, cc_sum: nat) -> bool {
    method_count >= thresholds.methods_warn && cc_sum >= thresholds.default_cc_warn
}

/// Full evaluation mirroring the shipped `evaluate_brain_trait`.
///
/// The deny rule is OR-based over its single condition and supersedes warn;
/// the warn rule is AND-based. No ordering between the thresholds is assumed.
pub open spec fn spec_evaluate(
    thresholds: Thresholds,
    method_count: nat,
    cc_sum: nat,
) -> Disposition {
    if spec_deny(thresholds, method_count) {
        Disposition::Deny
    } else if spec_warn(thresholds, method_count, cc_sum) {
        Disposition::Warn
    } else {
        Disposition::Pass
    }
}

/// The gate: admit a subject unless both count thresholds exclude it.
///
/// A subject is skipped only when `method_count < methods_warn` and
/// `method_count < methods_deny`; in that case neither the warn rule's count
/// condition nor the deny rule can hold for any complexity sum.
pub open spec fn spec_admits(thresholds: Thresholds, method_count: nat) -> bool {
    spec_admits_values(
        thresholds.methods_warn,
        thresholds.methods_deny,
        method_count,
    )
}

/// The gate guard as a predicate over plain values, so exec code can mirror it.
pub open spec fn spec_admits_values(
    methods_warn: nat,
    methods_deny: nat,
    method_count: nat,
) -> bool {
    method_count >= methods_warn || method_count >= methods_deny
}

/// Gated evaluation: a skipped subject returns `Pass`; a survivor evaluates
/// fully.
pub open spec fn spec_gated_evaluate(
    thresholds: Thresholds,
    method_count: nat,
    cc_sum: nat,
) -> Disposition {
    if spec_admits(thresholds, method_count) {
        spec_evaluate(thresholds, method_count, cc_sum)
    } else {
        Disposition::Pass
    }
}

/// The executable mirror of `spec_admits_values`.
///
/// This is labelled a mirror: it is evidence that the specification is
/// implementable over the plain `usize` values production supplies, not
/// evidence about the production function. The `rstest` table and generated
/// comparisons in `crates/brain_trait` bridge the two.
pub fn admits(
    methods_warn: usize,
    methods_deny: usize,
    method_count: usize,
) -> (result: bool)
    ensures
        result == spec_admits_values(
            methods_warn as nat,
            methods_deny as nat,
            method_count as nat,
        ),
{
    method_count >= methods_warn || method_count >= methods_deny
}

// ---------------------------------------------------------------------------
// L1: soundness of skipping
// ---------------------------------------------------------------------------

/// A skipped subject evaluates to `Pass` for every default-method CC sum.
///
/// By cases on the independent rules: the gate's negation gives both
/// `method_count < methods_warn` and `method_count < methods_deny`, so neither
/// the deny rule nor the warn rule's count condition can hold.
pub proof fn lemma_skip_is_always_pass(
    thresholds: Thresholds,
    method_count: nat,
    cc_sum: nat,
)
    requires
        !spec_admits(thresholds, method_count),
    ensures
        spec_evaluate(thresholds, method_count, cc_sum) == Disposition::Pass,
{
    assert(method_count < thresholds.methods_warn);
    assert(method_count < thresholds.methods_deny);
    assert(!spec_deny(thresholds, method_count));
    assert(!spec_warn(thresholds, method_count, cc_sum));
}

// ---------------------------------------------------------------------------
// L2: gated evaluation equals unconditional evaluation
// ---------------------------------------------------------------------------

/// Returning `Pass` on a skip and evaluating survivors equals evaluating every
/// subject unconditionally.
pub proof fn lemma_gated_equals_unconditional(
    thresholds: Thresholds,
    method_count: nat,
    cc_sum: nat,
)
    ensures
        spec_gated_evaluate(thresholds, method_count, cc_sum)
            == spec_evaluate(thresholds, method_count, cc_sum),
{
    if !spec_admits(thresholds, method_count) {
        lemma_skip_is_always_pass(thresholds, method_count, cc_sum);
    }
}

// ---------------------------------------------------------------------------
// Boundaries: zero, equal, reversed, and admissible-but-passing
// ---------------------------------------------------------------------------

/// Zero thresholds admit even a method-less subject and deny it.
pub proof fn lemma_zero_thresholds()
    ensures
        spec_admits(
            Thresholds { methods_warn: 0, methods_deny: 0, default_cc_warn: 0 },
            0,
        ),
        spec_evaluate(
            Thresholds { methods_warn: 0, methods_deny: 0, default_cc_warn: 0 },
            0,
            0,
        ) == Disposition::Deny,
{
}

/// With equal thresholds, one below is skipped as `Pass` and the boundary
/// itself is admitted and denied.
pub proof fn lemma_equal_thresholds(threshold: nat)
    requires
        threshold >= 1,
    ensures
        !spec_admits(
            Thresholds { methods_warn: threshold, methods_deny: threshold, default_cc_warn: 0 },
            (threshold - 1) as nat,
        ),
        spec_evaluate(
            Thresholds { methods_warn: threshold, methods_deny: threshold, default_cc_warn: 0 },
            (threshold - 1) as nat,
            100,
        ) == Disposition::Pass,
        spec_admits(
            Thresholds { methods_warn: threshold, methods_deny: threshold, default_cc_warn: 0 },
            threshold,
        ),
        spec_evaluate(
            Thresholds { methods_warn: threshold, methods_deny: threshold, default_cc_warn: 0 },
            threshold,
            0,
        ) == Disposition::Deny,
{
}

/// When the deny threshold is below the warn threshold, the deny boundary is
/// admitted and denied even though the warn count condition does not hold.
pub proof fn lemma_deny_below_warn(warn: nat, deny: nat)
    requires
        deny < warn,
    ensures
        spec_admits(
            Thresholds { methods_warn: warn, methods_deny: deny, default_cc_warn: 0 },
            deny,
        ),
        spec_evaluate(
            Thresholds { methods_warn: warn, methods_deny: deny, default_cc_warn: 0 },
            deny,
            0,
        ) == Disposition::Deny,
{
}

/// Admission does not imply a finding: at the default warn count with no
/// default complexity the subject is admitted and still passes.
pub proof fn lemma_admission_can_yield_pass()
    ensures
        spec_admits(threshold_defaults(), 20),
        spec_evaluate(threshold_defaults(), 20, 0) == Disposition::Pass,
{
}

/// Non-vacuity: at the default warn boundary with sufficient complexity the
/// subject is admitted and warns.
pub proof fn lemma_admission_can_yield_warn()
    ensures
        spec_admits(threshold_defaults(), 20),
        spec_evaluate(threshold_defaults(), 20, 40) == Disposition::Warn,
{
}

/// Non-vacuity: the default warn boundary's predecessor is skipped.
pub proof fn lemma_skip_witness()
    ensures
        !spec_admits(threshold_defaults(), 19),
{
}

mod faults;

/// Provide the entry point the Verus runner expects.
///
/// Verification is driven entirely by the proof functions and their
/// postconditions, so the executable body is deliberately empty.
fn main() {
}

} // verus!
