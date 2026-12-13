//! L2 and L2': witness existence and the least sound gate.
use vstd::prelude::*;
use super::*;

verus! {

// ---------------------------------------------------------------------------
// L2: a witness exists for every admitted subject
// ---------------------------------------------------------------------------

/// Build the witness used by L2: one method at the deny threshold, or none.
///
/// Every other method carries zero complexity; the first method alone reaches
/// the WMC deny threshold, so the witness is reportable whenever it is
/// non-empty while still matching phase one's method count.
///
/// The witness sets `lcom4 = 1` only for a *non-empty* subject (for zero
/// methods it uses `lcom4 = 0`). That is one admissible deep result, not a
/// claim about every subject: a type whose methods are all associated
/// functions has captured methods and LCOM4 zero, which `consistent_full`
/// permits. The witness picks 1 so that its reportability does not depend on
/// the LCOM4 deny threshold; existence is all L2 needs.
pub open spec fn l2_witness(thresholds: Thresholds, locs: Seq<nat>) -> Deep {
    Deep {
        methods: Seq::new(locs.len() as nat, |index: int| Method {
            cc: if index == 0 { thresholds.wmc_deny } else { 0 },
            loc: locs[index],
        }),
        lcom4: if locs.len() == 0 { 0 } else { 1 },
    }
}

/// The witness's method count matches phase one's.
pub proof fn lemma_l2_witness_len(thresholds: Thresholds, locs: Seq<nat>)
    ensures
        l2_witness(thresholds, locs).methods.len() == locs.len(),
{
}

/// The witness's line counts match phase one's.
pub proof fn lemma_l2_witness_locs(thresholds: Thresholds, locs: Seq<nat>)
    ensures
        forall|index: int|
            0 <= index < l2_witness(thresholds, locs).methods.len()
                ==> l2_witness(thresholds, locs).methods[index].loc == locs[index],
{
}

/// The witness satisfies the full consistency relation.
pub proof fn lemma_l2_witness_consistent(thresholds: Thresholds, locs: Seq<nat>)
    ensures
        consistent_full(PhaseOne { locs }, l2_witness(thresholds, locs)),
{
    lemma_l2_witness_len(thresholds, locs);
    lemma_l2_witness_locs(thresholds, locs);
    if locs.len() == 0 {
        assert(l2_witness(thresholds, locs).lcom4 == 0);
    }
}

/// The witness is reportable: its first method reaches the WMC deny threshold.
pub proof fn lemma_l2_witness_reportable(thresholds: Thresholds, locs: Seq<nat>)
    requires
        locs.len() >= 1,
    ensures
        spec_wmc(l2_witness(thresholds, locs).methods) >= thresholds.wmc_deny,
        spec_reportable(thresholds, l2_witness(thresholds, locs)),
{
    let witness = l2_witness(thresholds, locs);
    assert(witness.methods[0].cc == thresholds.wmc_deny);
    lemma_wmc_at_least_term(witness.methods, 0);
    assert(spec_wmc(witness.methods) >= thresholds.wmc_deny);
    assert(spec_reportable(thresholds, witness));
}

/// Every admitted subject has an admissible reportable deep result.
///
/// "Admissible" means it satisfies `consistent_full`; the lemma says nothing
/// about whether a particular adapter run produces this shape.
pub proof fn lemma_l2_witness(thresholds: Thresholds, phase_one: PhaseOne)
    requires
        spec_admits(thresholds, phase_one.locs.len()),
    ensures
        exists|deep: Deep|
            consistent_full(phase_one, deep) && spec_reportable(thresholds, deep),
{
    let witness = l2_witness(thresholds, phase_one.locs);
    lemma_l2_witness_consistent(thresholds, phase_one.locs);
    if phase_one.locs.len() > 0 {
        lemma_l2_witness_reportable(thresholds, phase_one.locs);
    } else {
        // The gate admitted a method-less subject, so a deny threshold is zero.
        lemma_wmc_empty();
        lemma_brain_count_empty(thresholds);
        assert(thresholds.wmc_deny == 0 || thresholds.brain_method_deny_count == 0);
        assert(spec_wmc(witness.methods) == 0);
        assert(spec_brain_count(thresholds, witness.methods) == 0);
        assert(spec_reportable(thresholds, witness));
    }
    assert(consistent_full(phase_one, witness) && spec_reportable(thresholds, witness));
}

// ---------------------------------------------------------------------------
// L2': leastness
// ---------------------------------------------------------------------------

/// A gate is sound when excluding a subject never loses a reportable finding.
pub open spec fn is_sound(gate: spec_fn(Thresholds, PhaseOne) -> bool) -> bool {
    forall|thresholds: Thresholds, phase_one: PhaseOne, deep: Deep|
        consistent_full(phase_one, deep) && !gate(thresholds, phase_one)
            ==> !spec_reportable(thresholds, deep)
}

/// No sound gate can exclude a subject this gate admits.
///
/// Proved from L2: an admitted subject always has an admissible reportable deep
/// result, so a gate that excluded it would break soundness.
pub proof fn lemma_l2_prime_least(
    gate: spec_fn(Thresholds, PhaseOne) -> bool,
    thresholds: Thresholds,
    phase_one: PhaseOne,
)
    requires
        is_sound(gate),
    ensures
        spec_admits(thresholds, phase_one.locs.len()) ==> gate(thresholds, phase_one),
{
    if spec_admits(thresholds, phase_one.locs.len()) {
        lemma_l2_witness(thresholds, phase_one);
        let deep = choose|deep: Deep|
            consistent_full(phase_one, deep) && spec_reportable(thresholds, deep);
        if !gate(thresholds, phase_one) {
            assert(!spec_reportable(thresholds, deep));
            assert(false);
        }
    }
}

// ---------------------------------------------------------------------------
// Non-vacuity: satisfiability witnesses
// ---------------------------------------------------------------------------

/// L1's antecedent is satisfiable at the default thresholds.
pub proof fn lemma_l1_antecedent_satisfiable()
    ensures
        !spec_admits(threshold_defaults(), 0),
        consistent_min(PhaseOne { locs: Seq::empty() }, Deep {
            methods: Seq::empty(),
            lcom4: 0,
        }),
{
}

/// L2's antecedent is satisfiable at one method.
pub proof fn lemma_l2_antecedent_satisfiable_one()
    ensures
        spec_admits(threshold_defaults(), 1),
{
}

/// L2's antecedent is satisfiable at zero methods under a zero deny threshold.
pub proof fn lemma_l2_antecedent_satisfiable_zero()
    ensures
        spec_admits(
            Thresholds { wmc_deny: 0, ..threshold_defaults() },
            0,
        ),
{
}

} // verus!
