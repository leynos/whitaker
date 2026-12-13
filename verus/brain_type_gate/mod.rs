//! Verus model for the `brain_type` phase-one gate.
//!
//! The gate decides, from phase-one scalars alone, whether phase two should
//! capture a subject's method bodies. Two properties matter, and both are
//! proved here over unbounded method sequences:
//!
//! - **Soundness.** A subject the gate excludes is never reportable, whatever
//!   phase two would have measured.
//! - **Leastness.** No sound gate over phase-one scalars can exclude more than
//!   this one, *within this model and its `consistent_full` consistency
//!   relation*. This is the formal form of ADR 0015 capture rule 3's claim that
//!   no phase-one scalar bounds WMC: per-method complexity is unbounded, so a
//!   subject with one method can always turn out to be reportable. Leastness
//!   pins the gate over the model's states; whether the adapter captures a
//!   modelled deep result is a separate question answered by the bridge tests.
//!
//! The model is independent of the production code. A `#[path]` include would
//! need a trusted specification, which the repository's constraints forbid, so
//! the production `policy::gate::admits` mirrors `spec_admits` and an `rstest`
//! pins the mirror against a literal truth table.
//!
//! This proof says nothing about the HIR adapter, the capture sinks, or the
//! decomposition advice; those are covered by the policy and UI tests.

use vstd::prelude::*;

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// The threshold configuration the gate and the rules read.
pub open spec fn threshold_defaults() -> Thresholds {
    Thresholds {
        wmc_warn: 60,
        wmc_deny: 100,
        lcom4_warn: 2,
        lcom4_deny: 3,
        brain_method_deny_count: 2,
        brain_method_min_cc: 25,
        brain_method_min_loc: 80,
    }
}

/// The subset of a `[brain_type]` configuration the rules read.
pub struct Thresholds {
    /// WMC at or above which the warn rule's WMC condition is met.
    pub wmc_warn: nat,
    /// WMC at or above which the deny rule triggers.
    pub wmc_deny: nat,
    /// LCOM4 at or above which the warn rule's cohesion condition is met.
    pub lcom4_warn: nat,
    /// LCOM4 at or above which the deny rule triggers.
    pub lcom4_deny: nat,
    /// Brain method count at or above which the deny rule triggers.
    pub brain_method_deny_count: nat,
    /// Cognitive complexity at or above which a method is a brain method.
    pub brain_method_min_cc: nat,
    /// Line count at or above which a method is a brain method.
    pub brain_method_min_loc: nat,
}

/// One measured method.
pub struct Method {
    /// The method's Sonar cognitive complexity.
    pub cc: nat,
    /// The method's physical line count; zero when the span cannot be measured.
    pub loc: nat,
}

/// What phase one knows about a subject.
pub struct PhaseOne {
    /// The line count of each recorded method, in definition-index order.
    pub locs: Seq<nat>,
}

/// What phase two measures for a subject.
pub struct Deep {
    /// The captured methods, in definition-index order.
    pub methods: Seq<Method>,
    /// The LCOM4 connected-component count over receiver methods.
    pub lcom4: nat,
}

/// The association phase one and phase two must share at minimum.
pub open spec fn consistent_min(phase_one: PhaseOne, deep: Deep) -> bool {
    deep.methods.len() == phase_one.locs.len()
        && (deep.methods.len() == 0 ==> deep.lcom4 == 0)
}

/// The association an admissible phase-two result satisfies.
///
/// A recorded line count may be zero: `line_count` returns zero for a dummy or
/// cross-file span, which only leaves the method below the brain-method length
/// condition when that threshold is positive; a zero `brain_method_min_loc`
/// admits it. LCOM4 ranges from zero (no receiver methods) to the method count,
/// so a non-empty subject is not required to have a component.
pub open spec fn consistent_full(phase_one: PhaseOne, deep: Deep) -> bool {
    &&& consistent_min(phase_one, deep)
    &&& forall|index: int|
        0 <= index < deep.methods.len() ==> deep.methods[index].loc == phase_one.locs[index]
    &&& deep.lcom4 <= deep.methods.len()
    // A type whose methods are all associated functions has captured methods
    // but no LCOM4 nodes, so LCOM4 may be zero whenever methods were captured;
    // only `consistent_min` forbids it for a method-less subject.
}

/// Weighted methods count: the sum of the captured complexities.
pub open spec fn spec_wmc(methods: Seq<Method>) -> nat
    decreases methods.len(),
{
    if methods.len() == 0 {
        0
    } else {
        methods[0].cc + spec_wmc(methods.subrange(1, methods.len() as int))
    }
}

/// The number of captured methods that are brain methods.
pub open spec fn spec_brain_count(thresholds: Thresholds, methods: Seq<Method>) -> nat
    decreases methods.len(),
{
    if methods.len() == 0 {
        0
    } else {
        (if is_brain_method(thresholds, methods[0]) {
            1nat
        } else {
            0nat
        }) + spec_brain_count(thresholds, methods.subrange(1, methods.len() as int))
    }
}

/// Whether one captured method is a brain method.
pub open spec fn is_brain_method(thresholds: Thresholds, method: Method) -> bool {
    method.cc >= thresholds.brain_method_min_cc && method.loc >= thresholds.brain_method_min_loc
}

/// The shipped warn rule: all three warn conditions hold.
pub open spec fn spec_warn(thresholds: Thresholds, deep: Deep) -> bool {
    spec_wmc(deep.methods) >= thresholds.wmc_warn
        && spec_brain_count(thresholds, deep.methods) >= 1
        && deep.lcom4 >= thresholds.lcom4_warn
}

/// The shipped deny rule: any deny condition holds.
pub open spec fn spec_deny(thresholds: Thresholds, deep: Deep) -> bool {
    spec_wmc(deep.methods) >= thresholds.wmc_deny
        || spec_brain_count(thresholds, deep.methods) >= thresholds.brain_method_deny_count
        || deep.lcom4 >= thresholds.lcom4_deny
}

/// Reportability under Decision 3.
///
/// The lint reports when the warn rule holds, or when any deny condition other
/// than low cohesion alone holds. Low cohesion escalates a reportable subject;
/// it never creates one, which is why there is no `lcom4_deny` disjunct here.
pub open spec fn spec_reportable(thresholds: Thresholds, deep: Deep) -> bool {
    spec_warn(thresholds, deep)
        || spec_wmc(deep.methods) >= thresholds.wmc_deny
        || spec_brain_count(thresholds, deep.methods) >= thresholds.brain_method_deny_count
}

/// The gate: capture a subject with at least one method, or when a deny
/// threshold is already satisfied by zero.
pub open spec fn spec_admits(thresholds: Thresholds, method_count: nat) -> bool {
    spec_admits_values(
        thresholds.wmc_deny,
        thresholds.brain_method_deny_count,
        method_count,
    )
}

/// The gate guard as a predicate over plain values, so exec code can mirror it.
pub open spec fn spec_admits_values(
    wmc_deny: nat,
    brain_method_deny_count: nat,
    method_count: nat,
) -> bool {
    method_count > 0nat || wmc_deny == 0nat || brain_method_deny_count == 0nat
}

/// The executable mirror of `spec_admits_values`.
///
/// This is labelled a mirror: it is evidence that the specification is
/// implementable over the plain values the driver supplies (`u64` thresholds
/// and a `usize` method count), not evidence about the production function.
pub fn admits(
    wmc_deny: u64,
    brain_method_deny_count: u64,
    method_count: usize,
) -> (result: bool)
    ensures
        result == spec_admits_values(
            wmc_deny as nat,
            brain_method_deny_count as nat,
            method_count as nat,
        ),
{
    method_count > 0 || wmc_deny == 0 || brain_method_deny_count == 0
}

// ---------------------------------------------------------------------------
// Supporting lemmas
// ---------------------------------------------------------------------------

/// A sum over an empty sequence is zero.
pub proof fn lemma_wmc_empty()
    ensures
        spec_wmc(Seq::<Method>::empty()) == 0,
{
}

/// A brain method count over an empty sequence is zero.
pub proof fn lemma_brain_count_empty(thresholds: Thresholds)
    ensures
        spec_brain_count(thresholds, Seq::<Method>::empty()) == 0,
{
}

/// A sum over one method is that method's complexity.
pub proof fn lemma_wmc_singleton(method: Method)
    ensures
        spec_wmc(seq![method]) == method.cc,
{
    assert(spec_wmc(seq![method]) == method.cc) by (compute);
}

/// A brain method count over one method is zero or one.
pub proof fn lemma_brain_count_singleton(thresholds: Thresholds, method: Method)
    ensures
        spec_brain_count(thresholds, seq![method]) == (if is_brain_method(thresholds, method) {
            1nat
        } else {
            0nat
        }),
{
    assert(spec_brain_count(thresholds, seq![method]) == (if is_brain_method(
        thresholds,
        method,
    ) {
        1nat
    } else {
        0nat
    })) by (compute);
}

/// A sum over naturals is at least any one of its terms.
pub proof fn lemma_wmc_at_least_term(methods: Seq<Method>, index: int)
    requires
        0 <= index < methods.len(),
    ensures
        spec_wmc(methods) >= methods[index].cc,
    decreases methods.len(),
{
    if methods.len() == 1 {
        assert(methods.subrange(1, 1) =~= Seq::<Method>::empty());
        lemma_wmc_empty();
        assert(spec_wmc(methods) == methods[0].cc);
    } else if index == 0 {
        assert(spec_wmc(methods) == methods[0].cc + spec_wmc(methods.subrange(1, methods.len() as int)));
    } else {
        lemma_wmc_at_least_term(
            methods.subrange(1, methods.len() as int),
            index - 1,
        );
        assert(spec_wmc(methods) == methods[0].cc + spec_wmc(methods.subrange(1, methods.len() as int)));
    }
}

/// Full consistency implies minimal consistency.
pub proof fn lemma_full_implies_min(phase_one: PhaseOne, deep: Deep)
    requires
        consistent_full(phase_one, deep),
    ensures
        consistent_min(phase_one, deep),
{
}

// ---------------------------------------------------------------------------
// L1: soundness
// ---------------------------------------------------------------------------

/// An excluded subject is never reportable.
///
/// Stated over the weaker relation so it holds for every deep result phase one
/// could be paired with, not only the realistic ones.
pub proof fn lemma_l1_soundness(thresholds: Thresholds, phase_one: PhaseOne, deep: Deep)
    requires
        consistent_min(phase_one, deep),
        !spec_admits(thresholds, phase_one.locs.len()),
    ensures
        !spec_reportable(thresholds, deep),
{
    // The gate excluded the subject, so it has no methods and both deny
    // thresholds reachable by a method-free subject are positive.
    assert(phase_one.locs.len() == 0);
    assert(thresholds.wmc_deny > 0);
    assert(thresholds.brain_method_deny_count > 0);
    assert(deep.methods.len() == 0);
    lemma_wmc_empty();
    lemma_brain_count_empty(thresholds);
    assert(spec_wmc(deep.methods) == 0);
    assert(spec_brain_count(thresholds, deep.methods) == 0);
    assert(!spec_warn(thresholds, deep));
    assert(!spec_reportable(thresholds, deep));
}

mod faults;

mod l2;

/// Provide the entry point the Verus runner expects.
///
/// Verification is driven entirely by the proof functions and their
/// postconditions, so the executable body is deliberately empty.
fn main() {
}

} // verus!
