//! Single-fault table cases and concrete precedence checks.

use std::collections::BTreeMap;

use rstest::rstest;
use spike_contract::{
    ByteRange,
    CheckerRequirement,
    CompilerIdentity,
    ExpansionProvenance,
    ExpectedSyntax,
    MayChange,
    RangeFault,
    RecipeId,
    RecipeKind,
    SemanticConfidence,
    SignatureChange,
    SourceMap,
    SpikeError,
    SpikeIntent,
    StaleKind,
    prepare_intent,
};

use super::fixtures::{
    SOURCE,
    capture_at,
    capture_at_mut,
    digest_of,
    error_for,
    file_at_mut,
    name,
    path,
    prefix_digest,
    sources,
    valid_intent,
};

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
        copy.snippet_sha256 = prefix_digest(3);
        intent.captures.push(copy);
    },
    "spike.intent.capture.duplicate_name",
)]
#[case::capture_index_gap(
    |intent: &mut SpikeIntent| capture_at_mut(intent, 1).name = name("use.3"),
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
        // `é` is the two bytes before the final newline, so its first byte is
        // `len - 3` and `len - 2` is inside it.
        let inside = SOURCE.len() - 2;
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
    capture_at_mut(&mut intent, 1).expected_syntax = ExpectedSyntax::Expression;
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        "spike.intent.role.syntax_mismatch",
        "an intent-structure fault must outrank a capture-content fault"
    );
}

#[test]
fn a_later_undeclared_path_outranks_an_earlier_stale_digest() {
    // Rule 1.4 (every path declared) completes over the whole intent before
    // rule 1.5 (file digests agree) begins, so the later undeclared path wins
    // over the earlier mismatch.
    let mut intent = valid_intent();
    capture_at_mut(&mut intent, 0).base_file_sha256 = digest_of("different");
    capture_at_mut(&mut intent, 1).path = path("src/other.rs");
    assert_eq!(
        error_for(&intent).diagnostic_key(),
        "spike.intent.capture.undeclared_path",
        "an undeclared path must outrank a file-digest mismatch"
    );
}

#[test]
fn a_macro_call_site_is_a_per_capture_provenance_fault() {
    // Provenance is phase two, in intent order: a later macro call site does
    // not pre-empt an earlier stale snippet, while a macro call site on the
    // first capture outranks a stale snippet on that same capture.
    let mut later = valid_intent();
    capture_at_mut(&mut later, 0).snippet_sha256 = digest_of("wrong");
    capture_at_mut(&mut later, 1).expansion = ExpansionProvenance::EditableMacroCallSite;
    assert_eq!(
        error_for(&later).diagnostic_key(),
        "spike.capture.stale.snippet",
        "the earliest capture's content fault wins when provenance is per capture"
    );
    let mut same = valid_intent();
    capture_at_mut(&mut same, 0).snippet_sha256 = digest_of("wrong");
    capture_at_mut(&mut same, 0).expansion = ExpansionProvenance::EditableMacroCallSite;
    assert_eq!(
        error_for(&same).diagnostic_key(),
        "spike.capture.macro.call_site_not_allowed",
        "provenance on a capture outranks that capture's snippet digest"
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
