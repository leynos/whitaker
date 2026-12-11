//! Tests for attribute helpers.

use rstest::rstest;

use super::*;

#[rstest]
#[case::empty(Vec::<String>::new())]
#[case::single(vec!["dead_code".to_owned()])]
#[case::complex(vec!["cfg(feature = \"test\")".to_owned(), "path(\"std::io\")".to_owned()])]
fn attribute_with_arguments_preserves_inputs(#[case] arguments: Vec<String>) {
    let attribute = Attribute::with_arguments(
        AttributePath::from("allow"),
        AttributeKind::Outer,
        arguments.clone(),
    );

    assert_eq!(attribute.arguments(), arguments);
}

#[rstest]
fn attribute_with_str_arguments_converts() {
    let attribute = Attribute::with_str_arguments(
        AttributePath::from("allow"),
        AttributeKind::Outer,
        &["dead_code", "unused_variables"],
    );

    assert_eq!(attribute.arguments(), &["dead_code", "unused_variables"]);
}

#[rstest]
fn attribute_with_str_arguments_handles_empty() {
    let attribute =
        Attribute::with_str_arguments(AttributePath::from("allow"), AttributeKind::Outer, &[]);

    assert_eq!(attribute.arguments(), [] as [String; 0]);
}

#[rstest]
#[case::outer(AttributeKind::Outer, true)]
#[case::inner(AttributeKind::Inner, false)]
fn attribute_kind_is_outer(#[case] kind: AttributeKind, #[case] expected: bool) {
    assert_eq!(kind.is_outer(), expected);
}

#[rstest]
#[case::doc(AttributePath::from("doc"), true)]
#[case::allow(AttributePath::from("allow"), false)]
fn path_is_doc(#[case] path: AttributePath, #[case] expected: bool) {
    assert_eq!(path.is_doc(), expected);
}

#[rstest]
#[case::test("test", true)]
#[case::tokio_test("tokio::test", true)]
#[case::async_std("async_std::test", true)]
#[case::gpui_test("gpui::test", true)]
#[case::rstest("rstest", true)]
#[case::rstest_qualified("rstest::rstest", true)]
#[case::rstest_parametrize("rstest_parametrize", true)]
#[case::rstest_parametrize_qualified("rstest::rstest_parametrize", true)]
#[case::other_rstest_parametrize("other::rstest_parametrize", false)]
#[case::global_rstest_parametrize("::rstest_parametrize", false)]
#[case::case_imported("case", true)]
#[case::case_qualified("rstest::case", true)]
#[case::core_prelude_test("core::prelude::v1::test", true)]
#[case::std_prelude_test("std::prelude::rust_2024::test", true)]
#[case::other("allow", false)]
#[case::other_qualified_test("foo::prelude::v1::test", false)]
fn attribute_is_test_like(#[case] path: &str, #[case] expected: bool) {
    let attribute = Attribute::new(AttributePath::from(path), AttributeKind::Outer);
    assert_eq!(attribute.is_test_like(), expected);
}

#[test]
fn split_doc_groups() {
    let doc = Attribute::new(AttributePath::from("doc"), AttributeKind::Outer);
    let allow = Attribute::new(AttributePath::from("allow"), AttributeKind::Outer);
    let attributes = vec![doc.clone(), allow.clone()];
    let (docs, rest) = split_doc_attributes(&attributes);

    assert_eq!(docs, vec![&doc]);
    assert_eq!(rest, vec![&allow]);
}

#[rstest]
fn finds_outer_attributes() {
    let inner = Attribute::new(AttributePath::from("doc"), AttributeKind::Inner);
    let outer = Attribute::new(AttributePath::from("test"), AttributeKind::Outer);
    let attributes = vec![inner, outer.clone()];
    let outer_only = outer_attributes(&attributes);

    assert_eq!(outer_only, vec![&outer]);
}
