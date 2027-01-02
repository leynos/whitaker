//! Compiler-derived identity, node identity, and expansion provenance.
//!
//! ADR 0007 requires a capture to carry evidence that the syntax it names is
//! the syntax the compiler saw. Repeated spelling is not that evidence, so
//! every capture carries a [`CompilerIdentity`], a [`SemanticNodeIdentity`],
//! and an [`ExpansionProvenance`].
//!
//! Fixtures are hand-authored, so their node identities cannot come from a
//! real compiler run. They are recorded as *synthetic*: structured values of
//! the shape a rule would emit, explicitly marked so that no reader mistakes
//! them for compiler evidence. Backends treat them as opaque and compare them
//! only for equality, which is also what the production model will allow.

use serde::{Deserialize, Serialize};

/// The compiler that produced a capture's identities.
///
/// Only the commit hash is recorded: a nightly's release string can repeat
/// across commits, and a hash cannot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CompilerIdentity {
    /// The `rustc -vV` commit hash, usually abbreviated to nine characters.
    pub rustc_commit_hash: String,
}

impl CompilerIdentity {
    /// Construct an identity from a commit hash.
    #[must_use]
    pub fn new(commit_hash: impl Into<String>) -> Self {
        Self {
            rustc_commit_hash: commit_hash.into(),
        }
    }

    /// Return the commit hash.
    #[must_use]
    pub fn commit_hash(&self) -> &str { &self.rustc_commit_hash }
}

/// A stable identity for one syntactic node.
///
/// Items are identified by definition path; expressions by the definition path
/// of their owner plus a normalized syntax fingerprint. Both forms are
/// strings, so neither leaks a backend's node kind into the contract.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SemanticNodeIdentity {
    /// A named item such as a function, identified by its definition path.
    Item {
        /// The compiler definition path of the item.
        def_path: String,
        /// Whether the value was authored for a fixture rather than produced
        /// by a compiler run.
        synthetic: bool,
    },
    /// An expression, identified by its owner and a normalized fingerprint.
    Expression {
        /// The definition path of the item that owns the expression.
        owner_def_path: String,
        /// A normalized fingerprint of the expression's syntax.
        syntax_fingerprint: String,
        /// Whether the value was authored for a fixture.
        synthetic: bool,
    },
}

impl SemanticNodeIdentity {
    /// Construct a synthetic item identity for a fixture.
    #[must_use]
    pub fn synthetic_item(def_path: impl Into<String>) -> Self {
        Self::Item {
            def_path: def_path.into(),
            synthetic: true,
        }
    }

    /// Construct a synthetic expression identity for a fixture.
    #[must_use]
    pub fn synthetic_expression(
        owner_def_path: impl Into<String>,
        syntax_fingerprint: impl Into<String>,
    ) -> Self {
        Self::Expression {
            owner_def_path: owner_def_path.into(),
            syntax_fingerprint: syntax_fingerprint.into(),
            synthetic: true,
        }
    }

    /// Return whether the identity was authored rather than observed.
    #[must_use]
    pub const fn is_synthetic(&self) -> bool {
        match self {
            Self::Item { synthetic, .. } | Self::Expression { synthetic, .. } => *synthetic,
        }
    }
}

/// Where a capture's syntax came from.
///
/// A capture derived only from macro expansion is rejected before any backend
/// can edit it, because the expansion has no editable source. ADR 0007 also
/// lets a recipe opt in to editing a macro *call site*; none of this item's
/// four recipes does, and RFC 0009 §7.3 is the reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpansionProvenance {
    /// The syntax is written literally in the source file.
    SourceAuthored,
    /// The syntax is an editable macro call site in the source file.
    EditableMacroCallSite,
    /// The syntax exists only after macro expansion.
    MacroExpansionOnly,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synthetic_item_reports_itself_synthetic() {
        let identity = SemanticNodeIdentity::synthetic_item("crate::summarise");
        assert!(identity.is_synthetic(), "authored identities are synthetic");
        assert_eq!(
            identity,
            SemanticNodeIdentity::Item {
                def_path: String::from("crate::summarise"),
                synthetic: true
            },
            "the constructor must build the documented shape"
        );
    }

    #[test]
    fn a_synthetic_expression_carries_its_owner() {
        let identity =
            SemanticNodeIdentity::synthetic_expression("crate::summarise", "path(label)");
        assert!(identity.is_synthetic(), "authored identities are synthetic");
        assert_eq!(
            identity,
            SemanticNodeIdentity::Expression {
                owner_def_path: String::from("crate::summarise"),
                syntax_fingerprint: String::from("path(label)"),
                synthetic: true
            },
            "the constructor must build the documented shape"
        );
    }

    #[test]
    fn the_three_provenances_are_distinct() {
        let provenances = [
            ExpansionProvenance::SourceAuthored,
            ExpansionProvenance::EditableMacroCallSite,
            ExpansionProvenance::MacroExpansionOnly,
        ];
        for (index, first) in provenances.iter().enumerate() {
            for second in provenances.iter().skip(index.saturating_add(1)) {
                assert_ne!(first, second, "provenances must not alias each other");
            }
        }
    }

    #[test]
    fn the_compiler_identity_exposes_its_hash() {
        let identity = CompilerIdentity::new("57d06900f");
        assert_eq!(
            identity.commit_hash(),
            "57d06900f",
            "the hash must round-trip"
        );
    }
}
