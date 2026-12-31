//! Pipeline step 1: verify a fixture's bytes without looking at a capture.
//!
//! ADR 0007 splits two checks that are easy to conflate. *Fixture snapshot
//! integrity* belongs to the harness: the bytes on disk must be the bytes the
//! manifest recorded, with the line endings it declared. *Anchor validation*
//! belongs to the backend: a stale capture must be rejected by the materializer
//! so that both candidates face the same contract.
//!
//! This module therefore never reads `manifest.captures`. A deliberate stale
//! capture must pass this check and fail inside the backend, which is what the
//! `own001-stale-snippet` rejection fixture demonstrates. `INV-SNAPSHOT-ONLY`
//! is the invariant, and its structural test is
//! `crates/spike_harness/tests/snapshot_reads_no_captures.rs`.

use std::collections::BTreeMap;

use spike_contract::{Sha256Digest, WorkspaceRelativePath, model::SourceMap};

use crate::{
    fixture::manifest::{LineEndings, Manifest},
    spike_error::HarnessError,
};

/// What step 1 checked, for the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotReport {
    /// The fixture's identifier.
    pub fixture: String,
    /// The number of declared files that matched.
    pub verified_files: usize,
    /// Every declared file's digest, in path order.
    pub digests: BTreeMap<WorkspaceRelativePath, Sha256Digest>,
}

/// Verify a fixture's `before/` bytes against its manifest.
///
/// The checks are: every declared file is present, its digest matches, and its
/// line endings are the declared style.
///
/// # Errors
///
/// Returns [`HarnessError::Inconsistent`] for a missing file or a digest
/// mismatch, and [`HarnessError::RangeTextMismatch`] when a file's line
/// endings are not the declared style.
pub fn check_snapshot(
    manifest: &Manifest,
    before: &SourceMap,
    line_endings: LineEndings,
) -> Result<SnapshotReport, HarnessError> {
    let mut digests = BTreeMap::new();
    for (raw_path, declared) in &manifest.files {
        let path =
            WorkspaceRelativePath::new(raw_path).map_err(|fault| HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!("`{raw_path}` is not workspace-relative: {fault}"),
            })?;
        let Some(text) = before.get(&path) else {
            return Err(HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!("`{raw_path}` is declared but absent from `before/`"),
            });
        };
        let actual = Sha256Digest::of_bytes(text.as_bytes());
        if declared != &actual.to_string() {
            return Err(HarnessError::Inconsistent {
                fixture: manifest.fixture.clone(),
                detail: format!(
                    "`{raw_path}` declares digest {declared}, but the file hashes to {actual}"
                ),
            });
        }
        check_line_endings(manifest, &path, text, line_endings)?;
        digests.insert(path, actual);
    }
    Ok(SnapshotReport {
        fixture: manifest.fixture.clone(),
        verified_files: digests.len(),
        digests,
    })
}

/// Check that `text` uses the declared line-ending style.
fn check_line_endings(
    manifest: &Manifest,
    path: &WorkspaceRelativePath,
    text: &str,
    declared: LineEndings,
) -> Result<(), HarnessError> {
    let bytes = text.as_bytes();
    let has_crlf = text.contains("\r\n");
    // A `\n` whose predecessor is not `\r` is a bare LF. A file with neither
    // style has no line ending at all, which a single-line fixture may
    // legitimately have; it satisfies no declared style but is not a fault, so
    // only a file with at least one ending is classified.
    let has_bare_lf = bytes
        .iter()
        .enumerate()
        .any(|(index, byte)| *byte == b'\n' && bytes.get(index.wrapping_sub(1)) != Some(&b'\r'));
    if !has_crlf && !has_bare_lf {
        return Ok(());
    }
    let matches = match declared {
        LineEndings::Lf => !has_crlf,
        LineEndings::Crlf => !has_bare_lf,
        LineEndings::Mixed => has_crlf && has_bare_lf,
    };
    if matches {
        Ok(())
    } else {
        Err(HarnessError::Inconsistent {
            fixture: manifest.fixture.clone(),
            detail: format!(
                "`{path}` must use {declared:?} line endings, but has_crlf={has_crlf} \
                 has_bare_lf={has_bare_lf}"
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use camino::Utf8Path;

    use super::*;
    use crate::fixture::manifest::parse_manifest;

    fn manifest(line_endings: &str, digest: &str) -> Manifest {
        let text = format!(
            concat!(
                "fixture = \"own001\"\n",
                "compiler_identity = \"57d06900f\"\n",
                "line_endings = \"{line_endings}\"\n",
                "\ncaptures = []\n",
                "\n[recipe]\n",
                "kind = \"ownership.clone_only_used_by_borrow\"\n",
                "version = 1\n",
                "confidence = \"review_required\"\n",
                "checker_requirement = \"nll\"\n",
                "may_change = [\"allocation\"]\n",
                "signature_change = \"none\"\n",
                "\n[files]\n",
                "\"src/lib.rs\" = \"{digest}\"\n",
                "\n[expect]\n",
                "kind = \"success\"\n",
                "edits = []\n",
                "\n[[expect.compiles]]\n",
                "profile = \"nll\"\n",
                "side = \"before\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\n",
                "side = \"before\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"nll\"\n",
                "side = \"after\"\n",
                "outcome = \"accepted\"\n",
                "\n[[expect.compiles]]\n",
                "profile = \"polonius-next\"\n",
                "side = \"after\"\n",
                "outcome = \"accepted\"\n",
            ),
            line_endings = line_endings,
            digest = digest
        );
        parse_manifest(Utf8Path::new("fixtures/own001/manifest.toml"), &text)
            .expect("the test manifest must parse")
    }

    /// Render the digest of `text` as a manifest records it.
    fn digest_of(text: &str) -> String { Sha256Digest::of_bytes(text.as_bytes()).to_string() }

    fn sources(text: &str) -> SourceMap {
        let mut map = SourceMap::new();
        map.insert(
            WorkspaceRelativePath::new("src/lib.rs").expect("valid"),
            String::from(text),
        );
        map
    }

    /// What a fixture check is expected to do.
    #[derive(Clone, Copy)]
    enum Expected {
        /// The snapshot passes, verifying `files` files.
        Pass { files: usize },
        /// The snapshot is refused with a message containing `needle`.
        Refuse { needle: &'static str },
    }

    /// One snapshot-check case.
    #[derive(Clone, Copy)]
    struct Case {
        declared: LineEndings,
        declared_name: &'static str,
        digested: &'static str,
        text: &'static str,
        file_present: bool,
        expected: Expected,
    }

    /// Check one case against its expectation.
    fn check_case(case: &Case) {
        let manifest = manifest(case.declared_name, &digest_of(case.digested));
        let sources = if case.file_present {
            sources(case.text)
        } else {
            SourceMap::new()
        };
        let outcome = check_snapshot(&manifest, &sources, case.declared);
        match case.expected {
            Expected::Pass { files } => {
                let report = outcome.expect("the snapshot must pass");
                assert_eq!(
                    report.verified_files, files,
                    "the verified file count must match"
                );
            }
            Expected::Refuse { needle } => {
                let violation = outcome.expect_err("the snapshot must be refused");
                let message = violation.to_string();
                assert!(
                    message.contains(needle),
                    "the refusal must contain `{needle}`, got {message}"
                );
            }
        }
    }

    #[rstest::rstest]
    #[case::matching_passes(Case {
        declared: LineEndings::Lf,
        declared_name: "lf",
        digested: "fn main() {}\n",
        text: "fn main() {}\n",
        file_present: true,
        expected: Expected::Pass { files: 1 },
    })]
    #[case::changed_byte_refused(Case {
        declared: LineEndings::Lf,
        declared_name: "lf",
        digested: "fn main() {}\n",
        text: "fn main() { }\n",
        file_present: true,
        expected: Expected::Refuse { needle: "hashes to" },
    })]
    #[case::missing_file_refused(Case {
        declared: LineEndings::Lf,
        declared_name: "lf",
        digested: "fn main() {}\n",
        text: "fn main() {}\n",
        file_present: false,
        expected: Expected::Refuse { needle: "absent from `before/`" },
    })]
    #[case::crlf_in_lf_fixture_refused(Case {
        declared: LineEndings::Lf,
        declared_name: "lf",
        digested: "fn main() {}\r\n",
        text: "fn main() {}\r\n",
        file_present: true,
        expected: Expected::Refuse { needle: "line endings" },
    })]
    #[case::crlf_in_crlf_fixture_passes(Case {
        declared: LineEndings::Crlf,
        declared_name: "crlf",
        digested: "fn main() {}\r\n",
        text: "fn main() {}\r\n",
        file_present: true,
        expected: Expected::Pass { files: 1 },
    })]
    #[case::mixed_fixture_accepts_both(Case {
        declared: LineEndings::Mixed,
        declared_name: "mixed",
        digested: "fn a() {}\r\nfn b() {}\n",
        text: "fn a() {}\r\nfn b() {}\n",
        file_present: true,
        expected: Expected::Pass { files: 1 },
    })]
    #[case::mixed_fixture_refuses_uniform(Case {
        declared: LineEndings::Mixed,
        declared_name: "mixed",
        digested: "fn a() {}\nfn b() {}\n",
        text: "fn a() {}\nfn b() {}\n",
        file_present: true,
        expected: Expected::Refuse { needle: "line endings" },
    })]
    fn snapshot_check_cases(#[case] case: Case) { check_case(&case); }
}
