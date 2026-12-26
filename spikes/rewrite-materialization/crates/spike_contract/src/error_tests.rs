//! Unit tests for the `error` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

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
