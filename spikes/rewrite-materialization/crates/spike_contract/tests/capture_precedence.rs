//! The `INV-CAPTURE-PRECEDENCE` evidence: a table naming each rule, and a
//! property that injects several faults at once and expects the highest-
//! precedence one.
//!
//! The oracle is the construction, not a second copy of the rules: each case
//! builds a valid intent, breaks exactly one thing (or several, in the
//! property), and states which error must win. A swap of two checks therefore
//! fails a case that has both faults rather than passing both single-fault
//! rows.

use std::collections::BTreeMap;

use proptest::{prelude::*, strategy::ValueTree};
use rstest::rstest;
use spike_contract::{
    ByteRange,
    CaptureName,
    CheckerRequirement,
    CompilerIdentity,
    ExpansionProvenance,
    ExpectedSyntax,
    FileIntent,
    MayChange,
    RangeFault,
    RecipeId,
    RecipeKind,
    SemanticCapture,
    SemanticConfidence,
    SemanticNodeIdentity,
    Sha256Digest,
    SignatureChange,
    SourceMap,
    SpikeError,
    SpikeIntent,
    StaleKind,
    WorkspaceRelativePath,
    prepare_intent,
};

/// The fixture-shaped source every case edits. It mixes ASCII with a
/// multi-byte character so a mid-character offset is representable.
const SOURCE: &str = "let label = config.name.clone();\nlet n = measure(&label);\n// é\n";

fn path(text: &str) -> WorkspaceRelativePath {
    WorkspaceRelativePath::new(text)
        .unwrap_or_else(|fault| panic!("the test path `{text}` must be valid: {fault}"))
}

fn name(text: &str) -> CaptureName {
    CaptureName::parse(text)
        .unwrap_or_else(|fault| panic!("the test capture name `{text}` must be valid: {fault}"))
}

fn digest_of(text: &str) -> Sha256Digest { Sha256Digest::of_bytes(text.as_bytes()) }

/// Return the capture at `index`, panicking with a message rather than a
/// bare slice error. `indexing_slicing` is denied even in tests/.
fn capture_at(intent: &SpikeIntent, index: usize) -> &spike_contract::SemanticCapture {
    intent.captures.get(index).unwrap_or_else(|| {
        panic!(
            "the baseline intent must supply capture {index}, it has {}",
            intent.captures.len()
        )
    })
}

/// Return the capture at `index` mutably, with the same diagnostic.
fn capture_at_mut(intent: &mut SpikeIntent, index: usize) -> &mut spike_contract::SemanticCapture {
    let total = intent.captures.len();
    intent.captures.get_mut(index).unwrap_or_else(|| {
        panic!("the baseline intent must supply capture {index}, it has {total}")
    })
}

/// Return the file entry at `index`, panicking with a message.
fn file_at_mut(intent: &mut SpikeIntent, index: usize) -> &mut spike_contract::FileIntent {
    let total = intent.files.len();
    intent
        .files
        .get_mut(index)
        .unwrap_or_else(|| panic!("the baseline intent must declare file {index}, it has {total}"))
}

/// Return `source[0..end]`, panicking with a message.
fn prefix(source: &str, end: usize) -> &str {
    source
        .get(..end)
        .unwrap_or_else(|| panic!("the prefix 0..{end} must be a character boundary"))
}

/// Build a capture naming `snippet` inside `SOURCE` at its first occurrence.
fn capture(name_text: &str, snippet: &str) -> SemanticCapture {
    let start = SOURCE
        .find(snippet)
        .unwrap_or_else(|| panic!("the test snippet `{snippet}` must occur in the fixture source"));
    SemanticCapture {
        name: name(name_text),
        path: path("src/lib.rs"),
        compiler_identity: CompilerIdentity::new("57d06900f"),
        node_identity: SemanticNodeIdentity::synthetic_expression("crate::summarise", snippet),
        expansion: ExpansionProvenance::SourceAuthored,
        base_file_sha256: digest_of(SOURCE),
        range: ByteRange::new(start, start + snippet.len()),
        snippet_sha256: digest_of(snippet),
        expected_syntax: ExpectedSyntax::PathExpression,
    }
}

/// Build a valid `own001` intent over `SOURCE`.
fn valid_intent() -> SpikeIntent {
    SpikeIntent::new(
        RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        vec![FileIntent::new(path("src/lib.rs"), digest_of(SOURCE))],
        vec![
            capture("binding", "let label = config.name.clone();\n"),
            capture("use.0", "label"),
            {
                // `label` occurs three times; the second path use is at the
                // later call, so build it by hand from the second occurrence.
                let second = SOURCE.match_indices("label").nth(1).map_or_else(
                    || panic!("the fixture source must use the label twice"),
                    |(offset, _)| offset,
                );
                let mut capture = capture("use.1", "label");
                capture.range = ByteRange::new(second, second + "label".len());
                capture
            },
            capture("source", "config.name"),
        ],
    )
}

/// Wrap `SOURCE` into a source map keyed by `src/lib.rs`.
fn sources() -> SourceMap {
    let mut map = SourceMap::new();
    map.insert(path("src/lib.rs"), String::from(SOURCE));
    map
}

/// Return the error `prepare_intent` reports for `intent` over `sources`.
fn error_for(intent: &SpikeIntent) -> SpikeError {
    match prepare_intent(&sources(), intent) {
        Ok(prepared) => panic!(
            "the intent must be rejected, but it validated {} captures",
            prepared.captures().len()
        ),
        Err(error) => error,
    }
}

#[test]
fn the_baseline_intent_is_accepted() {
    // Every case below is a mutation of this intent, so this row establishes
    // that the mutation, not the baseline, is what fails.
    let sources = sources();
    let intent = valid_intent();
    let prepared = prepare_intent(&sources, &intent).expect("the baseline must validate");
    assert_eq!(
        prepared.captures().len(),
        4,
        "the baseline must supply all four own001 roles"
    );
    assert_eq!(
        prepared
            .capture(&name("binding"))
            .map(|capture| capture.snippet),
        Some("let label = config.name.clone();\n"),
        "the binding capture must report its own text"
    );
}

#[rstest]
#[case::unsupported_recipe(
    |intent: &mut SpikeIntent| intent.recipe = RecipeId::new(RecipeKind::Unknown(String::from("borrow.future_rule")), 1),
    "spike.recipe.unsupported",
)]
#[case::unsupported_recipe_version(
    |intent: &mut SpikeIntent| intent.recipe.version = 9,
    "spike.recipe.unsupported",
)]
#[case::no_files_declared(
    |intent: &mut SpikeIntent| intent.files.clear(),
    "spike.intent.files.none",
)]
#[case::duplicate_file(
    |intent: &mut SpikeIntent| {
        let entry = file_at_mut(intent, 0).clone();
        intent.files.push(entry);
    },
    "spike.intent.file.duplicate",
)]
#[case::duplicate_capture_name(
    |intent: &mut SpikeIntent| {
        let mut copy = capture_at(intent, 1).clone();
        copy.range = ByteRange::new(0, 3);
        copy.snippet_sha256 = digest_of(prefix(SOURCE, 3));
        intent.captures.push(copy);
    },
    "spike.intent.capture.duplicate_name",
)]
#[case::capture_index_gap(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).name = name("use.1"),
    "spike.intent.capture.index_gap",
)]
#[case::undeclared_path(
    |intent: &mut SpikeIntent| {
        let mut capture = capture_at(intent, 1).clone();
        capture.name = name("use.0");
        capture.path = path("src/other.rs");
        *capture_at_mut(&mut *intent, 1) = capture;
    },
    "spike.intent.capture.undeclared_path",
)]
#[case::file_digest_mismatch(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 0).base_file_sha256 = digest_of("different"),
    "spike.intent.capture.file_digest_mismatch",
)]
#[case::mixed_compiler_identity(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 2).compiler_identity = CompilerIdentity::new("0000000"),
    "spike.intent.compiler.mixed",
)]
#[case::role_count_mismatch(
    |intent: &mut SpikeIntent| { intent.captures.remove(2); intent.captures.remove(1); },
    "spike.intent.role.count_mismatch",
)]
#[case::role_syntax_mismatch(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).expected_syntax = ExpectedSyntax::Expression,
    "spike.intent.role.syntax_mismatch",
)]
#[case::macro_call_site_not_allowed(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).expansion = ExpansionProvenance::EditableMacroCallSite,
    "spike.capture.macro.call_site_not_allowed",
)]
#[case::macro_expansion_only(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).expansion = ExpansionProvenance::MacroExpansionOnly,
    "spike.capture.macro.expansion_only",
)]
#[case::stale_file(
    |intent: &mut SpikeIntent| {
        // Changing both the file entry and the capture keeps the intent
        // self-consistent, so only the source comparison can fail.
        let stale = digest_of("a different source");
        file_at_mut(intent, 0).base_file_sha256 = stale;
        for capture in &mut intent.captures {
            capture.base_file_sha256 = stale;
        }
    },
    "spike.capture.stale.file",
)]
#[case::stale_snippet(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 0).snippet_sha256 = digest_of("wrong"),
    "spike.capture.stale.snippet",
)]
#[case::invalid_range_reversed(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).range = ByteRange::new(9, 2),
    "spike.capture.range.invalid",
)]
#[case::invalid_range_out_of_bounds(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).range = ByteRange::new(0, SOURCE.len() + 1),
    "spike.capture.range.invalid",
)]
#[case::invalid_range_mid_character(
    |intent: &mut SpikeIntent| {
        // `é` is the last two bytes before the final newline; offset len-2 is
        // its first byte and len-1 is inside it.
        let inside = SOURCE.len() - 1;
        capture_at_mut(intent, 1).range = ByteRange::new(inside, inside + 1);
        capture_at_mut(intent, 1).snippet_sha256 = digest_of("\u{00e9}");
    },
    "spike.capture.range.invalid",
)]
fn each_broken_rule_is_reported_with_its_own_key(
    #[case] break_it: fn(&mut SpikeIntent),
    #[case] expected_key: &str,
) {
    let mut intent = valid_intent();
    break_it(&mut intent);
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        expected_key,
        "the injected fault must be reported as itself"
    );
}

#[test]
fn a_missing_source_is_reported_after_the_intent_is_accepted() {
    // `MissingSource` cannot be produced by mutating the intent, because a
    // capture's path must be declared before the source map is consulted.
    let intent = valid_intent();
    let empty = SourceMap::new();
    let error = match prepare_intent(&empty, &intent) {
        Ok(prepared) => panic!(
            "an empty source map must reject the intent, got {} captures",
            prepared.captures().len()
        ),
        Err(error) => error,
    };
    assert_eq!(
        error,
        SpikeError::MissingSource {
            capture: name("binding"),
            path: path("src/lib.rs"),
        },
        "the first capture's missing source must be named"
    );
}

#[test]
fn a_range_fault_names_which_offset_is_wrong() {
    let mut intent = valid_intent();
    capture_at_mut(&mut intent, 1).range = ByteRange::new(9, 2);
    assert_eq!(
        error_for(&intent),
        SpikeError::InvalidCaptureRange {
            capture: name("use.0"),
            fault: RangeFault::Reversed { start: 9, end: 2 },
        },
        "the reported fault must identify the reversed range"
    );
}

#[test]
fn the_reported_capture_is_the_earliest_one_whose_content_is_wrong() {
    // Both the first and the third capture are stale. The validator walks the
    // captures in intent order, so the first must be reported: a repair loop
    // that fixed the third first would spin.
    let mut intent = valid_intent();
    capture_at_mut(&mut intent, 0).snippet_sha256 = digest_of("wrong-first");
    capture_at_mut(&mut intent, 2).snippet_sha256 = digest_of("wrong-third");
    assert_eq!(
        error_for(&intent),
        SpikeError::StaleCapture {
            capture: name("binding"),
            kind: StaleKind::Snippet,
        },
        "the earliest stale capture must be reported"
    );
}

#[test]
fn a_provenance_fault_outranks_a_stale_digest_on_the_same_capture() {
    // Both faults sit on `use.0`. Provenance is checked first, so the report
    // names it; a stale-digest-first validator would report the wrong one.
    let mut intent = valid_intent();
    capture_at_mut(&mut intent, 1).expansion = ExpansionProvenance::MacroExpansionOnly;
    capture_at_mut(&mut intent, 1).snippet_sha256 = digest_of("wrong");
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        "spike.capture.macro.expansion_only",
        "provenance must be checked before the snippet digest"
    );
}

#[test]
fn a_structure_fault_outranks_every_capture_fault() {
    // The first capture is stale and a later one breaks a structure rule.
    // Phase one must complete before phase two begins, so structure wins.
    let mut intent = valid_intent();
    capture_at_mut(&mut intent, 0).snippet_sha256 = digest_of("wrong");
    capture_at_mut(&mut intent, 1).expansion = ExpansionProvenance::EditableMacroCallSite;
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        "spike.capture.macro.call_site_not_allowed",
        "an intent-structure fault must outrank a capture-content fault"
    );
}

/// One fault injected into a valid intent, tagged with the key it must produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum InjectedFault {
    StaleSnippet,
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
            // Capture faults are phase two, in intent order and then by kind.
            Self::MacroExpansion => 2,
            Self::ReversedRange => 3,
            Self::StaleSnippet => 4,
        }
    }

    /// Apply this fault to `intent`. Faults are built to not interfere.
    fn apply(self, intent: &mut SpikeIntent) {
        match self {
            Self::StaleSnippet => capture_at_mut(intent, 0).snippet_sha256 = digest_of("wrong"),
            Self::ReversedRange => capture_at_mut(intent, 0).range = ByteRange::new(9, 2),
            Self::MacroExpansion => {
                capture_at_mut(intent, 0).expansion = ExpansionProvenance::MacroExpansionOnly;
            }
            // An undeclared role keeps every count intact by renaming a use
            // into a role the schema does not know.
            Self::UndeclaredRole => capture_at_mut(intent, 1).name = name("uses.0"),
            Self::DuplicateName => {
                let mut copy = capture_at(intent, 1).clone();
                copy.name = name("use.0");
                copy.range = ByteRange::new(0, 5);
                copy.snippet_sha256 = digest_of(prefix(SOURCE, 5));
                *capture_at_mut(intent, 1) = copy;
            }
        }
    }
}

/// The fault list as a proptest strategy over distinct entries.
fn fault_set() -> impl Strategy<Value = Vec<InjectedFault>> {
    let all = [
        InjectedFault::StaleSnippet,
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
        5,
        "every fault class must be generated at least once, saw {seen:?}"
    );
}

#[test]
fn an_empty_source_map_is_not_needed_to_prove_the_intent_rules() {
    // A guard on the fixture itself: the baseline must validate against the
    // real source map, so every failure above is attributable to its mutation.
    let mut map = BTreeMap::new();
    map.insert(path("src/lib.rs"), String::from(SOURCE));
    assert!(prepare_intent(&map, &valid_intent()).is_ok(), "baseline");
}

#[test]
fn the_recipe_metadata_constructor_is_reachable_from_the_public_api() {
    // `RecipeMetadata` is part of the manifest model; a compile-and-construct
    // check keeps it exported rather than merely declared.
    let metadata = spike_contract::RecipeMetadata::from_parts(
        SemanticConfidence::ReviewRequired,
        CheckerRequirement::Nll,
        vec![MayChange::Allocation],
        SignatureChange::None,
    )
    .expect("a single sorted entry is valid");
    assert_eq!(
        metadata.confidence,
        SemanticConfidence::ReviewRequired,
        "the metadata must round-trip its confidence"
    );
}
