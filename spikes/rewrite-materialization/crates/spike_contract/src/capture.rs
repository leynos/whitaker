//! The capture validator every backend calls before it touches syntax.
//!
//! ADR 0007 requires each materializer to reject stale and invalid captures,
//! and requires the harness *not* to preflight them, so that both backends
//! face the same rejection contract. One shared validator satisfies both: it
//! makes capture-fault behaviour byte-identical across backends by
//! construction, which 14.1.3's report must say rather than present as
//! independent evidence.
//!
//! The validation order is normative and is stated once, here, in
//! [`prepare_intent`]'s documentation. It has two phases: intent structure
//! first, so a malformed intent is reported as malformed rather than as a
//! consequence of the first capture; then each capture in intent order, so the
//! reported capture is the earliest one whose *content* is wrong.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    capture_name::CaptureName,
    digest::Sha256Digest,
    error::{IntentFault, SpikeError, StaleKind},
    model::{SemanticCapture, SourceMap, SpikeIntent},
    node::ExpansionProvenance,
    recipe::{RecipeSchema, builtin_schema},
};

/// A capture whose range and digests have been checked against its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedCapture<'s> {
    /// The capture as the intent declared it.
    pub capture: &'s SemanticCapture,
    /// The source text at the capture's range.
    pub snippet: &'s str,
}

impl<'s> ValidatedCapture<'s> {
    /// Return the capture's name.
    #[must_use]
    pub const fn name(&self) -> &'s CaptureName { &self.capture.name }

    /// Return the capture's range.
    #[must_use]
    pub const fn range(&self) -> crate::range::ByteRange { self.capture.range }
}

/// An intent whose structure and captures have both been validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedIntent<'s> {
    intent: &'s SpikeIntent,
    schema: RecipeSchema,
    captures: Vec<ValidatedCapture<'s>>,
}

impl<'s> PreparedIntent<'s> {
    /// Return the validated intent.
    #[must_use]
    pub const fn intent(&self) -> &'s SpikeIntent { self.intent }

    /// Return the validated captures, in intent order.
    #[must_use]
    pub fn captures(&self) -> &[ValidatedCapture<'s>] { &self.captures }

    /// Return the validated capture named `name`, if there is one.
    #[must_use]
    pub fn capture(&self, name: &CaptureName) -> Option<&ValidatedCapture<'s>> {
        self.captures
            .iter()
            .find(|validated| &validated.capture.name == name)
    }

    /// Return the recipe schema the intent was validated against.
    #[must_use]
    pub const fn schema(&self) -> &RecipeSchema { &self.schema }
}

/// Validate `intent` against `sources` and return its capture snippets.
///
/// The checks run in this order, and the first failure is reported:
///
/// 1. Intent structure:
///    1. the recipe kind is one this spike supports;
///    2. at least one file is declared, and no path is declared twice;
///    3. every capture name is well formed, unique, and its role's indices run from zero with no
///       gaps;
///    4. every capture path is declared;
///    5. each capture's file digest equals its file entry's digest, and each capture's file digest
///       matches every other capture's;
///    6. one compiler identity is used throughout;
///    7. every role supplies its declared count and expected syntax.
/// 2. Then, for each capture in intent order:
///    1. its expansion provenance is acceptable: macro-expansion-only is always rejected, and an
///       editable macro call site is rejected unless the recipe opts in;
///    2. its path exists in `sources`;
///    3. the file's digest matches the capture's;
///    4. its range is in bounds and on character boundaries;
///    5. the bytes at its range hash to its snippet digest.
///
/// Structure rule 4 is checked over every capture before rule 5 begins, so an
/// undeclared path on a later capture outranks a stale digest on an earlier
/// one. Nothing slices or hashes a range until step 2.4 has passed, which is
/// what makes [`crate::range::RangeFault`] reachable instead of a panic.
///
/// # Errors
///
/// Returns the [`SpikeError`] for the first rule broken.
pub fn prepare_intent<'s>(
    sources: &'s SourceMap,
    intent: &'s SpikeIntent,
) -> Result<PreparedIntent<'s>, SpikeError> {
    let schema = builtin_schema(&intent.recipe).ok_or_else(|| SpikeError::UnsupportedRecipe {
        kind: intent.recipe.kind.clone(),
    })?;
    validate_structure(intent, &schema)?;
    let captures = validate_captures(sources, intent, &schema)?;
    Ok(PreparedIntent {
        intent,
        schema,
        captures,
    })
}

/// Run every intent-structure rule, in [`prepare_intent`]'s order.
fn validate_structure(intent: &SpikeIntent, schema: &RecipeSchema) -> Result<(), SpikeError> {
    check_file_list(intent)?;
    check_capture_names(intent)?;
    check_capture_paths(intent)?;
    check_compiler_identity(intent)?;
    check_roles(intent, schema)
}

/// Check that files are declared once each.
fn check_file_list(intent: &SpikeIntent) -> Result<(), SpikeError> {
    if intent.files.is_empty() {
        return Err(malformed(IntentFault::NoFilesDeclared));
    }
    if intent.declared_paths().len() != intent.files.len() {
        return Err(malformed(IntentFault::DuplicateFile));
    }
    Ok(())
}

/// Check that capture names are unique and that each role's indices are dense.
fn check_capture_names(intent: &SpikeIntent) -> Result<(), SpikeError> {
    check_unique_capture_names(&intent.captures)?;
    let mut indexed = collect_role_indices(&intent.captures);
    if indexed.values_mut().any(|indices| !is_dense(indices)) {
        return Err(malformed(IntentFault::CaptureIndexGap));
    }
    Ok(())
}

/// Check that no capture name appears twice in `captures`.
fn check_unique_capture_names(captures: &[SemanticCapture]) -> Result<(), SpikeError> {
    let mut seen: BTreeSet<&CaptureName> = BTreeSet::new();
    for capture in captures {
        if !seen.insert(&capture.name) {
            return Err(malformed(IntentFault::DuplicateCaptureName));
        }
    }
    Ok(())
}

/// Group every indexed capture's index by its role.
fn collect_role_indices(captures: &[SemanticCapture]) -> BTreeMap<&str, Vec<u16>> {
    let mut indexed: BTreeMap<&str, Vec<u16>> = BTreeMap::new();
    for capture in captures {
        if let Some(index) = capture.name.index() {
            indexed.entry(capture.name.role()).or_default().push(index);
        }
    }
    indexed
}

/// Return whether `indices` run from zero with no gaps once sorted.
fn is_dense(indices: &mut [u16]) -> bool {
    indices.sort_unstable();
    let expected_end = u16::try_from(indices.len()).unwrap_or(u16::MAX);
    indices.iter().copied().eq(0..expected_end)
}

/// Check that every capture's path is declared, then that each agrees with its
/// file entry's digest.
///
/// The two passes encode rule 1.4 before rule 1.5: an undeclared path anywhere
/// in the intent outranks a digest mismatch on an earlier capture.
fn check_capture_paths(intent: &SpikeIntent) -> Result<(), SpikeError> {
    if intent
        .captures
        .iter()
        .any(|capture| intent.file(&capture.path).is_none())
    {
        return Err(malformed(IntentFault::UndeclaredPath));
    }
    for capture in &intent.captures {
        let Some(declared) = intent.file(&capture.path) else {
            continue;
        };
        if declared.base_file_sha256 != capture.base_file_sha256 {
            return Err(malformed(IntentFault::FileDigestMismatch));
        }
    }
    Ok(())
}

/// Check that every capture carries the same compiler identity.
fn check_compiler_identity(intent: &SpikeIntent) -> Result<(), SpikeError> {
    let mut identities = intent
        .captures
        .iter()
        .map(|capture| &capture.compiler_identity.rustc_commit_hash);
    let Some(first) = identities.next() else {
        return Ok(());
    };
    if identities.any(|identity| identity != first) {
        return Err(malformed(IntentFault::MixedCompilerIdentity));
    }
    Ok(())
}

/// Check each role's count, syntax, and macro-call-site policy.
fn check_roles(intent: &SpikeIntent, schema: &RecipeSchema) -> Result<(), SpikeError> {
    let mut counts: BTreeMap<&str, u16> = BTreeMap::new();
    for capture in &intent.captures {
        let Some(role) = schema.role(capture.name.role()) else {
            return Err(malformed(IntentFault::UndeclaredRole));
        };
        if role.expected != capture.expected_syntax {
            return Err(malformed(IntentFault::RoleSyntaxMismatch));
        }
        let count = counts.entry(capture.name.role()).or_insert(0);
        *count = count.saturating_add(1);
    }
    for role in &schema.roles {
        let found = counts.get(role.role.as_str()).copied().unwrap_or(0);
        if found != role.count {
            return Err(malformed(IntentFault::RoleCountMismatch));
        }
    }
    Ok(())
}

/// Run the per-capture content checks, in intent order.
fn validate_captures<'s>(
    sources: &'s SourceMap,
    intent: &'s SpikeIntent,
    schema: &RecipeSchema,
) -> Result<Vec<ValidatedCapture<'s>>, SpikeError> {
    intent
        .captures
        .iter()
        .map(|capture| validate_capture(sources, capture, schema))
        .collect()
}

/// Check one capture's provenance, source, digest, range, and snippet.
fn validate_capture<'s>(
    sources: &'s SourceMap,
    capture: &'s SemanticCapture,
    schema: &RecipeSchema,
) -> Result<ValidatedCapture<'s>, SpikeError> {
    match capture.expansion {
        ExpansionProvenance::MacroExpansionOnly => {
            return Err(SpikeError::MacroExpansionOnly {
                capture: capture.name.clone(),
            });
        }
        ExpansionProvenance::EditableMacroCallSite if !schema.allows_macro_call_site => {
            return Err(SpikeError::MacroCallSiteNotAllowed {
                capture: capture.name.clone(),
            });
        }
        ExpansionProvenance::SourceAuthored | ExpansionProvenance::EditableMacroCallSite => {}
    }
    let Some(source) = sources.get(&capture.path) else {
        return Err(SpikeError::MissingSource {
            capture: capture.name.clone(),
            path: capture.path.clone(),
        });
    };
    check_file_digest(capture, source)?;
    capture
        .range
        .validate_in(source)
        .map_err(|fault| SpikeError::InvalidCaptureRange {
            capture: capture.name.clone(),
            fault,
        })?;
    check_snippet_digest(capture, source)
}

/// Check the capture's declared file digest against the source's bytes.
fn check_file_digest(capture: &SemanticCapture, source: &str) -> Result<(), SpikeError> {
    if Sha256Digest::of_bytes(source.as_bytes()) == capture.base_file_sha256 {
        Ok(())
    } else {
        Err(SpikeError::StaleCapture {
            capture: capture.name.clone(),
            kind: StaleKind::File,
        })
    }
}

/// Check the capture's snippet digest and return the validated capture.
fn check_snippet_digest<'s>(
    capture: &'s SemanticCapture,
    source: &'s str,
) -> Result<ValidatedCapture<'s>, SpikeError> {
    let snippet = capture
        .range
        .slice(source)
        .map_err(|fault| SpikeError::InvalidCaptureRange {
            capture: capture.name.clone(),
            fault,
        })?;
    if Sha256Digest::of_bytes(snippet.as_bytes()) == capture.snippet_sha256 {
        Ok(ValidatedCapture { capture, snippet })
    } else {
        Err(SpikeError::StaleCapture {
            capture: capture.name.clone(),
            kind: StaleKind::Snippet,
        })
    }
}

/// Wrap an intent-structure fault as the corresponding error.
const fn malformed(fault: IntentFault) -> SpikeError { SpikeError::MalformedIntent { fault } }
