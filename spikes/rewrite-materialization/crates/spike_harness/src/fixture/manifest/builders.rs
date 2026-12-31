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

use super::model::{CaptureSpec, Expectation, Manifest, NodeIdentitySpec, RecipeSpec};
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
    let manifest = toml::from_str(text).map_err(|error| HarnessError::Manifest {
        path: path.to_owned(),
        message: error.to_string(),
    })?;
    validate_compile_expectations(path, &manifest)?;
    Ok(manifest)
}

/// The checker profiles every success fixture must declare.
const COMPILE_PROFILES: [&str; 2] = ["nll", "polonius-next"];

/// The two sides of a fixture every success fixture must declare.
const COMPILE_SIDES: [&str; 2] = ["before", "after"];

/// Refuse a success fixture whose compiler expectation matrix is incomplete.
///
/// A success fixture is only compiled where its matrix names a profile and
/// side; an empty or partial matrix would let the compiler and warning gates
/// pass without compiling the fixture at all, or without one of its sides.
fn validate_compile_expectations(path: &Utf8Path, manifest: &Manifest) -> Result<(), HarnessError> {
    let Expectation::Success { compiles, .. } = &manifest.expect else {
        return Ok(());
    };
    let problems = compile_matrix_problems(compiles);
    if problems.is_empty() {
        return Ok(());
    }
    Err(HarnessError::ManifestConstruct {
        path: path.to_owned(),
        detail: format!(
            "a success fixture must declare exactly one compiler expectation per profile and \
             side: {}",
            problems.join("; ")
        ),
    })
}

/// Return every gap or unknown entry in a success fixture's compile matrix.
fn compile_matrix_problems(compiles: &[super::model::CompileExpectation]) -> Vec<String> {
    let mut problems = Vec::new();
    for profile in COMPILE_PROFILES {
        for side in COMPILE_SIDES {
            let count = compiles
                .iter()
                .filter(|entry| entry.profile == profile && entry.side == side)
                .count();
            if count != 1 {
                problems.push(format!(
                    "{profile} {side} has {count} expectations, exactly 1 required"
                ));
            }
        }
    }
    let unknown = compiles.iter().filter(|entry| {
        !COMPILE_PROFILES.contains(&entry.profile.as_str())
            || !COMPILE_SIDES.contains(&entry.side.as_str())
    });
    for entry in unknown {
        problems.push(format!(
            "unknown profile/side `{}` `{}`",
            entry.profile, entry.side
        ));
    }
    problems
}

/// Refuse any manifest whose text contains a TOML multi-line string.
///
/// The check is textual rather than structural because the parser has already
/// normalized the value by the time it is visible: a `"""` in the source is
/// the only place the construct is still observable.
fn reject_multiline_strings(path: &Utf8Path, text: &str) -> Result<(), HarnessError> {
    line_opening_multiline_string(text).map_or(Ok(()), |at| Err(multiline_string_error(path, at)))
}

/// Build the refusal for a multi-line string on a one-based line.
fn multiline_string_error(path: &Utf8Path, at: usize) -> HarnessError {
    HarnessError::ManifestConstruct {
        path: path.to_owned(),
        detail: format!(
            "line {at} uses a multi-line string; TOML parsers may normalize newlines inside it, \
             so record text with explicit \\n and \\r\\n escapes"
        ),
    }
}

/// Find the one-based line where a multi-line string opens, if there is one.
///
/// Stopping at the first `#` on a line would treat a `#` inside a quoted
/// string (`codes = ["#"]`) as a comment and miss a delimiter after it.
/// String state therefore carries across lines: a quoted `#` is ignored and a
/// triple delimiter is reported as soon as it opens.
fn line_opening_multiline_string(text: &str) -> Option<usize> {
    let mut quote = Quote::None;
    for (index, line) in text.lines().enumerate() {
        if scan_line(line, &mut quote) {
            return Some(index + 1);
        }
    }
    None
}

/// Advance the open single-line `quote` across one manifest line.
///
/// Returns true when the line opens a triple-quoted string.
fn scan_line(line: &str, quote: &mut Quote) -> bool {
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match (*quote, ch) {
            (Quote::None, '#') => return false,
            (Quote::None, '"' | '\'') => {
                if two_more_quotes(ch, &chars) {
                    return true;
                }
                *quote = if ch == '"' {
                    Quote::Basic
                } else {
                    Quote::Literal
                };
            }
            (Quote::Basic, '\\') => drop(chars.next()),
            (Quote::Basic, '"') | (Quote::Literal, '\'') => *quote = Quote::None,
            (Quote::Basic | Quote::Literal | Quote::None, _) => {}
        }
    }
    false
}

/// Report whether the next two characters repeat `quote`.
fn two_more_quotes(quote: char, chars: &std::iter::Peekable<std::str::Chars<'_>>) -> bool {
    let mut look = chars.clone();
    look.next() == Some(quote) && look.next() == Some(quote)
}

/// Which single-line TOML string a manifest scanner is currently inside.
#[derive(Clone, Copy)]
enum Quote {
    None,
    Basic,
    Literal,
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
        .map(|spec| build_capture(manifest, spec, &compiler, file_digests))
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
            let path = workspace_path(manifest, raw_path)?;
            let digest = digest_of(manifest, raw_path, declared)?;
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
    manifest: &Manifest,
    spec: &CaptureSpec,
    compiler: &CompilerIdentity,
    file_digests: &BTreeMap<WorkspaceRelativePath, Sha256Digest>,
) -> Result<SemanticCapture, HarnessError> {
    let fixture = manifest.fixture.as_str();
    let path = workspace_path(manifest, &spec.path)?;
    let name = CaptureName::parse(&spec.name).map_err(|fault| HarnessError::Inconsistent {
        fixture: String::from(fixture),
        detail: format!("capture name `{}` is malformed: {fault}", spec.name),
    })?;
    let base_file_sha256 = file_digests
        .get(&path)
        .copied()
        .unwrap_or_else(|| Sha256Digest::of_bytes(b""));
    let snippet_sha256 = match spec.stale_snippet_sha256.as_deref() {
        Some(declared) => digest_of(manifest, &spec.name, declared)?,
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
    let confidence = SemanticConfidence::parse(&spec.confidence)
        .ok_or_else(|| inconsistency(format!("unknown confidence `{}`", spec.confidence)))?;
    let checker_requirement =
        CheckerRequirement::parse(&spec.checker_requirement).ok_or_else(|| {
            inconsistency(format!(
                "unknown checker requirement `{}`",
                spec.checker_requirement
            ))
        })?;
    let may_change = spec
        .may_change
        .iter()
        .map(|text| {
            MayChange::parse(text)
                .ok_or_else(|| inconsistency(format!("unknown `may_change` entry `{text}`")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let signature_change = SignatureChange::parse(&spec.signature_change).ok_or_else(|| {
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

/// Parse a workspace-relative path, naming the fixture on failure.
fn workspace_path(manifest: &Manifest, raw: &str) -> Result<WorkspaceRelativePath, HarnessError> {
    WorkspaceRelativePath::new(raw).map_err(|fault| HarnessError::Inconsistent {
        fixture: manifest.fixture.clone(),
        detail: format!("path `{raw}` is not workspace-relative: {fault}"),
    })
}

/// Parse a declared digest, naming the fixture and path on failure.
fn digest_of(manifest: &Manifest, path: &str, raw: &str) -> Result<Sha256Digest, HarnessError> {
    Sha256Digest::parse(raw).map_err(|fault| HarnessError::Inconsistent {
        fixture: manifest.fixture.clone(),
        detail: format!("`{path}` declares digest `{raw}`: {fault}"),
    })
}
