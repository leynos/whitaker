//! Seeded faults: negative controls for L1 and L2'.
use vstd::prelude::*;
use crate::l2::is_sound;
use super::*;

verus! {

// ---------------------------------------------------------------------------
// Non-vacuity: seeded faults
// ---------------------------------------------------------------------------

/// Fault (a): dropping `wmc_deny == 0` from the gate breaks L1.
pub open spec fn faulty_gate_drop_zero_wmc(thresholds: Thresholds, method_count: nat) -> bool {
    method_count > 0 || thresholds.brain_method_deny_count == 0
}

/// The dropped-zero gate admits nothing for a method-less subject with a zero
/// WMC threshold, which L1 forbids.
pub proof fn lemma_fault_a_breaks_l1()
    ensures
        !faulty_gate_drop_zero_wmc(Thresholds { wmc_deny: 0, ..threshold_defaults() }, 0),
        spec_reportable(Thresholds { wmc_deny: 0, ..threshold_defaults() }, Deep {
            methods: Seq::empty(),
            lcom4: 0,
        }),
{
    lemma_wmc_empty();
    lemma_brain_count_empty(threshold_defaults());
    assert(spec_wmc(Seq::<Method>::empty()) == 0);
    assert(spec_reportable(
        Thresholds { wmc_deny: 0, ..threshold_defaults() },
        Deep { methods: Seq::empty(), lcom4: 0 },
    )) by (compute);
}

/// Fault (a′): dropping the zero-brain-method-count condition breaks L1.
///
/// This is the plan's fault (a); `faulty_gate_drop_zero_wmc` is its symmetric
/// WMC counterpart.
pub open spec fn faulty_gate_drop_zero_brain(thresholds: Thresholds, method_count: nat) -> bool {
    method_count > 0 || thresholds.wmc_deny == 0
}

/// The dropped-brain-zero gate excludes a method-less subject that a zero
/// brain-method deny count makes reportable.
pub proof fn lemma_fault_a_brain_breaks_l1()
    ensures
        !faulty_gate_drop_zero_brain(
            Thresholds { brain_method_deny_count: 0, ..threshold_defaults() },
            0,
        ),
        spec_reportable(
            Thresholds { brain_method_deny_count: 0, ..threshold_defaults() },
            Deep { methods: Seq::empty(), lcom4: 0 },
        ),
{
    let thresholds = Thresholds { brain_method_deny_count: 0, ..threshold_defaults() };
    lemma_wmc_empty();
    lemma_brain_count_empty(thresholds);
    assert(spec_wmc(Seq::<Method>::empty()) == 0);
    assert(spec_brain_count(thresholds, Seq::<Method>::empty()) == 0);
    assert(spec_brain_count(thresholds, Seq::<Method>::empty()) >= thresholds.brain_method_deny_count);
    assert(spec_reportable(thresholds, Deep { methods: Seq::empty(), lcom4: 0 }));
}

/// Fault (b): requiring two methods breaks L1 at one method.
pub open spec fn faulty_gate_two_methods(thresholds: Thresholds, method_count: nat) -> bool {
    method_count > 1 || thresholds.wmc_deny == 0 || thresholds.brain_method_deny_count == 0
}

/// One method at the deny threshold is reportable but the fault excludes it.
pub proof fn lemma_fault_b_breaks_l1()
    ensures
        !faulty_gate_two_methods(threshold_defaults(), 1),
        spec_reportable(
            threshold_defaults(),
            Deep {
                methods: seq![Method { cc: 100, loc: 10 }],
                lcom4: 1,
            },
        ),
{
    lemma_wmc_singleton(Method { cc: 100, loc: 10 });
    assert(spec_wmc(seq![Method { cc: 100, loc: 10 }]) == 100);
    assert(spec_reportable(
        threshold_defaults(),
        Deep { methods: seq![Method { cc: 100, loc: 10 }], lcom4: 1 },
    ));
}

/// Fault (c): a LOC tripwire breaks L1, because short methods can sum past the
/// WMC deny threshold without any one of them being long.
pub open spec fn faulty_gate_loc_tripwire(thresholds: Thresholds, phase_one: PhaseOne) -> bool {
    max_loc(phase_one.locs) >= thresholds.brain_method_min_loc
        || thresholds.wmc_deny == 0
        || thresholds.brain_method_deny_count == 0
}

/// The largest recorded line count, or zero when nothing was recorded.
///
/// A recursive maximum keeps the tripwire quantifier-free so the seeded-fault
/// obligation stays cheap to check.
pub open spec fn max_loc(locs: Seq<nat>) -> nat
    decreases locs.len(),
{
    if locs.len() == 0 {
        0
    } else {
        max_of(locs[0], max_loc(locs.subrange(1, locs.len() as int)))
    }
}

/// The larger of two line counts.
pub open spec fn max_of(left: nat, right: nat) -> nat {
    if left >= right { left } else { right }
}

/// Two short, complex methods are reportable but the tripwire excludes them.
pub proof fn lemma_fault_c_breaks_l1()
    ensures
        !faulty_gate_loc_tripwire(
            threshold_defaults(),
            PhaseOne { locs: seq![10, 10] },
        ),
        spec_reportable(
            threshold_defaults(),
            Deep {
                methods: seq![
                    Method { cc: 60, loc: 10 },
                    Method { cc: 60, loc: 10 },
                ],
                lcom4: 1,
            },
        ),
{
    assert(max_loc(seq![10nat, 10nat]) == 10nat) by (compute);
    assert(!faulty_gate_loc_tripwire(
        threshold_defaults(),
        PhaseOne { locs: seq![10, 10] },
    )) by (compute);
    assert(spec_wmc(seq![Method { cc: 60, loc: 10 }, Method { cc: 60, loc: 10 }]) == 120)
        by (compute);
}

/// Fault (d): a gate that admits everything is sound but not least.
pub open spec fn faulty_gate_admit_all(thresholds: Thresholds, phase_one: PhaseOne) -> bool {
    true
}

/// The admit-all gate is sound yet admits a subject `spec_admits` excludes.
///
/// L2′ is a one-way implication: every sound gate must admit every subject
/// `spec_admits` admits. Admit-all satisfies it trivially, so the lemma shows
/// that L2′ alone does not pin the gate to equality; the empty subject at the
/// default thresholds is the witness that admit-all is strictly less
/// selective. L1 supplies the soundness half for the chosen gate; it does not
/// prove the converse implication either.
pub proof fn lemma_fault_d_admits_unreportable()
    ensures
        is_sound(|thresholds: Thresholds, phase_one: PhaseOne| faulty_gate_admit_all(
            thresholds, phase_one,
        )),
        !spec_admits(threshold_defaults(), 0),
        faulty_gate_admit_all(threshold_defaults(), PhaseOne { locs: seq![] }),
{
    assert(!spec_admits(threshold_defaults(), 0)) by (compute);
}

/// Fault (e): dropping `brain_count >= 1` from the warn rule breaks L1.
pub open spec fn faulty_warn_without_brain_count(thresholds: Thresholds, deep: Deep) -> bool {
    spec_wmc(deep.methods) >= thresholds.wmc_warn && deep.lcom4 >= thresholds.lcom4_warn
}

/// With zero WMC and LCOM4 warn thresholds, the fault reports an empty subject
/// while the sound gate excludes it.
pub proof fn lemma_fault_e_breaks_l1()
    ensures
        spec_reportable(
            Thresholds { wmc_warn: 0, lcom4_warn: 0, ..threshold_defaults() },
            Deep { methods: Seq::empty(), lcom4: 0 },
        ) == false,
        faulty_warn_without_brain_count(
            Thresholds { wmc_warn: 0, lcom4_warn: 0, ..threshold_defaults() },
            Deep { methods: Seq::empty(), lcom4: 0 },
        ),
        // The sound gate must exclude the very subject the fault reports,
        // otherwise the empty subject would witness no L1 violation.
        !spec_admits(
            Thresholds { wmc_warn: 0, lcom4_warn: 0, ..threshold_defaults() },
            0,
        ),
        consistent_min(
            PhaseOne { locs: seq![] },
            Deep { methods: Seq::empty(), lcom4: 0 },
        ),
{
    lemma_wmc_empty();
    lemma_brain_count_empty(threshold_defaults());
    assert(!spec_admits(
        Thresholds { wmc_warn: 0, lcom4_warn: 0, ..threshold_defaults() },
        0,
    )) by (compute);
    assert(consistent_min(
        PhaseOne { locs: seq![] },
        Deep { methods: Seq::empty(), lcom4: 0 },
    )) by (compute);
}

} // verus!
