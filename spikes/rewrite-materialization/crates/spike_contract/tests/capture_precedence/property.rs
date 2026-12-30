//! The multi-fault property: the highest-precedence injected fault wins.

use proptest::{prelude::*, strategy::ValueTree};
use spike_contract::{ByteRange, ExpansionProvenance, SpikeIntent};

use super::fixtures::{
    capture_at,
    capture_at_mut,
    digest_of,
    error_for,
    file_at_mut,
    name,
    prefix_digest,
    valid_intent,
};

/// One fault injected into a valid intent, tagged with the key it must produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum InjectedFault {
    StaleSnippet,
    StaleFile,
    ReversedRange,
    MacroExpansion,
    UndeclaredRole,
    DuplicateName,
}

impl InjectedFault {
    /// Return the diagnostic key this fault must produce.
    const fn key(self) -> &'static str {
        match self {
            Self::StaleSnippet => "spike.capture.stale.snippet",
            Self::StaleFile => "spike.capture.stale.file",
            Self::ReversedRange => "spike.capture.range.invalid",
            Self::MacroExpansion => "spike.capture.macro.expansion_only",
            Self::UndeclaredRole => "spike.intent.capture.undeclared_role",
            Self::DuplicateName => "spike.intent.capture.duplicate_name",
        }
    }

    /// Return a precedence rank; a lower rank must win when both are present.
    const fn rank(self) -> u8 {
        match self {
            // Structure faults are phase one.
            Self::DuplicateName => 0,
            Self::UndeclaredRole => 1,
            // Capture faults are phase two, in the documented order:
            // provenance, file digest, range, snippet digest.
            Self::MacroExpansion => 2,
            Self::StaleFile => 3,
            Self::ReversedRange => 4,
            Self::StaleSnippet => 5,
        }
    }

    /// Apply this fault to `intent`. Faults are built to not interfere.
    fn apply(self, intent: &mut SpikeIntent) {
        match self {
            Self::StaleSnippet => capture_at_mut(intent, 0).snippet_sha256 = digest_of("wrong"),
            Self::StaleFile => {
                // Keep the intent self-consistent so only the source
                // comparison fails, then put the same stale digest on every
                // capture so no capture can pass the file check early.
                let stale = digest_of("a different source");
                file_at_mut(intent, 0).base_file_sha256 = stale;
                for capture in &mut intent.captures {
                    capture.base_file_sha256 = stale;
                }
            }
            Self::ReversedRange => capture_at_mut(intent, 0).range = ByteRange::new(9, 2),
            Self::MacroExpansion => {
                capture_at_mut(intent, 0).expansion = ExpansionProvenance::MacroExpansionOnly;
            }
            // An undeclared role keeps every count intact by renaming a use
            // into a role the schema does not know.
            // Renaming `use.0` to a role the schema does not know keeps the
            // indices dense within their own (unknown) role.
            Self::UndeclaredRole => capture_at_mut(intent, 0).name = name("uses.0"),
            Self::DuplicateName => {
                // Capture 2 is `use.1`; renaming it to `use.0` duplicates the
                // name capture 1 already holds.
                let mut copy = capture_at(intent, 2).clone();
                copy.name = name("use.0");
                copy.range = ByteRange::new(0, 5);
                copy.snippet_sha256 = prefix_digest(5);
                *capture_at_mut(intent, 2) = copy;
            }
        }
    }
}

/// The fault list as a proptest strategy over distinct entries.
pub(super) fn fault_set() -> impl Strategy<Value = Vec<InjectedFault>> {
    let all = [
        InjectedFault::StaleSnippet,
        InjectedFault::StaleFile,
        InjectedFault::ReversedRange,
        InjectedFault::MacroExpansion,
        InjectedFault::UndeclaredRole,
        InjectedFault::DuplicateName,
    ];
    proptest::sample::subsequence(all.to_vec(), 1..=3)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Injecting one to three non-interfering faults must report the one with
    /// the highest precedence, whatever order they were injected in.
    #[test]
    fn the_highest_precedence_fault_is_reported(faults in fault_set()) {
        let mut intent = valid_intent();
        for fault in &faults {
            fault.apply(&mut intent);
        }
        let expected = faults
            .iter()
            .min_by_key(|fault| fault.rank())
            .expect("the strategy yields at least one fault");
        let error = error_for(&intent);
        prop_assert_eq!(
            error.diagnostic_key(),
            expected.key(),
            "faults {:?} must report the highest-precedence one",
            faults
        );
    }
}

#[test]
fn the_property_covers_every_fault_class() {
    // A property that never generates a class is vacuous for it. This drives
    // the generator by hand with a fixed seed and counts what it produced.
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut seen = std::collections::BTreeSet::new();
    let strategy = fault_set();
    for _ in 0..64 {
        let faults = strategy
            .new_tree(&mut runner)
            .expect("the strategy must generate a tree")
            .current();
        seen.extend(faults);
    }
    assert_eq!(
        seen.len(),
        6,
        "every fault class must be generated at least once, saw {seen:?}"
    );
}

#[test]
fn a_stale_file_digest_outranks_a_reversed_range() {
    // The file-digest check precedes range validation. A swap of the two
    // checks must fail on this case, which carries both faults.
    let mut intent = valid_intent();
    InjectedFault::StaleFile.apply(&mut intent);
    InjectedFault::ReversedRange.apply(&mut intent);
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        "spike.capture.stale.file",
        "the file digest must be checked before the range"
    );
}
