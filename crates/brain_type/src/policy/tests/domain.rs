//! Tests for `domain_of`.

use rstest::rstest;

use super::domain_of;

/// Check `domain_of` keeps the first two path segments.
#[rstest]
#[case::two_segments("std::fs::File", Some("std::fs"))]
#[case::exactly_two("serde::json", Some("serde::json"))]
#[case::one_segment("serde_json", Some("serde_json"))]
#[case::three_segments("std::collections::HashMap", Some("std::collections"))]
#[case::four_segments("a::b::c::d", Some("a::b"))]
#[case::empty("", None)]
fn domain_keeps_the_first_two_segments(#[case] path: &str, #[case] expected: Option<&str>) {
    assert_eq!(
        domain_of(path).as_deref(),
        expected,
        "domain_of({path:?}) should be {expected:?}"
    );
}

/// Check an empty path has no domain.
#[test]
fn an_empty_path_has_no_domain() {
    assert_eq!(domain_of(""), None, "an empty path names no module");
}
