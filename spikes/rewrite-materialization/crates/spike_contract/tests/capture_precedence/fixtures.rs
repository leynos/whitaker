//! The baseline intent and mutation helpers shared by the precedence cases.

use spike_contract::{
    ByteRange,
    CaptureName,
    CompilerIdentity,
    ExpansionProvenance,
    ExpectedSyntax,
    FileIntent,
    RecipeId,
    RecipeKind,
    SemanticCapture,
    SemanticNodeIdentity,
    Sha256Digest,
    SourceMap,
    SpikeError,
    SpikeIntent,
    WorkspaceRelativePath,
    prepare_intent,
};

pub(super) const SOURCE: &str =
    "let label = config.name.clone();\nlet n = measure(&label);\n// é\n";

pub(super) fn path(text: &str) -> WorkspaceRelativePath {
    WorkspaceRelativePath::new(text)
        .unwrap_or_else(|fault| panic!("the test path `{text}` must be valid: {fault}"))
}
pub(super) fn name(text: &str) -> CaptureName {
    CaptureName::parse(text)
        .unwrap_or_else(|fault| panic!("the test capture name `{text}` must be valid: {fault}"))
}

pub(super) fn digest_of(text: &str) -> Sha256Digest { Sha256Digest::of_bytes(text.as_bytes()) }

/// Return the capture at `index`, panicking with a message rather than a
/// bare slice error. `indexing_slicing` is denied even in tests/.
pub(super) fn capture_at(intent: &SpikeIntent, index: usize) -> &spike_contract::SemanticCapture {
    intent.captures.get(index).unwrap_or_else(|| {
        panic!(
            "the baseline intent must supply capture {index}, it has {}",
            intent.captures.len()
        )
    })
}

/// Return the capture at `index` mutably, with the same diagnostic.
pub(super) fn capture_at_mut(
    intent: &mut SpikeIntent,
    index: usize,
) -> &mut spike_contract::SemanticCapture {
    let total = intent.captures.len();
    intent.captures.get_mut(index).unwrap_or_else(|| {
        panic!("the baseline intent must supply capture {index}, it has {total}")
    })
}

/// Return the file entry at `index`, panicking with a message.
pub(super) fn file_at_mut(
    intent: &mut SpikeIntent,
    index: usize,
) -> &mut spike_contract::FileIntent {
    let total = intent.files.len();
    intent
        .files
        .get_mut(index)
        .unwrap_or_else(|| panic!("the baseline intent must declare file {index}, it has {total}"))
}

/// Return the digest of `SOURCE[0..end]`, panicking on a non-boundary.
pub(super) fn prefix_digest(end: usize) -> Sha256Digest {
    let prefix = SOURCE
        .get(..end)
        .unwrap_or_else(|| panic!("the prefix 0..{end} must be a character boundary"));
    digest_of(prefix)
}

/// A capture to build inside `SOURCE`, with the syntax it claims.
#[derive(Clone, Copy)]
struct CaptureRequest {
    /// The capture's name.
    name_text: &'static str,
    /// The literal snippet at the capture's range.
    snippet: &'static str,
    /// The syntax the capture claims.
    expected: ExpectedSyntax,
}

impl CaptureRequest {
    /// Request a capture claiming path-expression syntax.
    const fn path(name_text: &'static str, snippet: &'static str) -> Self {
        Self {
            name_text,
            snippet,
            expected: ExpectedSyntax::PathExpression,
        }
    }

    /// Request a capture claiming `expected` syntax.
    const fn with_syntax(
        name_text: &'static str,
        snippet: &'static str,
        expected: ExpectedSyntax,
    ) -> Self {
        Self {
            name_text,
            snippet,
            expected,
        }
    }

    /// Build the capture at the snippet's first occurrence in `SOURCE`.
    fn build(self) -> SemanticCapture {
        let start = SOURCE.find(self.snippet).unwrap_or_else(|| {
            panic!(
                "the test snippet `{}` must occur in the fixture source",
                self.snippet
            )
        });
        SemanticCapture {
            name: name(self.name_text),
            path: path("src/lib.rs"),
            compiler_identity: CompilerIdentity::new("57d06900f"),
            node_identity: SemanticNodeIdentity::synthetic_expression(
                "crate::summarise",
                self.snippet,
            ),
            expansion: ExpansionProvenance::SourceAuthored,
            base_file_sha256: digest_of(SOURCE),
            range: ByteRange::new(start, start + self.snippet.len()),
            snippet_sha256: digest_of(self.snippet),
            expected_syntax: self.expected,
        }
    }
}

/// Build a valid `own001` intent over `SOURCE`.
pub(super) fn valid_intent() -> SpikeIntent {
    SpikeIntent::new(
        RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        vec![FileIntent::new(path("src/lib.rs"), digest_of(SOURCE))],
        vec![
            CaptureRequest::with_syntax(
                "binding",
                "let label = config.name.clone();\n",
                ExpectedSyntax::LetStatement,
            )
            .build(),
            CaptureRequest::path("use.0", "label").build(),
            {
                // `label` occurs three times; the second path use is at the
                // later call, so build it by hand from the second occurrence.
                let second = SOURCE.match_indices("label").nth(1).map_or_else(
                    || panic!("the fixture source must use the label twice"),
                    |(offset, _)| offset,
                );
                let mut capture = CaptureRequest::path("use.1", "label").build();
                capture.range = ByteRange::new(second, second + "label".len());
                capture
            },
            CaptureRequest::path("source", "config.name").build(),
        ],
    )
}

/// Wrap `SOURCE` into a source map keyed by `src/lib.rs`.
pub(super) fn sources() -> SourceMap {
    let mut map = SourceMap::new();
    map.insert(path("src/lib.rs"), String::from(SOURCE));
    map
}

/// Return the error `prepare_intent` reports for `intent` over `sources`.
pub(super) fn error_for(intent: &SpikeIntent) -> SpikeError {
    match prepare_intent(&sources(), intent) {
        Ok(prepared) => panic!(
            "the intent must be rejected, but it validated {} captures",
            prepared.captures().len()
        ),
        Err(error) => error,
    }
}
