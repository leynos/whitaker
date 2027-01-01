//! Fixture loading, snapshot checking, and corpus consistency.
//!
//! The three modules here sit on different sides of a deliberate split:
//!
//! - [`manifest`] is the fixture's declared truth;
//! - [`loader`] reads a fixture's `before/` and `after/` trees into source maps;
//! - [`snapshot`] is pipeline step 1, which reads *file bytes and digests only* and never looks at
//!   a capture, so a stale capture is rejected by the backend rather than preflighted here; and
//! - [`corpus_check`] is the authoring-time check, which does read captures and verifies that the
//!   declared edits reproduce `after/`.
//!
//! Keeping [`snapshot`] and [`corpus_check`] separate is what lets the pipeline
//! exercise the backend's stale-anchor contract at all.

pub mod corpus_check;
pub mod loader;
mod loader_checks;
mod loader_entry;
mod loader_entry_open;
mod loader_identity;
mod loader_open_flags;
mod loader_sources;
mod loader_tree;
pub mod manifest;
pub mod snapshot;

pub use loader::{
    FixturePaths,
    LoadedCorpus,
    Side,
    load_after,
    load_before,
    load_corpus,
    load_fixture,
};
pub use manifest::{
    CaptureSpec,
    CompileExpectation,
    EditSpec,
    ExpansionSpec,
    Expectation,
    ExpectedCompile,
    ExpectedSpec,
    LineEndings,
    LoadedFixture,
    Manifest,
    NodeIdentitySpec,
    RecipeSpec,
    build_intent,
    build_metadata,
    parse_manifest,
};
pub use snapshot::{SnapshotReport, check_snapshot};
