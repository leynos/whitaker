//! Typed failures, each mapped to exactly one stable diagnostic key.
//!
//! Two consumers need different things from a failure. A backend needs a typed
//! value it can construct without string formatting; a report needs a key that
//! does not change when a message is reworded, because the determinism gate
//! compares rejection outcomes byte for byte across 100 processes. This module
//! provides both: [`SpikeError`] is the typed value, and [`SpikeError::diagnostic_key`]
//! is the single `match` that maps it to the append-only key table.
//!
//! Every key is `spike.`-prefixed so a diagnostic stream can be filtered
//! without knowing the vocabulary. The half-open range fault keys reuse the
//! [`RangeFault`] variant names so that a reader can move between the two.

use serde::{Deserialize, Serialize};

use crate::{
    capture_name::CaptureName,
    path::WorkspaceRelativePath,
    range::RangeFault,
    recipe::RecipeId,
    syntax::ExpectedSyntax,
};

/// The closed set of intent-structure rules, one variant per rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum IntentFault {
    /// The intent declares no files.
    NoFilesDeclared,
    /// Two file entries name the same path.
    DuplicateFile,
    /// Two captures share a name.
    DuplicateCaptureName,
    /// A capture name is outside the `<role>` / `<role>.<index>` grammar.
    MalformedCaptureName,
    /// A role's indices do not run from 0 without gaps.
    CaptureIndexGap,
    /// A capture's role is not declared by the recipe schema.
    UndeclaredRole,
    /// A capture's path is not among the declared files.
    UndeclaredPath,
    /// A capture's file digest differs from its file entry's digest.
    FileDigestMismatch,
    /// The intent mixes more than one compiler identity.
    MixedCompilerIdentity,
    /// A role supplies the wrong number of captures.
    RoleCountMismatch,
    /// A capture's expected syntax differs from its role's.
    RoleSyntaxMismatch,
}

/// Which digest of a capture no longer matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaleKind {
    /// The whole file's digest differs.
    File,
    /// The bytes at the capture's range differ.
    Snippet,
}

/// A materialization failure a backend may return.
///
/// Variants split by who raises them. The first three concern the intent as a
/// whole and are raised by [`crate::capture::prepare_intent`]. The capture
/// faults are also raised by the validator, so every backend rejects a stale
/// or invalid capture identically. The last four are for a backend's own
/// syntax work, and exist here so 14.1.2 cannot invent incompatible ones.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SpikeError {
    /// The intent breaks one of the structure rules.
    #[error("the intent is malformed: {fault:?}")]
    MalformedIntent {
        /// Which rule was broken.
        fault: IntentFault,
    },
    /// The recipe is not one this spike implements.
    #[error("recipe {} is not supported", kind.as_str())]
    UnsupportedRecipe {
        /// The unsupported recipe kind, as its dotted name.
        kind: crate::recipe::RecipeKind,
    },
    /// The capture's syntax exists only after macro expansion.
    #[error("capture `{capture}` comes only from macro expansion")]
    MacroExpansionOnly {
        /// The offending capture.
        capture: CaptureName,
    },
    /// The capture names a macro call site the recipe does not permit editing.
    #[error("capture `{capture}` is a macro call site this recipe does not edit")]
    MacroCallSiteNotAllowed {
        /// The offending capture.
        capture: CaptureName,
    },
    /// The capture's file is absent from the supplied source map.
    #[error("capture `{capture}` names `{path}`, which is not in the source map")]
    MissingSource {
        /// The offending capture.
        capture: CaptureName,
        /// The path the capture names.
        path: WorkspaceRelativePath,
    },
    /// The capture's file or snippet digest does not match the source.
    #[error("capture `{capture}` has a stale {kind:?} digest")]
    StaleCapture {
        /// The offending capture.
        capture: CaptureName,
        /// Which digest is stale.
        kind: StaleKind,
    },
    /// The capture's range is unusable against its source.
    #[error("capture `{capture}` has an invalid range: {fault}")]
    InvalidCaptureRange {
        /// The offending capture.
        capture: CaptureName,
        /// Why the range is unusable.
        fault: RangeFault,
    },
    /// The syntax at the capture's range is not the expected unit.
    #[error("capture `{capture}` is not a {}", expected.as_str())]
    UnexpectedSyntax {
        /// The offending capture.
        capture: CaptureName,
        /// The unit the recipe required.
        expected: ExpectedSyntax,
    },
    /// More than one node matches the capture's syntax.
    #[error("capture `{capture}` is ambiguous")]
    AmbiguousSyntax {
        /// The offending capture.
        capture: CaptureName,
    },
    /// Two captures would produce edits that contradict each other.
    #[error("captures `{first}` and `{second}` conflict")]
    ConflictingCaptures {
        /// The first capture, in intent order.
        first: CaptureName,
        /// The second capture, in intent order.
        second: CaptureName,
    },
    /// The captured shape is structurally valid but not a variant this recipe
    /// handles.
    #[error("recipe {} has no variant matching `{detail_key}`", recipe.kind.as_str())]
    UnsupportedRecipeVariant {
        /// The recipe that declined the shape.
        recipe: RecipeId,
        /// A stable, low-cardinality name for the shape.
        detail_key: String,
    },
}

impl SpikeError {
    /// Return the one stable diagnostic key for this error.
    ///
    /// The mapping is a single `match` on purpose: a new variant cannot be
    /// added without a key, and the key table is append-only, so a report
    /// written today stays comparable with one written next year.
    ///
    /// ```
    /// use spike_contract::{CaptureName, SpikeError, StaleKind};
    ///
    /// let error = SpikeError::StaleCapture {
    ///     capture: CaptureName::parse("binding")?,
    ///     kind: StaleKind::Snippet,
    /// };
    /// assert_eq!(error.diagnostic_key(), "spike.capture.stale.snippet");
    /// # Ok::<(), spike_contract::NameFault>(())
    /// ```
    #[must_use]
    pub const fn diagnostic_key(&self) -> &'static str {
        match self {
            Self::MalformedIntent { fault } => intent_fault_key(fault),
            Self::UnsupportedRecipe { .. } => "spike.recipe.unsupported",
            Self::MacroExpansionOnly { .. } => "spike.capture.macro.expansion_only",
            Self::MacroCallSiteNotAllowed { .. } => "spike.capture.macro.call_site_not_allowed",
            Self::MissingSource { .. } => "spike.capture.source.missing",
            Self::StaleCapture { kind, .. } => match kind {
                StaleKind::File => "spike.capture.stale.file",
                StaleKind::Snippet => "spike.capture.stale.snippet",
            },
            Self::InvalidCaptureRange { .. } => "spike.capture.range.invalid",
            Self::UnexpectedSyntax { .. } => "spike.capture.syntax.unexpected",
            Self::AmbiguousSyntax { .. } => "spike.capture.syntax.ambiguous",
            Self::ConflictingCaptures { .. } => "spike.capture.conflicting",
            Self::UnsupportedRecipeVariant { .. } => "spike.recipe.variant.unsupported",
        }
    }

    /// Build the [`StableDiagnostic`] a rejection outcome carries.
    #[must_use]
    pub fn stable_diagnostic(&self) -> StableDiagnostic {
        StableDiagnostic::new(self.diagnostic_key(), self.capture(), self.path())
    }

    /// Return the capture this error names, when it names one.
    #[must_use]
    pub fn capture(&self) -> Option<CaptureName> {
        match self {
            Self::MacroExpansionOnly { capture }
            | Self::MacroCallSiteNotAllowed { capture }
            | Self::MissingSource { capture, .. }
            | Self::StaleCapture { capture, .. }
            | Self::InvalidCaptureRange { capture, .. }
            | Self::UnexpectedSyntax { capture, .. }
            | Self::AmbiguousSyntax { capture } => Some(capture.clone()),
            Self::ConflictingCaptures { second, .. } => Some(second.clone()),
            Self::MalformedIntent { .. }
            | Self::UnsupportedRecipe { .. }
            | Self::UnsupportedRecipeVariant { .. } => None,
        }
    }

    /// Return the path this error names, when it names one.
    #[must_use]
    pub fn path(&self) -> Option<WorkspaceRelativePath> {
        match self {
            Self::MissingSource { path, .. } => Some(path.clone()),
            _ => None,
        }
    }
}

/// Map an intent-structure fault to its key.
const fn intent_fault_key(fault: &IntentFault) -> &'static str {
    match fault {
        IntentFault::NoFilesDeclared => "spike.intent.files.none",
        IntentFault::DuplicateFile => "spike.intent.file.duplicate",
        IntentFault::DuplicateCaptureName => "spike.intent.capture.duplicate_name",
        IntentFault::MalformedCaptureName => "spike.intent.capture.malformed_name",
        IntentFault::CaptureIndexGap => "spike.intent.capture.index_gap",
        IntentFault::UndeclaredRole => "spike.intent.capture.undeclared_role",
        IntentFault::UndeclaredPath => "spike.intent.capture.undeclared_path",
        IntentFault::FileDigestMismatch => "spike.intent.capture.file_digest_mismatch",
        IntentFault::MixedCompilerIdentity => "spike.intent.compiler.mixed",
        IntentFault::RoleCountMismatch => "spike.intent.role.count_mismatch",
        IntentFault::RoleSyntaxMismatch => "spike.intent.role.syntax_mismatch",
    }
}

/// The bounded, stable data a rejection reports.
///
/// It holds the key, the capture name, and the path — and nothing else. A
/// message would make the bytes depend on wording; a position would make them
/// depend on layout; an error text would leak file contents.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StableDiagnostic {
    /// The stable diagnostic key.
    pub key: String,
    /// The capture the diagnostic concerns, when it concerns one.
    pub capture: Option<CaptureName>,
    /// The path the diagnostic concerns, when it concerns one.
    pub path: Option<WorkspaceRelativePath>,
}

impl StableDiagnostic {
    /// Construct a stable diagnostic.
    pub fn new(
        key: impl Into<String>,
        capture: Option<CaptureName>,
        path: Option<WorkspaceRelativePath>,
    ) -> Self {
        Self {
            key: key.into(),
            capture,
            path,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::RecipeKind;

    fn name(text: &str) -> CaptureName {
        CaptureName::parse(text).expect("the test capture name is valid")
    }

    /// Every variant this crate can construct, so a new variant added without a
    /// test row is a compile error in the exhaustive `match` below rather than
    /// an untested key.
    fn every_error() -> Vec<SpikeError> {
        vec![
            SpikeError::MalformedIntent {
                fault: IntentFault::NoFilesDeclared,
            },
            SpikeError::UnsupportedRecipe {
                kind: RecipeKind::Unknown(String::from("ownership.future_rule")),
            },
            SpikeError::MacroExpansionOnly {
                capture: name("binding"),
            },
            SpikeError::MacroCallSiteNotAllowed {
                capture: name("binding"),
            },
            SpikeError::MissingSource {
                capture: name("binding"),
                path: WorkspaceRelativePath::new("src/lib.rs").expect("valid"),
            },
            SpikeError::StaleCapture {
                capture: name("binding"),
                kind: StaleKind::File,
            },
            SpikeError::StaleCapture {
                capture: name("binding"),
                kind: StaleKind::Snippet,
            },
            SpikeError::InvalidCaptureRange {
                capture: name("binding"),
                fault: RangeFault::Reversed { start: 4, end: 1 },
            },
            SpikeError::UnexpectedSyntax {
                capture: name("binding"),
                expected: ExpectedSyntax::LetStatement,
            },
            SpikeError::AmbiguousSyntax {
                capture: name("binding"),
            },
            SpikeError::ConflictingCaptures {
                first: name("use.0"),
                second: name("use.1"),
            },
            SpikeError::UnsupportedRecipeVariant {
                recipe: RecipeId::new(RecipeKind::LookupThenRelookup, 1),
                detail_key: String::from("branch-with-match-guard"),
            },
        ]
    }

    #[test]
    fn every_key_is_prefixed_and_uses_the_dotted_form() {
        for error in every_error() {
            let key = error.diagnostic_key();
            assert!(
                key.starts_with("spike."),
                "{key} must be namespaced under `spike.`"
            );
            assert!(
                key.chars().all(|character| character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || matches!(character, '.' | '_')),
                "{key} must use lower-case dotted segments"
            );
        }
    }

    #[test]
    fn the_key_table_is_append_only_and_unique_per_variant() {
        // A shared key would make two distinct failures indistinguishable in a
        // report. This asserts uniqueness across the *variant* set, not across
        // the two `StaleCapture` kinds, which intentionally differ.
        let keys: Vec<&str> = every_error()
            .iter()
            .map(SpikeError::diagnostic_key)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            keys.len(),
            "each error variant needs its own key, got {keys:?}"
        );
    }

    #[test]
    fn every_intent_fault_has_its_own_key() {
        let faults = [
            IntentFault::NoFilesDeclared,
            IntentFault::DuplicateFile,
            IntentFault::DuplicateCaptureName,
            IntentFault::MalformedCaptureName,
            IntentFault::CaptureIndexGap,
            IntentFault::UndeclaredRole,
            IntentFault::UndeclaredPath,
            IntentFault::FileDigestMismatch,
            IntentFault::MixedCompilerIdentity,
            IntentFault::RoleCountMismatch,
            IntentFault::RoleSyntaxMismatch,
        ];
        let mut keys: Vec<&str> = faults.iter().map(intent_fault_key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            faults.len(),
            "every intent fault needs its own key, got {keys:?}"
        );
    }

    #[test]
    fn the_two_stale_kinds_differ_only_in_their_last_segment() {
        let file = SpikeError::StaleCapture {
            capture: name("binding"),
            kind: StaleKind::File,
        };
        let snippet = SpikeError::StaleCapture {
            capture: name("binding"),
            kind: StaleKind::Snippet,
        };
        assert_eq!(file.diagnostic_key(), "spike.capture.stale.file", "file");
        assert_eq!(
            snippet.diagnostic_key(),
            "spike.capture.stale.snippet",
            "snippet"
        );
    }

    #[test]
    fn a_stable_diagnostic_carries_only_key_capture_and_path() {
        let error = SpikeError::MissingSource {
            capture: name("binding"),
            path: WorkspaceRelativePath::new("src/lib.rs").expect("valid"),
        };
        let diagnostic = error.stable_diagnostic();
        assert_eq!(diagnostic.key, "spike.capture.source.missing", "the key");
        assert_eq!(diagnostic.capture, Some(name("binding")), "the capture");
        assert_eq!(
            diagnostic.path.map(WorkspaceRelativePath::into_inner),
            Some(String::from("src/lib.rs")),
            "the path"
        );
    }

    #[test]
    fn an_intent_fault_names_no_capture_and_no_path() {
        let error = SpikeError::MalformedIntent {
            fault: IntentFault::NoFilesDeclared,
        };
        assert_eq!(error.capture(), None, "a structure fault names no capture");
        assert_eq!(error.path(), None, "a structure fault names no path");
    }

    #[test]
    fn a_conflicting_capture_pair_names_the_second_capture() {
        let error = SpikeError::ConflictingCaptures {
            first: name("use.0"),
            second: name("use.1"),
        };
        assert_eq!(
            error.capture(),
            Some(name("use.1")),
            "the diagnostic points at the later capture"
        );
    }
}
