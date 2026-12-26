//! The manifest's own model: what a `manifest.toml` declares.
//!
//! These types are the shape a fixture author writes, not the domain model the
//! backend sees. [`super::builders`] converts them into a `SpikeIntent` and
//! `RecipeMetadata`, and refuses values the domain model does not accept.

use std::collections::BTreeMap;

use serde::Deserialize;
use spike_contract::{ExpansionProvenance, ExpectedSyntax, RecipeMetadata, SpikeIntent};

/// How a fixture's source files terminate their lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEndings {
    /// Every line ends with `\n`.
    Lf,
    /// Every line ends with `\r\n`.
    Crlf,
    /// Both appear, deliberately.
    Mixed,
}

/// What one captured range must contain.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureSpec {
    /// The capture's name.
    pub name: String,
    /// The file the range is in.
    pub path: String,
    /// The compiler-anchored node identity, as JSON-compatible TOML.
    pub node_identity: NodeIdentitySpec,
    /// `source_authored`, `editable_macro_call_site`, or `macro_expansion_only`.
    pub expansion: ExpansionSpec,
    /// The half-open byte range.
    pub range: [usize; 2],
    /// The literal text at the range, with escapes.
    pub text: String,
    /// A deliberately wrong snippet digest, for a rejection fixture.
    ///
    /// A success fixture leaves this absent and the loader hashes `text`. A
    /// rejection fixture sets it so the backend sees a stale capture even
    /// though the manifest records the true text.
    #[serde(default)]
    pub stale_snippet_sha256: Option<String>,
    /// The expected syntactic unit.
    pub expected_syntax: ExpectedSpec,
}

/// A node identity as a manifest writes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeIdentitySpec {
    /// An item, identified by definition path.
    Item {
        /// The compiler definition path.
        def_path: String,
    },
    /// An expression, identified by its owner and fingerprint.
    Expression {
        /// The owning item's definition path.
        owner_def_path: String,
        /// The normalized syntax fingerprint.
        syntax_fingerprint: String,
    },
}

/// An expansion provenance as a manifest writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpansionSpec {
    /// Written literally in the source file.
    SourceAuthored,
    /// An editable macro call site.
    EditableMacroCallSite,
    /// Exists only after expansion.
    MacroExpansionOnly,
}

/// An expected syntactic unit as a manifest writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedSpec {
    /// A `let` statement.
    LetStatement,
    /// An expression statement.
    ExpressionStatement,
    /// A block's tail expression.
    TailExpression,
    /// A path expression.
    PathExpression,
    /// A method-call expression.
    MethodCallExpression,
    /// A field-access expression.
    FieldExpression,
    /// One call argument.
    CallArgument,
    /// A function parameter's type.
    FunctionParameterType,
    /// Any expression.
    Expression,
}

impl From<ExpectedSpec> for ExpectedSyntax {
    fn from(spec: ExpectedSpec) -> Self {
        match spec {
            ExpectedSpec::LetStatement => Self::LetStatement,
            ExpectedSpec::ExpressionStatement => Self::ExpressionStatement,
            ExpectedSpec::TailExpression => Self::TailExpression,
            ExpectedSpec::PathExpression => Self::PathExpression,
            ExpectedSpec::MethodCallExpression => Self::MethodCallExpression,
            ExpectedSpec::FieldExpression => Self::FieldExpression,
            ExpectedSpec::CallArgument => Self::CallArgument,
            ExpectedSpec::FunctionParameterType => Self::FunctionParameterType,
            ExpectedSpec::Expression => Self::Expression,
        }
    }
}

impl From<ExpansionSpec> for ExpansionProvenance {
    fn from(spec: ExpansionSpec) -> Self {
        match spec {
            ExpansionSpec::SourceAuthored => Self::SourceAuthored,
            ExpansionSpec::EditableMacroCallSite => Self::EditableMacroCallSite,
            ExpansionSpec::MacroExpansionOnly => Self::MacroExpansionOnly,
        }
    }
}

/// One expected edit, with the literal text it replaces.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditSpec {
    /// The file the edit is in.
    pub path: String,
    /// The half-open byte range in the original file.
    pub range: [usize; 2],
    /// The replacement text, with escapes.
    pub replacement: String,
    /// The literal text the range holds in the original file.
    pub original: String,
}

/// A compiler outcome a fixture expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedCompile {
    /// The profile accepts the package.
    Accepted,
    /// The profile rejects the package with exactly these codes.
    Rejected,
    /// The profile could not decide, which fails the run.
    Inconclusive,
}

/// One profile's expected outcome for one side of a fixture.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileExpectation {
    /// `nll` or `polonius-next`.
    pub profile: String,
    /// `before` or `after`.
    pub side: String,
    /// Whether the profile accepts, rejects, or cannot decide.
    pub outcome: ExpectedCompile,
    /// The exact error codes, when the outcome is a rejection.
    #[serde(default)]
    pub codes: Vec<String>,
}

/// What the pipeline must observe for a fixture.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Expectation {
    /// The backend must produce exactly these edits.
    Success {
        /// The edits, one per replaced or deleted unit.
        edits: Vec<EditSpec>,
        /// The compiler outcomes, one per profile and side.
        compiles: Vec<CompileExpectation>,
    },
    /// The backend must reject the intent with this diagnostic.
    BackendRejection {
        /// The expected stable diagnostic key.
        diagnostic_key: String,
        /// The capture the diagnostic names.
        capture: String,
        /// The path the diagnostic names, if any.
        #[serde(default)]
        path: Option<String>,
    },
}

/// Recipe metadata as a manifest writes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeSpec {
    /// The dotted recipe kind.
    pub kind: String,
    /// The recipe's independent version.
    pub version: u16,
    /// `mechanical`, `locally_reasoned`, or `review_required`.
    pub confidence: String,
    /// `nll` or `polonius-next`.
    pub checker_requirement: String,
    /// Behavioural dimensions the rewrite may change, sorted.
    #[serde(default)]
    pub may_change: Vec<String>,
    /// `none` or `private`.
    pub signature_change: String,
}

/// A parsed `manifest.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The fixture's identifier, which must equal its directory name.
    pub fixture: String,
    /// The compiler commit the fixture was authored against.
    pub compiler_identity: String,
    /// The line endings every source file must use.
    pub line_endings: LineEndings,
    /// A fixture whose `before/` tree this one reuses instead of its own.
    #[serde(default)]
    pub sources: Option<String>,
    /// The recipe the intent claims.
    pub recipe: RecipeSpec,
    /// The source file digests, keyed by `/`-separated path.
    pub files: BTreeMap<String, String>,
    /// The captures the rule would emit, in intent order.
    pub captures: Vec<CaptureSpec>,
    /// What the pipeline must observe.
    pub expect: Expectation,
}

/// A manifest together with the intent built from it.
#[derive(Clone, Debug)]
pub struct LoadedFixture {
    /// The parsed manifest.
    pub manifest: Manifest,
    /// The intent the manifest describes.
    pub intent: SpikeIntent,
    /// The recipe metadata, validated and carried into the report.
    pub metadata: RecipeMetadata,
}
