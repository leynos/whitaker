//! Unit tests for the fixture manifest model.

use std::collections::BTreeMap;

use camino::Utf8Path;
use spike_contract::{
    CheckerRequirement,
    SemanticConfidence,
    Sha256Digest,
    SignatureChange,
    WorkspaceRelativePath,
};

use super::*;

const MINIMAL: &str = concat!(
    "fixture = \"own001-clone-only-borrow\"\n",
    "compiler_identity = \"57d06900f\"\n",
    "line_endings = \"lf\"\n",
    "\ncaptures = []\n",
    "\n[recipe]\n",
    "kind = \"ownership.clone_only_used_by_borrow\"\n",
    "version = 1\n",
    "confidence = \"review_required\"\n",
    "checker_requirement = \"nll\"\n",
    "may_change = [\"allocation\"]\n",
    "signature_change = \"none\"\n",
    "\n[files]\n",
    "\"src/lib.rs\" = \"0000000000000000000000000000000000000000000000000000000000000000\"\n",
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
);

fn path() -> &'static Utf8Path { Utf8Path::new("fixtures/own001/manifest.toml") }

#[test]
fn a_minimal_manifest_parses() {
    let manifest = parse_manifest(path(), MINIMAL).expect("the manifest must parse");
    assert_eq!(
        manifest.fixture, "own001-clone-only-borrow",
        "the fixture name must round-trip"
    );
    assert_eq!(
        manifest.line_endings,
        LineEndings::Lf,
        "the line endings must round-trip"
    );
    assert_eq!(
        manifest.recipe.may_change,
        ["allocation"],
        "may_change must round-trip"
    );
}

#[test]
fn a_multiline_string_is_refused_with_its_line() {
    let text = format!("{MINIMAL}\n[extra]\n");
    let refused = parse_manifest(path(), &text);
    assert!(
        refused.is_err(),
        "an unknown table must be refused, got {refused:?}"
    );
    let with_multiline = MINIMAL.replace(
        "confidence = \"review_required\"",
        "confidence = \"\"\"review_required\"\"\"",
    );
    let violation =
        parse_manifest(path(), &with_multiline).expect_err("a multi-line string must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.manifest.construct",
        "the refusal must name the construct"
    );
    let rendered = violation.to_string();
    assert!(
        rendered.contains("uses a multi-line string") && rendered.contains("line "),
        "the refusal must name the construct and its line, got {rendered}"
    );
}

#[test]
fn a_comment_may_mention_the_multiline_delimiter() {
    let text = MINIMAL.replace(
        "line_endings = \"lf\"",
        "line_endings = \"lf\" # never use \"\"\" here",
    );
    assert!(
        parse_manifest(path(), &text).is_ok(),
        "a comment mentioning the delimiter must not be refused"
    );
}

#[test]
fn a_quoted_hash_does_not_hide_a_multiline_string() {
    let text = MINIMAL.replace("edits = []", "edits = [\"#\", \"\"\"\n#unsafe\n#\"\"\"]");
    let violation =
        parse_manifest(path(), &text).expect_err("a delimiter after a quoted # must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.manifest.construct",
        "the refusal must name the construct for a delimiter after a quoted #"
    );
    assert!(
        violation.to_string().contains("uses a multi-line string"),
        "the refusal must name the multi-line string, got {violation}"
    );
}

#[test]
fn a_hash_inside_a_multiline_string_is_still_refused() {
    let text = MINIMAL.replace("edits = []", "edits = [\"\"\"#\n\"\"\"]");
    let violation = parse_manifest(path(), &text)
        .expect_err("a # on a multi-line string's first line must not end the scan");
    assert!(
        violation.to_string().contains("uses a multi-line string"),
        "the refusal must name the multi-line string, got {violation}"
    );
}

#[test]
fn literal_strings_and_escaped_quotes_are_handled() {
    let literal = MINIMAL.replace(
        "line_endings = \"lf\"",
        "line_endings = 'lf' # a '#' inside quotes then \"\"\" in a comment",
    );
    assert!(
        parse_manifest(path(), &literal).is_ok(),
        "a delimiter inside a comment after a literal string must not be refused"
    );
    let escaped = MINIMAL.replace(
        "compiler_identity = \"57d06900f\"",
        "compiler_identity = \"57d06900f\\\"\" # escaped quote before \"\"\"",
    );
    assert!(
        parse_manifest(path(), &escaped).is_ok(),
        "an escaped quote inside a basic string must not open a multi-line string"
    );
    let unescaped = MINIMAL.replace(
        "compiler_identity = \"57d06900f\"",
        "compiler_identity = \"57d06900f\" # # then \"\"\"",
    );
    assert!(
        parse_manifest(path(), &unescaped).is_ok(),
        "a closed string must leave the following # with comment semantics"
    );
    let literal_multiline = MINIMAL.replace("edits = []", "edits = ['''a''']");
    let violation = parse_manifest(path(), &literal_multiline)
        .expect_err("a triple-literal delimiter must be refused");
    assert!(
        violation.to_string().contains("uses a multi-line string"),
        "the refusal must name the multi-line string, got {violation}"
    );
}

#[test]
fn a_missing_required_key_is_refused() {
    let text = MINIMAL.replace("line_endings = \"lf\"\n", "");
    let violation = parse_manifest(path(), &text).expect_err("the key is required");
    assert!(
        violation.to_string().contains("line_endings"),
        "the refusal must name the missing key, got {violation}"
    );
}

#[test]
fn an_unsorted_may_change_list_is_refused() {
    let text = MINIMAL.replace(
        "may_change = [\"allocation\"]",
        "may_change = [\"allocation\", \"map_order\"]",
    );
    let manifest = parse_manifest(path(), &text).expect("the manifest parses");
    let violation = build_metadata(&manifest.fixture, &manifest.recipe)
        .expect_err("an unsorted list must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.fixture.inconsistent",
        "an unsorted list is a fixture fault"
    );
}

#[test]
fn the_metadata_builds_from_the_manifest() {
    let manifest = parse_manifest(path(), MINIMAL).expect("the manifest must parse");
    let metadata =
        build_metadata(&manifest.fixture, &manifest.recipe).expect("the metadata is valid");
    assert_eq!(
        metadata.confidence,
        SemanticConfidence::ReviewRequired,
        "confidence must round-trip"
    );
    assert_eq!(
        metadata.checker_requirement,
        CheckerRequirement::Nll,
        "the checker requirement must round-trip"
    );
    assert_eq!(
        metadata.signature_change,
        SignatureChange::None,
        "the signature change must round-trip"
    );
}

#[test]
fn an_unknown_enum_value_is_refused_by_name() {
    let text = MINIMAL.replace(
        "confidence = \"review_required\"",
        "confidence = \"hopeful\"",
    );
    let manifest = parse_manifest(path(), &text).expect("the manifest parses");
    let violation = build_metadata(&manifest.fixture, &manifest.recipe)
        .expect_err("an unknown confidence must be refused");
    assert!(
        violation.to_string().contains("hopeful"),
        "the refusal must name the value, got {violation}"
    );
}

#[test]
fn a_declared_digest_that_differs_from_the_file_is_refused() {
    let text = MINIMAL.replace(
        "\"src/lib.rs\" = \"0000000000000000000000000000000000000000000000000000000000000000\"",
        &format!("\"src/lib.rs\" = \"{}\"", "1".repeat(64)),
    );
    let manifest = parse_manifest(path(), &text).expect("the manifest parses");
    let mut digests = BTreeMap::new();
    digests.insert(
        WorkspaceRelativePath::new("src/lib.rs").expect("valid"),
        Sha256Digest::of_bytes(b"actual"),
    );
    let violation =
        build_intent(&manifest, &digests).expect_err("a digest disagreement must be refused");
    assert!(
        violation.to_string().contains("src/lib.rs"),
        "the refusal must name the path, got {violation}"
    );
}

#[test]
fn the_expectation_arms_are_distinguishable() {
    let start = MINIMAL
        .find("kind = \"success\"")
        .expect("the minimal manifest holds a success expectation");
    let rejection = format!(
        "{}kind = \"backend_rejection\"\ndiagnostic_key = \
         \"spike.capture.stale.snippet\"\ncapture = \"binding\"\n",
        MINIMAL
            .get(..start)
            .expect("the success expectation starts inside the manifest")
    );
    let manifest = parse_manifest(path(), &rejection).expect("the manifest must parse");
    match manifest.expect {
        Expectation::BackendRejection {
            diagnostic_key,
            capture,
            path,
        } => {
            assert_eq!(
                diagnostic_key, "spike.capture.stale.snippet",
                "the key must round-trip"
            );
            assert_eq!(capture, "binding", "the capture must round-trip");
            assert!(path.is_none(), "an omitted path must stay absent");
        }
        Expectation::Success { .. } => panic!("the arm must be a rejection"),
    }
}

#[test]
fn a_success_fixture_without_a_complete_compile_matrix_is_refused() {
    let header = "[[expect.compiles]]";
    let first = MINIMAL
        .find(header)
        .expect("the minimal manifest has four entries");
    let after_first = first + header.len();
    let second = MINIMAL
        .get(after_first..)
        .and_then(|rest| rest.find(header))
        .map(|offset| after_first + offset)
        .expect("the second entry starts after the first");
    let after_second = second + header.len();
    let third = MINIMAL
        .get(after_second..)
        .and_then(|rest| rest.find(header))
        .map(|offset| after_second + offset)
        .expect("the third entry starts after the second");
    let partial = format!(
        "{}{}",
        MINIMAL
            .get(..second)
            .expect("the second entry starts inside the manifest"),
        MINIMAL
            .get(third..)
            .expect("the third entry starts inside the manifest")
    );
    let violation = parse_manifest(path(), &partial).expect_err("a partial matrix must be refused");
    assert_eq!(
        violation.diagnostic_key(),
        "spike.harness.manifest.construct",
        "a partial matrix is a refused manifest construct, got {violation}"
    );
    assert!(
        violation.to_string().contains("polonius-next") && violation.to_string().contains("before"),
        "the refusal must name the missing profile and side, got {violation}"
    );
    let expect_header = MINIMAL
        .find("[expect]\n")
        .expect("the expect table starts inside the manifest");
    let head = MINIMAL
        .get(..expect_header + "[expect]\n".len())
        .expect("the expect table header lies inside the manifest");
    let empty = format!("{head}kind = \"success\"\nedits = []\ncompiles = []\n");
    assert!(
        parse_manifest(path(), &empty).is_err(),
        "an empty matrix must be refused"
    );
}
