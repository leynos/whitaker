//! Backend-neutral contract for the ADR 0007 rewrite-materialization spike.
//!
//! Two candidate syntax backends — ast-grep and `ra_ap_syntax` — must be
//! compared against one shared model, one shared capture validator, and one
//! shared harness. This crate is that model. It deliberately performs no
//! filesystem, process, or network I/O, and it names no backend-specific node
//! type, so the comparison measures materialization rather than either
//! library's vocabulary.
//!
//! The pieces are:
//!
//! - [`model`]: the intent and capture types a rewrite rule would emit;
//! - [`plan`]: the [`plan::TextEditPlan`] a backend returns;
//! - [`error`]: typed failures, each with one stable diagnostic key;
//! - [`capture`]: [`capture::prepare_intent`], the validator every backend calls before it touches
//!   syntax;
//! - [`recipe`]: recipe identifiers, schemas, and the metadata carried into the report; and
//! - [`backend`]: the [`backend::SpikeBackend`] port both prototypes implement.
//!
//! Ordering is observable here. Every map and set in this crate is ordered,
//! and every sequence is serialized in declaration order, because ADR 0007
//! makes byte-identical output a mandatory gate.

pub mod backend;
pub mod capture;
pub mod capture_name;
pub mod digest;
pub mod error;
pub mod model;
pub mod node;
pub mod outcome;
pub mod path;
pub mod plan;
pub mod range;
pub mod recipe;
pub mod syntax;

pub use backend::{SpikeBackend, is_test_double};
pub use capture::{PreparedIntent, ValidatedCapture, prepare_intent};
pub use capture_name::{CaptureName, NameFault};
pub use digest::{DigestFault, Sha256Digest};
pub use error::{IntentFault, SpikeError, StableDiagnostic, StaleKind};
pub use model::{FileIntent, SemanticCapture, SourceMap, SpikeIntent};
pub use node::{CompilerIdentity, ExpansionProvenance, SemanticNodeIdentity};
pub use outcome::{MaterializeOutcome, MaterializeOutcomeWire, OutcomeFault, OutcomeKind};
pub use path::{PathFault, WorkspaceRelativePath};
pub use plan::{FileEdits, TextEdit, TextEditPlan};
pub use range::{ByteRange, RangeFault};
pub use recipe::{
    CheckerRequirement,
    MayChange,
    RecipeId,
    RecipeKind,
    RecipeMetadata,
    RecipeSchema,
    RoleSchema,
    SemanticConfidence,
    SignatureChange,
    builtin_schema,
};
pub use syntax::ExpectedSyntax;

/// The schema version written into every materialization outcome.
///
/// It is separate from the report's `schema_version`: an outcome is a
/// process-boundary payload, and the report is a run-level document. Adding a
/// field to either keeps its version; removing or renaming one bumps it.
pub const OUTCOME_SCHEMA_VERSION: u16 = 1;
