//! The authoring-time check that a fixture is internally consistent.
//!
//! This is not a pipeline step. It runs from `make spike-rewrite-fixtures` and
//! from the BDD corpus feature, and it answers a different question from every
//! pipeline gate: not "what did the backend do" but "is the answer we will
//! judge it against even right".
//!
//! For a success fixture it checks, in order:
//!
//! 1. every capture's range, digests, and literal text agree;
//! 2. the declared edits canonicalize;
//! 3. applying them reproduces `after/` byte for byte;
//! 4. `after/` and the applied tree hold the same complete file set; and
//! 5. the declared edits are exactly the canonical range set.
//!
//! A mismatch reports the bytes actually found, because a hand-authored
//! offset that is one byte out is the likeliest authoring mistake and a bare
//! "mismatch" would not say which way.

use std::collections::BTreeSet;

use spike_contract::{
    Sha256Digest,
    SourceMap,
    TextEdit,
    TextEditPlan,
    WorkspaceRelativePath,
    plan::FileEdits,
};
use spike_plan::{apply_canonical_plan, canonicalize_plan, edit_range_set};

use crate::{
    fixture::{
        loader::LoadedFixtureTree,
        manifest::{EditSpec, Expectation, Manifest},
        snapshot::{SnapshotReport, check_snapshot},
    },
    spike_error::HarnessError,
};

/// One fixture's consistency result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureCheck {
    /// The fixture's identifier.
    pub fixture: String,
    /// What step 1 verified.
    pub snapshot: SnapshotReport,
    /// How many captures were checked, for a success fixture.
    pub verified_captures: usize,
    /// How many edits the manifest declares.
    pub declared_edits: usize,
}

/// Check one fixture's internal consistency.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] or
/// [`HarnessError::RangeTextMismatch`] naming the file, the offsets, and the
/// bytes actually found.
pub fn check_fixture(loaded: &LoadedFixtureTree) -> Result<FixtureCheck, HarnessError> {
    let manifest = &loaded.fixture.manifest;
    let snapshot = check_snapshot(manifest, &loaded.before, manifest.line_endings)?;
    match &manifest.expect {
        Expectation::BackendRejection { .. } => Ok(FixtureCheck {
            fixture: manifest.fixture.clone(),
            snapshot,
            verified_captures: 0,
            declared_edits: 0,
        }),
        Expectation::Success { edits, .. } => {
            let verified_captures = check_captures(loaded)?;
            let plan = plan_from_specs(&manifest.fixture, edits)?;
            check_applies(loaded, &plan, edits)?;
            Ok(FixtureCheck {
                fixture: manifest.fixture.clone(),
                snapshot,
                verified_captures,
                declared_edits: edits.len(),
            })
        }
    }
}

/// Check every capture's range, digests, and literal text.
fn check_captures(loaded: &LoadedFixtureTree) -> Result<usize, HarnessError> {
    let manifest = &loaded.fixture.manifest;
    for capture in &manifest.captures {
        let path = WorkspaceRelativePath::new(&capture.path).map_err(|fault| {
            HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!(
                    "capture `{}` names `{}`: {fault}",
                    capture.name, capture.path
                ),
            }
        })?;
        let Some(source) = loaded.before.get(&path) else {
            return Err(HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!(
                    "capture `{}` names `{}`, which `before/` does not hold",
                    capture.name, capture.path
                ),
            });
        };
        check_capture_text(manifest, capture, &path, source)?;
    }
    Ok(manifest.captures.len())
}

/// Check one capture's range and literal text against its source.
fn check_capture_text(
    manifest: &crate::fixture::manifest::Manifest,
    capture: &crate::fixture::manifest::CaptureSpec,
    path: &WorkspaceRelativePath,
    source: &str,
) -> Result<(), HarnessError> {
    let start = capture.range[0];
    let end = capture.range[1];
    let found = source
        .get(start..end)
        .ok_or_else(|| HarnessError::RangeTextMismatch {
            fixture: manifest.fixture.clone(),
            path: path.clone(),
            start,
            end,
            expected: capture.text.clone(),
            found: format!("<range unusable in a {}-byte file>", source.len()),
        })?;
    if found == capture.text {
        return Ok(());
    }
    Err(HarnessError::RangeTextMismatch {
        fixture: manifest.fixture.clone(),
        path: path.clone(),
        start,
        end,
        expected: capture.text.clone(),
        found: escape(found),
    })
}

/// Build the raw plan a manifest's declared edits describe.
fn plan_from_specs(fixture: &str, edits: &[EditSpec]) -> Result<TextEditPlan, HarnessError> {
    let mut grouped: std::collections::BTreeMap<WorkspaceRelativePath, Vec<TextEdit>> =
        std::collections::BTreeMap::new();
    for spec in edits {
        let path =
            WorkspaceRelativePath::new(&spec.path).map_err(|fault| HarnessError::Inconsistent {
                fixture: String::from(fixture),
                detail: format!("edit names `{}`: {fault}", spec.path),
            })?;
        grouped.entry(path).or_default().push(TextEdit::new(
            spike_contract::ByteRange::new(spec.range[0], spec.range[1]),
            spec.replacement.clone(),
        ));
    }
    Ok(TextEditPlan::new(
        grouped
            .into_iter()
            .map(|(path, file_edits)| FileEdits::new(path, file_edits))
            .collect(),
    ))
}

/// Canonicalize and apply the declared plan, then compare with `after/`.
fn check_applies(
    loaded: &LoadedFixtureTree,
    plan: &TextEditPlan,
    specs: &[EditSpec],
) -> Result<(), HarnessError> {
    let manifest = &loaded.fixture.manifest;
    let declared = loaded.fixture.intent.declared_paths();
    let canonical = canonicalize_plan(plan, &declared, &loaded.before).map_err(|violation| {
        HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail: format!(
                "the declared edits do not canonicalize: {} (`{}`)",
                violation,
                violation.diagnostic_key()
            ),
        }
    })?;
    check_declared_edits(loaded, specs)?;
    let applied = apply_canonical_plan(&canonical, &loaded.before).map_err(|violation| {
        HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail: format!("the declared edits do not apply: {violation}"),
        }
    })?;
    let edited: BTreeSet<WorkspaceRelativePath> = edit_range_set(&canonical).into_keys().collect();
    compare_after(loaded, &applied, &edited)
}

/// Check that each declared edit's `original` text is what the range holds.
fn check_declared_edits(
    loaded: &LoadedFixtureTree,
    specs: &[EditSpec],
) -> Result<(), HarnessError> {
    for spec in specs {
        let path =
            WorkspaceRelativePath::new(&spec.path).map_err(|fault| HarnessError::Inconsistent {
                fixture: loaded.fixture.manifest.fixture.clone(),
                detail: format!("edit names `{}`: {fault}", spec.path),
            })?;
        let Some(source) = loaded.before.get(&path) else {
            return Err(HarnessError::Inconsistent {
                fixture: loaded.fixture.manifest.fixture.clone(),
                detail: format!("an edit names `{}`, which is absent", spec.path),
            });
        };
        let found = source.get(spec.range[0]..spec.range[1]).unwrap_or_default();
        if found != spec.original {
            return Err(HarnessError::RangeTextMismatch {
                fixture: loaded.fixture.manifest.fixture.clone(),
                path,
                start: spec.range[0],
                end: spec.range[1],
                expected: spec.original.clone(),
                found: escape(found),
            });
        }
    }
    Ok(())
}

/// Compare the applied tree with the checked-in `after/` tree.
fn compare_after(
    loaded: &LoadedFixtureTree,
    applied: &SourceMap,
    edited: &BTreeSet<WorkspaceRelativePath>,
) -> Result<(), HarnessError> {
    let manifest = &loaded.fixture.manifest;
    let Some(after) = &loaded.after else {
        return Err(HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail: String::from("a success fixture must have an `after/` tree"),
        });
    };
    check_after_paths_match(manifest, after, applied)?;
    // `check_after_paths_match` proved every `after/` key is in `applied`.
    compare_after_files(manifest, after, applied, edited)
}

/// Compare the `after/` map and the applied map for complete equality of
/// their path sets.
fn check_after_paths_match(
    manifest: &Manifest,
    after: &SourceMap,
    applied: &SourceMap,
) -> Result<(), HarnessError> {
    if let Some(path) = after.keys().find(|path| !applied.contains_key(path)) {
        return Err(HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail: format!("`after/` holds `{path}`, which the applied tree does not"),
        });
    }
    if let Some(path) = applied.keys().find(|path| !after.contains_key(path)) {
        let detail = format!(
            "the applied tree holds `{path}`, which `after/` omits; the expected output must \
             include every file"
        );
        return Err(HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail,
        });
    }
    Ok(())
}

/// Compare every `after/` file with the applied tree's bytes.
fn compare_after_files(
    manifest: &Manifest,
    after: &SourceMap,
    applied: &SourceMap,
    edited: &BTreeSet<WorkspaceRelativePath>,
) -> Result<(), HarnessError> {
    for (path, expected) in after {
        let Some(actual) = applied.get(path) else {
            continue;
        };
        if actual != expected {
            return Err(HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: describe_text_difference(path, expected, actual, edited.contains(path)),
            });
        }
    }
    Ok(())
}

/// Describe where `expected` and `actual` first differ.
fn describe_text_difference(
    path: &WorkspaceRelativePath,
    expected: &str,
    actual: &str,
    was_edited: bool,
) -> String {
    let offset = expected
        .bytes()
        .zip(actual.bytes())
        .position(|(left, right)| left != right)
        .unwrap_or_else(|| expected.len().min(actual.len()));
    format!(
        "`{path}` differs from the applied plan at byte {offset}: expected {}, found {} (the plan \
         {})",
        escape(expected.get(offset..).unwrap_or_default()),
        escape(actual.get(offset..).unwrap_or_default()),
        if was_edited {
            "edits this file"
        } else {
            "does not edit this file"
        }
    )
}

/// Render `text`'s first line with non-printable bytes escaped.
fn escape(text: &str) -> String {
    let first_line = text.lines().next().unwrap_or_default();
    let mut rendered = String::new();
    for character in first_line.chars().take(60) {
        match character {
            '\r' => rendered.push_str("\\r"),
            '\n' => rendered.push_str("\\n"),
            '\t' => rendered.push_str("\\t"),
            other if other.is_control() => {
                use std::fmt::Write as _;
                write!(rendered, "\\u{{{:04x}}}", other as u32)
                    .unwrap_or_else(|_| panic!("writing to a String cannot fail"));
            }
            other => rendered.push(other),
        }
    }
    if text.lines().count() > 1 || text.chars().count() > 60 {
        rendered.push_str("...");
    }
    rendered
}

/// Return the digest of a fixture's `after/` tree, for the corpus digest.
#[must_use]
pub fn after_digest(sources: &SourceMap) -> Sha256Digest {
    let mut accumulated = String::new();
    for (path, text) in sources {
        accumulated.push_str(path.as_str());
        accumulated.push('\u{0}');
        accumulated.push_str(&Sha256Digest::of_bytes(text.as_bytes()).to_string());
        accumulated.push('\n');
    }
    Sha256Digest::of_bytes(accumulated.as_bytes())
}

#[cfg(test)]
#[path = "corpus_check_tests.rs"]
mod tests;
