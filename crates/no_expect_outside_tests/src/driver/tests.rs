//! Unit tests for test attribute detection helpers in the driver module.

use std::path::Path;

use rstest::rstest;
use rustc_ast::AttrStyle;
use rustc_attr_ir::{
    AttrArgs,
    AttrItem,
    AttrPath,
    Attribute as HirAttribute,
    AttributeKind as HirAttributeKind,
};
use rustc_lint_defs::{Reflectiveness, ToolOptions};
use rustc_span::{DUMMY_SP, create_default_session_globals_then};

use super::*;

// -------------------------------------------------------------------------
// Test fixtures for HIR attributes
// -------------------------------------------------------------------------

fn hir_attribute_from_segments(segments: &[&str]) -> HirAttribute {
    let path_segments = segments
        .iter()
        .map(|segment| rustc_span::Symbol::intern(segment))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let attr_item = AttrItem {
        path: AttrPath {
            segments: path_segments,
            span: DUMMY_SP,
        },
        args: AttrArgs::Empty,
        style: AttrStyle::Outer,
        span: DUMMY_SP,
    };

    HirAttribute::Tool {
        item: Box::new(attr_item),
        opts: ToolOptions {
            reflectiveness: Reflectiveness::NonReflective,
        },
    }
}

const fn parsed_must_use_attribute() -> HirAttribute {
    HirAttribute::Parsed(HirAttributeKind::MustUse {
        span: DUMMY_SP,
        reason: None,
    })
}

// -------------------------------------------------------------------------
// Tests for is_test_attribute
// -------------------------------------------------------------------------

#[rstest]
#[case::builtin_test(&["test"])]
#[case::rstest_single(&["rstest"])]
#[case::case_single(&["case"])]
#[case::tokio_test(&["tokio", "test"])]
#[case::core_prelude_test(&["core", "prelude", "v1", "test"])]
#[case::std_prelude_test(&["std", "prelude", "rust_2024", "test"])]
#[case::async_std_test(&["async_std", "test"])]
#[case::gpui_test(&["gpui", "test"])]
#[case::rstest_rstest(&["rstest", "rstest"])]
#[case::rstest_case(&["rstest", "case"])]
fn is_test_attribute_accepts_test_patterns(#[case] segments: &[&str]) {
    create_default_session_globals_then(|| {
        let attr = hir_attribute_from_segments(segments);
        assert!(is_test_attribute(&attr));
    });
}

#[rstest]
#[case::tokio_main(&["tokio", "main"])]
#[case::rstest_fixture(&["rstest", "fixture"])]
#[case::inline(&["inline"])]
#[case::derive(&["derive"])]
#[case::allow(&["allow"])]
#[case::cfg(&["cfg"])]
#[case::three_segments(&["foo", "bar", "test"])]
#[case::wrong_prelude_root(&["foo", "prelude", "v1", "test"])]
fn is_test_attribute_rejects_non_test_attributes(#[case] segments: &[&str]) {
    create_default_session_globals_then(|| {
        let attr = hir_attribute_from_segments(segments);
        assert!(!is_test_attribute(&attr));
    });
}

#[test]
fn is_test_attribute_returns_false_for_parsed_attributes() {
    let attr = parsed_must_use_attribute();
    assert!(!is_test_attribute(&attr));
}

#[rstest]
#[case::integration_test_crate("tests/clone_detector.rs", true)]
#[case::multi_file_integration_test_crate("tests/clone_detector/main.rs", true)]
#[case::unrelated_tests_ancestor("fixtures/tests/support/source.rs", false)]
#[case::ordinary_source("src/lib.rs", false)]
fn integration_test_crate_root_is_anchored_to_the_source_root(
    #[case] path: &str,
    #[case] expected: bool,
) {
    assert_eq!(is_integration_test_crate_root(Path::new(path)), expected);
}

// -------------------------------------------------------------------------
// Tests for has_test_like_hir_attributes
// -------------------------------------------------------------------------

/// Assert whether the supplied attribute paths are recognized as test-like.
fn assert_has_test_like_attributes(
    attr_segments: &[&[&str]],
    additional_test_attributes: &[AttributePath],
    expected: bool,
) {
    create_default_session_globals_then(|| {
        let attrs: Vec<HirAttribute> = attr_segments
            .iter()
            .map(|segments| hir_attribute_from_segments(segments))
            .collect();
        assert_eq!(
            has_test_like_hir_attributes(&attrs, additional_test_attributes),
            expected,
            "attribute segments {attr_segments:?} should report test-like as {expected}",
        );
    });
}

/// Check that every supported test attribute shape is recognized.
#[rstest]
#[case::inline_and_test(0)]
#[case::rstest_only(1)]
#[case::tokio_test(2)]
#[case::core_prelude_test(3)]
fn has_test_like_hir_attributes_detects_test_attributes(#[case] case_index: usize) {
    let test_cases: &[&[&[&str]]] = &[
        &[&["inline"], &["test"]],
        &[&["rstest"]],
        &[&["tokio", "test"]],
        &[&["core", "prelude", "v1", "test"]],
    ];
    let segments = test_cases
        .get(case_index)
        .expect("case index should address a declared test case");
    assert_has_test_like_attributes(segments, &[], true);
}

#[test]
fn has_test_like_hir_attributes_returns_false_for_empty_array() {
    let attrs: [HirAttribute; 0] = [];
    assert!(!has_test_like_hir_attributes(&attrs, &[]));
}

#[test]
fn has_test_like_hir_attributes_returns_false_for_non_test_attributes() {
    assert_has_test_like_attributes(&[&["inline"], &["derive"], &["tokio", "main"]], &[], false);
}

#[test]
fn has_test_like_hir_attributes_handles_parsed_attributes() {
    let attrs = [parsed_must_use_attribute()];
    assert!(!has_test_like_hir_attributes(&attrs, &[]));
}

#[test]
fn has_test_like_hir_attributes_accepts_additional_test_attributes() {
    let additional = [AttributePath::from("my_framework::test")];
    assert_has_test_like_attributes(&[&["my_framework", "test"]], &additional, true);
}

// -------------------------------------------------------------------------
// Coverage notes for extract_function_item and the
// is_likely_test_function fallback
//
// These helpers require full HIR context (hir::Node, hir::Item) which cannot
// be constructed in unit tests without mocking the entire compiler
// infrastructure. The fallback logic (is_likely_test_function) also requires
// the --test harness flag which isn't set during UI test compilation.
//
// Behavioural coverage is achieved through:
//
// 1. UI tests for attribute detection (is_test_attribute, has_test_like_hir_attributes):
//    - pass_expect_in_test.rs, pass_expect_in_rstest.rs, pass_expect_in_tokio_test.rs
//    - These verify that test attributes are recognized without the fallback
//
// 2. UI tests for arbitrary cfg(test) ancestry detection:
//    - pass_expect_in_test_module.rs, pass_expect_in_tests_module.rs
//    - These verify that `#[cfg(test)]` module ancestry marks nested contexts as test-only
//      regardless of the exact module-name heuristic
//    - fail_expect_in_file_backed_non_test_fn.rs confirms the ancestry does not leak into ordinary
//      top-level functions next to a file-backed test module
//
// 3. Example-based regression coverage for the `rustc --test` harness path:
//    - `pass_expect_in_tokio_test_harness` compiles a real `#[tokio::test]` example target under
//      `--test`, placing `.expect(...)` calls inside nested closure and async-block bodies so the
//      parent walk and sibling const descriptor fallback are both exercised.
//    - `pass_expect_in_tokio_nonstandard_module_harness` and
//      `pass_expect_in_tokio_path_module_harness` cover non-standard module names and
//      `#[path]`-loaded Tokio tests under the harness path.
//    - `pass_expect_in_tokio_path_module_harness_no_config` keeps the `cfg(test)` ancestor walk as
//      the load-bearing path for file-backed Tokio tests without extra configuration.
//    - `fail_expect_in_tokio_crate_non_test_fn` verifies that configured Tokio test attributes
//      remain scoped to actual test functions.
//
// 4. Real-world validation: The lint is used on this repository's own integration tests (compiled
//    with --test), validating the fallback works correctly for `cfg(test)` ancestry checks and
//    harness-based recovery.
//
// The remaining helper with isolated unit coverage is straightforward:
// - extract_function_item: matches `hir::Node::Item` values whose kind is `Fn`
// -------------------------------------------------------------------------
