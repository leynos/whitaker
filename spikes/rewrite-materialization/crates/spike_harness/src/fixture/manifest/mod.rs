//! The fixture manifest: its model, its two loading stages, and its tests.
//!
//! A manifest records a fixture's source digests, its line-ending style, the
//! intent a rule would have emitted, the literal text at each capture, and
//! what the run must produce. All fixture knowledge lives here and in the
//! fixture's files — never in harness code (ADR 0007 §Mandatory gates).
//!
//! `model` (private) is the shape a fixture author writes; [`builders`]
//! converts it into the domain model and refuses values that model does not
//! accept.

pub mod builders;
mod model;

pub use builders::{build_intent, build_metadata, parse_manifest};
pub use model::{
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
};

#[cfg(test)]
mod tests;
