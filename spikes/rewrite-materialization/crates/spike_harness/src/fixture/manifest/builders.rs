//! Loading fixtures: parsing manifests and building the intent they describe.
//!
//! A manifest records a fixture's source digests, its line-ending style, the
//! intent a rule would have emitted, the literal text at each capture, and
//! what the run must produce. Every fixture fact lives here and in the
//! fixture's files — never in harness code (ADR 0007 §Mandatory gates).
//!
//! Two constructs are refused rather than interpreted: multi-line strings,
//! which a TOML parser may normalize, and unknown keys, which would otherwise
//! be silently missing assertions.

use std::collections::BTreeMap;

use camino::Utf8Path;
use spike_contract::{
    ByteRange,
    CaptureName,
    CheckerRequirement,
    CompilerIdentity,
    FileIntent,
    MayChange,
    RecipeId,
    RecipeKind,
    RecipeMetadata,
    SemanticCapture,
    SemanticConfidence,
    SemanticNodeIdentity,
    Sha256Digest,
    SignatureChange,
    SpikeIntent,
    WorkspaceRelativePath,
};

use super::model::{CaptureSpec, Manifest, NodeIdentitySpec, RecipeSpec};
use crate::spike_error::HarnessError;

/// Parse a manifest from its text.
///
/// # Errors
///
/// Returns [`HarnessError::Manifest`] for a TOML syntax error,
/// [`HarnessError::ManifestConstruct`] for a refused construct, and
/// [`HarnessError::Inconsistent`] when a field's value is not one the model
/// accepts.
pub fn parse_manifest(path: &Utf8Path, text: &str) -> Result<Manifest, HarnessError> {
    reject_multiline_strings(path, text)?;
    toml::from_str(text).map_err(|error| HarnessError::Manifest {
        path: path.to_owned(),
        message: error.to_string(),
    })
}

/// Refuse any manifest whose text contains a TOML multi-line string.
///
/// The check is textual rather than structural because the parser has already
/// normalized the value by the time it is visible: a `"""` in the source is
/// the only place the construct is still observable.
fn reject_multiline_strings(path: &Utf8Path, text: &str) -> Result<(), HarnessError> {
    for (line_number, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        // A `#` comment may legitimately mention the delimiter.
        let code = trimmed.split('#').next().unwrap_or_default();
        if code.contains("\"\"\"") || code.contains("'''") {
            return Err(HarnessError::ManifestConstruct {
                path: path.to_owned(),
                detail: format!(
                    "line {} uses a multi-line string; TOML parsers may normalize newlines inside \
                     it, so record text with explicit \\n and \\r\\n escapes",
                    line_number + 1
                ),
            });
        }
    }
    Ok(())
}

/// Build the intent a manifest describes.
///
/// `file_digests` supplies each declared file's actual digest, so the intent
/// and the files are checked against each other here rather than in the
/// backend: a manifest that disagrees with its own fixture is a harness fault,
/// not a backend rejection.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] when a name, path, or value is not
/// one the model accepts.
pub fn build_intent(
    manifest: &Manifest,
    file_digests: &BTreeMap<WorkspaceRelativePath, Sha256Digest>,
) -> Result<SpikeIntent, HarnessError> {
    let recipe = RecipeId::new(
        RecipeKind::from_dotted(&manifest.recipe.kind),
        manifest.recipe.version,
    );
    let compiler = CompilerIdentity::new(manifest.compiler_identity.clone());
    let files = build_files(manifest, file_digests)?;
    let captures = manifest
        .captures
        .iter()
        .map(|spec| build_capture(&manifest.fixture, spec, &compiler, file_digests))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SpikeIntent::new(recipe, files, captures))
}

/// Build the declared-file list, checking each digest against the fixture.
fn build_files(
    manifest: &Manifest,
    file_digests: &BTreeMap<WorkspaceRelativePath, Sha256Digest>,
) -> Result<Vec<FileIntent>, HarnessError> {
    manifest
        .files
        .iter()
        .map(|(raw_path, declared)| {
            let path = workspace_path(&manifest.fixture, raw_path)?;
            let digest = digest_of(&manifest.fixture, raw_path, declared)?;
            let actual = file_digests
                .get(&path)
                .copied()
                .unwrap_or_else(|| Sha256Digest::of_bytes(b""));
            if declared != &actual.to_string() {
                return Err(HarnessError::Inconsistent {
                    fixture: manifest.fixture.clone(),
                    detail: format!(
                        "`{raw_path}` declares digest {declared}, but the file hashes to {actual}"
                    ),
                });
            }
            Ok(FileIntent::new(path, digest))
        })
        .collect()
}

/// Build one capture, resolving its identity, expansion, and syntax.
fn build_capture(
    fixture: &str,
    spec: &CaptureSpec,
    compiler: &CompilerIdentity,
    file_digests: &BTreeMap<WorkspaceRelativePath, Sha256Digest>,
) -> Result<SemanticCapture, HarnessError> {
    let path = workspace_path(fixture, &spec.path)?;
    let name = CaptureName::parse(&spec.name).map_err(|fault| HarnessError::Inconsistent {
        fixture: String::from(fixture),
        detail: format!("capture name `{}` is malformed: {fault}", spec.name),
    })?;
    let base_file_sha256 = file_digests
        .get(&path)
        .copied()
        .unwrap_or_else(|| Sha256Digest::of_bytes(b""));
    let snippet_sha256 = match spec.stale_snippet_sha256.as_deref() {
        Some(declared) => digest_of(fixture, &spec.name, declared)?,
        None => Sha256Digest::of_bytes(spec.text.as_bytes()),
    };
    Ok(SemanticCapture {
        name,
        path,
        compiler_identity: compiler.clone(),
        node_identity: node_identity(&spec.node_identity),
        expansion: spec.expansion.into(),
        base_file_sha256,
        range: ByteRange::new(spec.range[0], spec.range[1]),
        snippet_sha256,
        expected_syntax: spec.expected_syntax.into(),
    })
}

/// Convert a manifest node identity to the contract's, marked synthetic.
fn node_identity(spec: &NodeIdentitySpec) -> SemanticNodeIdentity {
    match spec {
        NodeIdentitySpec::Item { def_path } => {
            SemanticNodeIdentity::synthetic_item(def_path.clone())
        }
        NodeIdentitySpec::Expression {
            owner_def_path,
            syntax_fingerprint,
        } => SemanticNodeIdentity::synthetic_expression(
            owner_def_path.clone(),
            syntax_fingerprint.clone(),
        ),
    }
}

/// Build recipe metadata from its manifest form.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] for an unknown confidence, checker
/// requirement, `may_change` entry, or signature change, and for an unsorted
/// `may_change` list.
pub fn build_metadata(fixture: &str, spec: &RecipeSpec) -> Result<RecipeMetadata, HarnessError> {
    let inconsistency = |detail: String| HarnessError::Inconsistent {
        fixture: String::from(fixture),
        detail,
    };
    let confidence = parse_confidence(&spec.confidence)
        .ok_or_else(|| inconsistency(format!("unknown confidence `{}`", spec.confidence)))?;
    let checker_requirement = parse_checker(&spec.checker_requirement).ok_or_else(|| {
        inconsistency(format!(
            "unknown checker requirement `{}`",
            spec.checker_requirement
        ))
    })?;
    let may_change = spec
        .may_change
        .iter()
        .map(|text| {
            parse_may_change(text)
                .ok_or_else(|| inconsistency(format!("unknown `may_change` entry `{text}`")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let signature_change = parse_signature(&spec.signature_change).ok_or_else(|| {
        inconsistency(format!(
            "unknown signature change `{}`",
            spec.signature_change
        ))
    })?;
    RecipeMetadata::from_parts(
        confidence,
        checker_requirement,
        may_change,
        signature_change,
    )
    .map_err(|fault| inconsistency(fault.to_string()))
}

/// Parse a confidence name.
fn parse_confidence(text: &str) -> Option<SemanticConfidence> {
    match text {
        "mechanical" => Some(SemanticConfidence::Mechanical),
        "locally_reasoned" => Some(SemanticConfidence::LocallyReasoned),
        "review_required" => Some(SemanticConfidence::ReviewRequired),
        _ => None,
    }
}

/// Parse a checker requirement name.
fn parse_checker(text: &str) -> Option<CheckerRequirement> {
    match text {
        "nll" => Some(CheckerRequirement::Nll),
        "polonius-next" => Some(CheckerRequirement::PoloniusNext),
        _ => None,
    }
}

/// Parse a `may_change` entry.
fn parse_may_change(text: &str) -> Option<MayChange> {
    match text {
        "evaluation_order" => Some(MayChange::EvaluationOrder),
        "panic" => Some(MayChange::Panic),
        "drop_order" => Some(MayChange::DropOrder),
        "map_order" => Some(MayChange::MapOrder),
        "allocation" => Some(MayChange::Allocation),
        _ => None,
    }
}

/// Parse a signature-change name.
fn parse_signature(text: &str) -> Option<SignatureChange> {
    match text {
        "none" => Some(SignatureChange::None),
        "private" => Some(SignatureChange::Private),
        _ => None,
    }
}

/// Parse a workspace-relative path, naming the fixture on failure.
fn workspace_path(fixture: &str, raw: &str) -> Result<WorkspaceRelativePath, HarnessError> {
    WorkspaceRelativePath::new(raw).map_err(|fault| HarnessError::Inconsistent {
        fixture: String::from(fixture),
        detail: format!("path `{raw}` is not workspace-relative: {fault}"),
    })
}

/// Parse a declared digest, naming the fixture and path on failure.
fn digest_of(fixture: &str, path: &str, raw: &str) -> Result<Sha256Digest, HarnessError> {
    Sha256Digest::parse(raw).map_err(|fault| HarnessError::Inconsistent {
        fixture: String::from(fixture),
        detail: format!("`{path}` declares digest `{raw}`: {fault}"),
    })
}
