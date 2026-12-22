//! Tests for release-version validation (`INV-VERSION-SAFE`).
//!
//! The rejection classes are each their own test, so a property that can only
//! be violated by one class cannot pass because another class's test never
//! ran. The table pins the exact strings the plan names, and a `proptest`
//! covers the broad input space either side of the accepted set.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

// ---------------------------------------------------------------------------
// Table: the strings from the plan
// ---------------------------------------------------------------------------

/// Check each rejected version names its rejection class and quotes its input.
#[rstest]
#[case::empty("", "the version is empty")]
#[case::parent_traversal("../0.4.0", "path separator")]
#[case::forward_slash("0.4.0/x", "path separator")]
#[case::back_slash("0.4.0\\x", "path separator")]
#[case::trailing_space("0.4.0 ", "whitespace")]
fn rejected_strings_name_their_class(#[case] raw: &str, #[case] expected_reason: &str) {
    let error = ReleaseVersion::try_from(raw).expect_err("the version must be rejected");
    assert!(
        error.reason.contains(expected_reason),
        "expected reason to mention {expected_reason:?}, got {:?}",
        error.reason
    );
    assert_eq!(error.version, raw, "the diagnostic must quote the input");
}

/// Check `..` is admitted because no separator can follow it.
#[test]
fn dot_dot_is_admissible() {
    // `..` is harmless because a package and target always prefix it and a
    // separator never follows it (D-10).
    let version = ReleaseVersion::try_from("..").expect("the plan admits '..'");
    assert_eq!(version.as_str(), "..", "the version keeps its value");
}

// ---------------------------------------------------------------------------
// Properties: every SemVer class is accepted
// ---------------------------------------------------------------------------

proptest! {
    /// Check every plain major.minor.patch triple is accepted.
    #[test]
    fn plain_triples_are_accepted(
        major in 0u32..100_000,
        minor in 0u32..100_000,
        patch in 0u32..100_000,
    ) {
        let raw = format!("{major}.{minor}.{patch}");
        let version = ReleaseVersion::try_from(raw.as_str()).expect("a plain triple is valid");
        prop_assert_eq!(
            version.as_str(),
            raw.as_str(),
            "a plain triple keeps its text"
        );
    }

    /// Check a SemVer pre-release suffix over the admissible alphabet is accepted.
    #[test]
    fn pre_release_versions_are_accepted(
        major in 0u32..100_000,
        minor in 0u32..100_000,
        patch in 0u32..100_000,
        label in "[0-9A-Za-z.]{1,12}",
    ) {
        let raw = format!("{major}.{minor}.{patch}-{label}");
        prop_assert!(ReleaseVersion::try_from(raw.as_str()).is_ok(), "rejected {raw:?}");
    }

    /// Check a SemVer build-metadata suffix over the admissible alphabet is accepted.
    #[test]
    fn build_metadata_versions_are_accepted(
        major in 0u32..100_000,
        minor in 0u32..100_000,
        patch in 0u32..100_000,
        build in "[0-9A-Za-z.]{1,12}",
    ) {
        let raw = format!("{major}.{minor}.{patch}+{build}");
        prop_assert!(ReleaseVersion::try_from(raw.as_str()).is_ok(), "rejected {raw:?}");
    }
}

// ---------------------------------------------------------------------------
// Properties: one bad character, one class at a time
// ---------------------------------------------------------------------------

/// Insert `character` at every position of `base` and require each result to
/// be rejected, naming `expected_reason`.
fn assert_every_insertion_rejected(base: &str, character: char, expected_reason: &str) {
    for index in 0..=base.chars().count() {
        let mut candidate: String = base.chars().take(index).collect();
        candidate.push(character);
        candidate.extend(base.chars().skip(index));
        let error = ReleaseVersion::try_from(candidate.as_str())
            .expect_err("a version with the inserted character must be rejected");
        assert!(
            error.reason.contains(expected_reason),
            "inserting {character:?} at {index} gave reason {:?}, expected {expected_reason:?}",
            error.reason
        );
    }
}

/// Check both path separators are rejected at every insertion point.
#[test]
fn path_separators_are_rejected_everywhere() {
    let base = "1.2.3";
    assert_every_insertion_rejected(base, '/', "path separator");
    assert_every_insertion_rejected(base, '\\', "path separator");
}

/// Check whitespace characters are rejected at every insertion point.
#[test]
fn whitespace_is_rejected_everywhere() {
    let base = "1.2.3";
    for character in [' ', '\t', '\n', '\r'] {
        assert_every_insertion_rejected(base, character, "whitespace");
    }
}

/// Check punctuation outside the admissible set is rejected at every position.
#[test]
fn punctuation_outside_the_admissible_set_is_rejected_everywhere() {
    let base = "1.2.3";
    for character in ['_', ':', '@', '#', '!', '(', ')', ',', ';', '\'', '"'] {
        assert_every_insertion_rejected(base, character, "outside '.', '-', and '+'");
    }
}

proptest! {
    /// Check every non-ASCII character is rejected at every insertion point.
    #[test]
    fn a_non_ascii_character_is_rejected(
        position in 0usize..6,
        character in "[^\\x00-\\x7f]",
    ) {
        let base = "1.2.3";
        let mut candidate: String = base.chars().take(position.min(5)).collect();
        candidate.push_str(&character);
        candidate.extend(base.chars().skip(position.min(5)));
        let error = ReleaseVersion::try_from(candidate.as_str())
            .expect_err("a non-ASCII version must be rejected");
        prop_assert!(error.reason.contains("non-ASCII"), "reason was {:?}", error.reason);
    }
}

// ---------------------------------------------------------------------------
// Construction and formatting
// ---------------------------------------------------------------------------

/// Check constructing from an owned string keeps the validated value.
#[test]
fn try_from_string_carries_the_owned_value() {
    let version = ReleaseVersion::try_from(String::from("0.4.0")).expect("valid");
    assert_eq!(
        version.as_str(),
        "0.4.0",
        "the owned version must keep its value"
    );
}

/// Check `Display` and `AsRef` expose the same validated version string.
#[test]
fn display_and_as_ref_agree() {
    let version = ReleaseVersion::try_from("0.4.0-rc.1+b.5").expect("valid");
    assert_eq!(
        format!("{version}"),
        version.as_str(),
        "Display must match as_str"
    );
    let borrowed: &str = version.as_ref();
    assert_eq!(borrowed, version.as_str(), "AsRef must match as_str");
}
