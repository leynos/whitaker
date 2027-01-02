//! Tests for classifying integration-test crate roots.
//!
//! `TL-3` is an `rstest` table over the exact shapes `DEC-003` accepts and
//! rejects; `TL-2` pins that anchoring is applied; `TL-1` is sampled through
//! the real adapter with proptest, in both the positive and the negative
//! direction, because spelling independence is inherited from the lexical
//! normalizer's compositionality lemma (`LP-C`).

use camino::Utf8Path;
use proptest::prelude::*;
use rstest::rstest;

use super::{HarnessShape, IntegrationTestRoot};

/// Classify a root against the fixed working directory `/w`.
fn shape(working_dir: &str, root: &str) -> Option<HarnessShape> {
    IntegrationTestRoot::classify(Utf8Path::new(working_dir), Utf8Path::new(root))
        .map(|classified| classified.shape())
}

#[rstest]
#[case("/w", "tests/a.rs", Some(HarnessShape::FlatFile))]
#[case("/w", "/w/crate/tests/a.rs", Some(HarnessShape::FlatFile))]
#[case("/w", "tests/a/main.rs", Some(HarnessShape::DirectoryMain))]
#[case("/w", "./tests/a.rs", Some(HarnessShape::FlatFile))]
#[case("/w", "x/../tests/a.rs", Some(HarnessShape::FlatFile))]
#[case("/w", "tests/tests/main.rs", Some(HarnessShape::DirectoryMain))]
#[case("/w", "src/lib.rs", None)]
#[case("/w", "src/main.rs", None)]
#[case("/w", "tests/a/b.rs", None)]
#[case("/w", "tests/a/b/main.rs", None)]
#[case("/w", "tests.rs", None)]
#[case("/w", "tests/a.txt", None)]
#[case("/w", "tests/.rs", None)]
#[case("/w", "benches/a.rs", None)]
#[case("/w", "examples/a.rs", None)]
#[case("/w", "tests2/a.rs", None)]
#[case("/w", "mytests/a.rs", None)]
#[case("relative", "tests/a.rs", None)]
#[case("/w", "", None)]
fn the_accepted_and_rejected_shapes(
    #[case] working_dir: &str,
    #[case] root: &str,
    #[case] expected: Option<HarnessShape>,
) {
    assert_eq!(
        shape(working_dir, root),
        expected,
        "{root:?} under {working_dir:?} should classify as {expected:?}"
    );
}

/// `TL-2`: anchoring is needed and applied.
#[rstest]
#[case("/w/tests/x", "main.rs", HarnessShape::DirectoryMain)]
#[case("/w/tests", "a.rs", HarnessShape::FlatFile)]
#[case("/w", "tests/a.rs", HarnessShape::FlatFile)]
fn a_relative_root_is_anchored_at_the_working_directory(
    #[case] working_dir: &str,
    #[case] root: &str,
    #[case] expected: HarnessShape,
) {
    assert_eq!(
        shape(working_dir, root),
        Some(expected),
        "anchoring {root:?} at {working_dir:?} should classify as {expected:?}"
    );
}

#[cfg(windows)]
#[rstest]
#[case("C:\\w", "tests\\a.rs", Some(HarnessShape::FlatFile))]
#[case("C:\\w", "C:\\w\\tests\\a\\main.rs", Some(HarnessShape::DirectoryMain))]
#[case("C:\\w", "x/../tests/a.rs", Some(HarnessShape::FlatFile))]
#[case("C:\\w", "src\\lib.rs", None)]
#[case("C:w", "tests\\a.rs", None)]
fn windows_roots_classify_by_their_trailing_components(
    #[case] working_dir: &str,
    #[case] root: &str,
    #[case] expected: Option<HarnessShape>,
) {
    assert_eq!(
        shape(working_dir, root),
        expected,
        "{root:?} under {working_dir:?} should classify as {expected:?}"
    );
}

/// `TL-1`: inserting `./` or `x/../` segments does not change classification.
///
/// A positive-root strategy and a negative-root strategy each draw paths
/// whose classification is already known, then insert noise segments and
/// check the answer is unchanged.
fn noise_segment() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::from(".")),
        "[A-Za-z0-9_-]{1,8}".prop_map(|name| format!("{name}/..")),
    ]
}

/// Prefix `base` with the noise segments, keeping it relative when empty.
fn with_noise(noise: &[String], base: &str) -> String {
    if noise.is_empty() {
        base.to_owned()
    } else {
        format!("{}/{base}", noise.join("/"))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A positive root remains positive after noise is inserted.
    #[test]
    fn positive_roots_survive_spelling_noise(
        name in "[A-Za-z0-9_-]{1,8}",
        is_directory in any::<bool>(),
        noise in prop::collection::vec(noise_segment(), 0..4),
    ) {
        let base = if is_directory {
            format!("tests/{name}/main.rs")
        } else {
            format!("tests/{name}.rs")
        };
        let noisy = with_noise(&noise, &base);
        prop_assert_eq!(
            shape("/w", &noisy),
            shape("/w", &base),
            "noise segments should not change the classification of {}",
            base
        );
        prop_assert!(shape("/w", &noisy).is_some());
    }

    /// A negative root remains negative after noise is inserted.
    #[test]
    fn negative_roots_survive_spelling_noise(
        name in "[A-Za-z0-9_-]{1,8}",
        noise in prop::collection::vec(noise_segment(), 0..4),
    ) {
        let base = format!("tests/{name}/helper.rs");
        let noisy = with_noise(&noise, &base);
        prop_assert_eq!(
            shape("/w", &noisy),
            shape("/w", &base),
            "noise segments should not change the classification of {}",
            base
        );
        prop_assert!(shape("/w", &noisy).is_none());
    }

    /// A positive root is never misclassified by another working directory.
    #[test]
    fn working_directory_does_not_matter_for_an_absolute_root(
        segments in prop::collection::vec("[A-Za-z0-9_-]{1,8}", 1..5),
        name in "[A-Za-z0-9_-]{1,8}",
    ) {
        let working_dir = format!("/{}", segments.join("/"));
        let root = format!("{working_dir}/tests/{name}.rs");
        prop_assert_eq!(
            shape(&working_dir, &root),
            Some(HarnessShape::FlatFile),
            "an absolute root should classify the same under its own directory"
        );
    }
}
