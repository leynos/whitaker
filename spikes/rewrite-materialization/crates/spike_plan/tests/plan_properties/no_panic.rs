//! `INV-NO-PANIC`: generated offsets near the boundaries must return typed
//! faults rather than panic.
//!
//! The property drives the complete path a capture and plan take: capture
//! validation, canonicalization, and application. Offsets include mid-character
//! positions and values near `usize::MAX`, where checked arithmetic and
//! `str::get` are the only safe ways to inspect a range.

use proptest::{prelude::*, strategy::ValueTree};
use spike_contract::{
    ByteRange,
    CaptureName,
    CompilerIdentity,
    ExpansionProvenance,
    ExpectedSyntax,
    FileEdits,
    FileIntent,
    RecipeId,
    RecipeKind,
    SemanticCapture,
    SemanticNodeIdentity,
    Sha256Digest,
    SourceMap,
    SpikeIntent,
    TextEdit,
    TextEditPlan,
    prepare_intent,
};
use spike_plan::{apply_canonical_plan, canonicalize_plan};

use super::generators::{body_strategy, declared, path, sources};

/// A generated body and a pair of offsets drawn from the no-panic domain.
fn offset_strategy(length: usize) -> impl Strategy<Value = usize> {
    let bound = length.saturating_add(4);
    prop_oneof![
        7 => 0..=bound,
        1 => prop_oneof![
            Just(usize::MAX),
            Just(usize::MAX - 1),
            Just(bound),
        ],
    ]
}

/// A generated body with two offsets near its bounds or the machine limit.
fn no_panic_strategy() -> impl Strategy<Value = (String, usize, usize)> {
    body_strategy().prop_flat_map(|body| {
        let length = body.len();
        (Just(body), offset_strategy(length), offset_strategy(length))
    })
}

/// Build a syntactically valid own001 intent whose captures carry `range`.
fn intent_with_range(body: &str, start: usize, end: usize) -> SpikeIntent {
    let file_digest = Sha256Digest::of_bytes(body.as_bytes());
    let range = ByteRange::new(start, end);
    let capture = |name: &str, syntax: ExpectedSyntax| {
        let capture_name = CaptureName::parse(name)
            .unwrap_or_else(|fault| panic!("the literal capture name `{name}` is valid: {fault}"));
        SemanticCapture {
            name: capture_name,
            path: path(),
            compiler_identity: CompilerIdentity::new("57d06900f"),
            node_identity: SemanticNodeIdentity::synthetic_expression(
                "crate::summarise",
                "generated",
            ),
            expansion: ExpansionProvenance::SourceAuthored,
            base_file_sha256: file_digest,
            range,
            snippet_sha256: Sha256Digest::of_bytes(b""),
            expected_syntax: syntax,
        }
    };
    SpikeIntent::new(
        RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        vec![FileIntent::new(path(), file_digest)],
        vec![
            capture("binding", ExpectedSyntax::LetStatement),
            capture("use.0", ExpectedSyntax::PathExpression),
            capture("use.1", ExpectedSyntax::PathExpression),
            capture("source", ExpectedSyntax::PathExpression),
        ],
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Capture validation, canonicalization, and application never panic on
    /// generated bodies and offsets, including mid-character and machine-limit
    /// offsets.
    #[test]
    fn generated_offsets_never_panic((body, start, end) in no_panic_strategy()) {
        let source_map: SourceMap = sources(&body);
        let intent = intent_with_range(&body, start, end);
        let _prepared = prepare_intent(&source_map, &intent);
        let _sliced = ByteRange::new(start, end).slice(&body);
        let plan = TextEditPlan::new(vec![FileEdits::new(
            path(),
            vec![TextEdit::new(ByteRange::new(start, end), "x")],
        )]);
        if let Ok(canonical) = canonicalize_plan(&plan, &declared(), &source_map) {
            let _applied = apply_canonical_plan(&canonical, &source_map);
        }
    }
}

#[test]
fn the_no_panic_domain_generates_mid_character_offsets() {
    // A property that never generated a boundary-splitting offset would not
    // exercise the fault the direct-slicing seed is meant to expose.
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let strategy = no_panic_strategy();
    let mut mid_character = 0usize;
    for _ in 0..256 {
        let (body, start, end) = strategy
            .new_tree(&mut runner)
            .expect("the strategy must generate a tree")
            .current();
        let splits = |offset: usize| offset <= body.len() && !body.is_char_boundary(offset);
        if splits(start) || splits(end) {
            mid_character = mid_character.saturating_add(1);
        }
    }
    assert!(
        mid_character > 0,
        "the no-panic domain must generate mid-character offsets"
    );
}
