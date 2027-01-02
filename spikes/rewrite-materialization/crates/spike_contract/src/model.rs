//! The intent and capture model a rewriting rule emits.
//!
//! [`SpikeIntent`] is the whole input to materialization: a recipe, the files
//! it may edit, and the compiler-anchored captures that justify each edit.
//! It carries no JSON payload, no session, and no file path outside the
//! workspace, which is what lets it cross a process boundary unchanged.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    capture_name::CaptureName,
    digest::Sha256Digest,
    node::{CompilerIdentity, ExpansionProvenance, SemanticNodeIdentity},
    path::WorkspaceRelativePath,
    range::ByteRange,
    recipe::RecipeId,
    syntax::ExpectedSyntax,
};

/// A source file the intent may edit, and the digest it must currently have.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FileIntent {
    /// The `/`-separated path relative to the fixture root.
    pub path: WorkspaceRelativePath,
    /// The SHA-256 of the file's bytes as the emitting rule saw them.
    pub base_file_sha256: Sha256Digest,
}

impl FileIntent {
    /// Construct a declared file.
    #[must_use]
    pub const fn new(path: WorkspaceRelativePath, base_file_sha256: Sha256Digest) -> Self {
        Self {
            path,
            base_file_sha256,
        }
    }
}

/// One named, compiler-anchored byte range in one source file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SemanticCapture {
    /// The capture's role and optional index.
    pub name: CaptureName,
    /// The file the range is in.
    pub path: WorkspaceRelativePath,
    /// The compiler that produced the identities.
    pub compiler_identity: CompilerIdentity,
    /// The stable identity of the captured node.
    pub node_identity: SemanticNodeIdentity,
    /// Whether the syntax is source-authored, a macro call site, or expansion-only.
    pub expansion: ExpansionProvenance,
    /// The file's digest, which must match both the intent and the source.
    pub base_file_sha256: Sha256Digest,
    /// The half-open byte range within the file.
    pub range: ByteRange,
    /// The digest of the bytes at `range`.
    pub snippet_sha256: Sha256Digest,
    /// The syntactic unit the range must denote.
    pub expected_syntax: ExpectedSyntax,
}

/// A complete rewrite proposal, before any edit is materialized.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SpikeIntent {
    /// The recipe that produced the intent.
    pub recipe: RecipeId,
    /// The files the intent may edit, in declaration order.
    pub files: Vec<FileIntent>,
    /// The captures that justify the edits, in emission order.
    pub captures: Vec<SemanticCapture>,
}

impl SpikeIntent {
    /// Construct an intent from its parts.
    #[must_use]
    pub const fn new(
        recipe: RecipeId,
        files: Vec<FileIntent>,
        captures: Vec<SemanticCapture>,
    ) -> Self {
        Self {
            recipe,
            files,
            captures,
        }
    }

    /// Return the declared file with `path`, if it is declared.
    #[must_use]
    pub fn file(&self, path: &WorkspaceRelativePath) -> Option<&FileIntent> {
        self.files.iter().find(|file| &file.path == path)
    }

    /// Return the set of declared paths.
    #[must_use]
    pub fn declared_paths(&self) -> std::collections::BTreeSet<WorkspaceRelativePath> {
        self.files.iter().map(|file| file.path.clone()).collect()
    }
}

/// The immutable source files a backend is given, keyed by path.
///
/// A `BTreeMap`, never a `HashMap`: iteration order reaches reports, and a
/// hash map would make the bytes depend on a per-process seed.
pub type SourceMap = BTreeMap<WorkspaceRelativePath, String>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{node::SemanticNodeIdentity, recipe::RecipeKind};

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text).expect("the test path is valid")
    }

    fn digest(text: &str) -> Sha256Digest { Sha256Digest::of_bytes(text.as_bytes()) }

    fn capture(name: &str, file: &str, range: ByteRange) -> SemanticCapture {
        SemanticCapture {
            name: CaptureName::parse(name).expect("the test capture name is valid"),
            path: path(file),
            compiler_identity: CompilerIdentity::new("57d06900f"),
            node_identity: SemanticNodeIdentity::synthetic_item("crate::summarise"),
            expansion: ExpansionProvenance::SourceAuthored,
            base_file_sha256: digest("source"),
            range,
            snippet_sha256: digest("snip"),
            expected_syntax: ExpectedSyntax::Expression,
        }
    }

    fn intent() -> SpikeIntent {
        SpikeIntent::new(
            RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
            vec![
                FileIntent::new(path("src/lib.rs"), digest("source")),
                FileIntent::new(path("src/alpha.rs"), digest("other")),
            ],
            vec![capture("binding", "src/lib.rs", ByteRange::new(0, 4))],
        )
    }

    #[test]
    fn a_declared_file_resolves_by_path() {
        let intent = intent();
        assert_eq!(
            intent
                .file(&path("src/lib.rs"))
                .map(|file| file.path.as_str()),
            Some("src/lib.rs"),
            "a declared file must resolve"
        );
        assert!(
            intent.file(&path("src/missing.rs")).is_none(),
            "an undeclared file must not resolve"
        );
    }

    #[test]
    fn declared_paths_are_ordered_and_deduplicated() {
        let mut duplicated = intent();
        // A second entry for the same path must collapse: the set is what the
        // kernel checks a plan's file list against, so a repeated declaration
        // must not become a repeated allowance.
        duplicated
            .files
            .push(FileIntent::new(path("src/lib.rs"), digest("source")));
        let declared = duplicated.declared_paths();
        let paths: Vec<String> = declared.iter().map(ToString::to_string).collect();
        assert_eq!(
            paths,
            ["src/alpha.rs", "src/lib.rs"],
            "declared paths must be sorted and free of duplicates"
        );
    }

    #[test]
    fn a_source_map_iterates_in_path_order() {
        let mut sources = SourceMap::new();
        for text in ["src/zeta.rs", "src/alpha.rs", "src/lib.rs"] {
            sources.insert(path(text), String::from(text));
        }
        let visited: Vec<&str> = sources.keys().map(WorkspaceRelativePath::as_str).collect();
        assert_eq!(
            visited,
            ["src/alpha.rs", "src/lib.rs", "src/zeta.rs"],
            "source iteration must not depend on insertion order"
        );
    }
}
