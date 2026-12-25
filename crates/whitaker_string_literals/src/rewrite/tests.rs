//! Unit tests for rewrite construction and applicability checks.

use super::{
    ConcatPath,
    ConcatRewrite,
    Newline,
    cooked_literal_body,
    gate::preserves_value,
    is_concat_macro_expression,
};
use crate::{
    continuation::{Continuation, ContinuationKind, joins_only},
    facts::{BodyOffset, LiteralBody},
};

#[test]
fn splits_at_every_join_and_copies_original_escape_spelling() {
    let body = LiteralBody::new("a\\\"b\\\\c\\\n d\\\n e");
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("the body contains safe joins");

    assert_eq!(rewrite.fragments(), &["a\\\"b\\\\c", "d", "e"]);
    assert_eq!(
        rewrite.join_offsets(),
        &[BodyOffset::from_index(7), BodyOffset::from_index(11)]
    );
}

/// Copies Unicode text on both sides of a join unchanged.
#[test]
fn copies_unicode_immediately_before_and_after_a_join() {
    let body = LiteralBody::new("λ🦄\\\nβ");
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("the body contains a safe join");

    assert_eq!(
        rewrite.fragments(),
        &["λ🦄", "β"],
        "Unicode fragments around the join must be copied intact from {:?}",
        body.as_str()
    );
    assert!(
        preserves_value(body.as_str(), rewrite.fragments()),
        "rewrite of {:?} must preserve the decoded value; fragments: {:?}",
        body.as_str(),
        rewrite.fragments()
    );
}

/// Copies escapes, braces, and quoted text unchanged.
#[test]
fn copies_escaped_quotes_braces_and_ordinary_escapes_unchanged() {
    let body = LiteralBody::new(
        "quote: \\\" braces: {{ }} tab: \\t newline: \\n unicode: \\u{1F984}\\\nnext",
    );
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("the body contains a safe join");

    assert_eq!(
        rewrite.fragments(),
        &[
            "quote: \\\" braces: {{ }} tab: \\t newline: \\n unicode: \\u{1F984}",
            "next",
        ],
        "escapes and braces must be copied verbatim from {:?}",
        body.as_str()
    );
    assert!(
        preserves_value(body.as_str(), rewrite.fragments()),
        "rewrite of {:?} must preserve the decoded value; fragments: {:?}",
        body.as_str(),
        rewrite.fragments()
    );
}

#[test]
fn rejects_empty_join_lists() {
    let plain = LiteralBody::new("ordinary text");

    assert!(ConcatRewrite::build(plain, &[]).is_none());
}

#[test]
fn rejects_layout_trims() {
    let leading_layout = LiteralBody::new("\\\n text");
    let layout = leading_layout.scan();

    assert!(ConcatRewrite::build(leading_layout, &layout).is_none());
}

#[test]
fn rejects_unlexable_original_string_tokens() {
    let body = LiteralBody::new("alpha\" \\\nbeta");
    let joins = joins_only(body.scan());

    assert_eq!(joins.len(), 1);
    assert!(ConcatRewrite::build(body, &joins).is_none());
}

#[test]
fn rejects_ranges_that_do_not_match_the_scanner_output() {
    let body = LiteralBody::new("alpha\\\nbeta");
    let forged = Continuation {
        escape_range: BodyOffset::from_index(0)..BodyOffset::from_index(2),
        skipped_whitespace_range: BodyOffset::from_index(2)..BodyOffset::from_index(2),
        kind: ContinuationKind::Join,
    };

    assert!(ConcatRewrite::build(body, &[forged]).is_none());
}

#[test]
fn rejects_a_partial_set_of_detected_joins() {
    let body = LiteralBody::new("first\\\nsecond\\\nthird");
    let joins = joins_only(body.scan());

    assert_eq!(joins.len(), 2);
    let first_join = joins.first().expect("the body contains two joins");
    let partial_joins = std::slice::from_ref(first_join);
    assert!(ConcatRewrite::build(body, partial_joins).is_none());
}

#[test]
fn renders_a_single_line_replacement_when_it_fits() {
    let body = LiteralBody::new("alpha\\\nbeta");
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("safe join");

    assert_eq!(
        rewrite.render(0, Newline::Lf),
        "concat!(\"alpha\", \"beta\")"
    );
}

#[test]
fn renders_a_multiline_replacement_at_the_original_indentation() {
    let body_source = format!("{}\\\n{}", "a".repeat(55), "b".repeat(55));
    let body = LiteralBody::new(&body_source);
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("safe join");
    let rendered = rewrite.render(4, Newline::CrLf);

    assert!(rendered.starts_with("concat!(\r\n        \""));
    assert!(rendered.contains(",\r\n        \""));
    assert!(rendered.ends_with(",\r\n    )"));
}

/// Spells the chosen path and counts its length towards the line width.
///
/// The body fits one line with a bare head and overflows with a qualified one.
#[rstest::rstest]
#[case::bare(ConcatPath::Bare, "concat!(\"", false)]
#[case::core(ConcatPath::Core, "::core::concat!(", true)]
#[case::std(ConcatPath::Std, "::std::concat!(", true)]
fn renders_the_head_the_path_names(
    #[case] path: ConcatPath,
    #[case] head: &str,
    #[case] is_wrapped: bool,
) {
    let body_source = format!("{}\\\n{}", "a".repeat(40), "b".repeat(40));
    let body = LiteralBody::new(&body_source);
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("safe join");
    let rendered = rewrite.render_as(path, 0, Newline::Lf);

    assert!(
        rendered.starts_with(head),
        "expected head {head}: {rendered}"
    );
    assert_eq!(
        rendered.contains('\n'),
        is_wrapped,
        "unexpected layout for {path:?}: {rendered}"
    );
}

#[rstest::rstest]
#[case::cooked("\"alpha\\\nbeta\"", Some("alpha\\\nbeta"))]
#[case::empty_cooked("\"\"", Some(""))]
#[case::raw("r\"alpha\"", None)]
#[case::byte("b\"alpha\"", None)]
#[case::suffixed("\"alpha\"_suffix", None)]
#[case::two_tokens("\"a\" \"b\"", None)]
#[case::unterminated("\"alpha", None)]
#[case::not_a_literal("alpha", None)]
fn recovers_the_body_of_one_cooked_literal(#[case] snippet: &str, #[case] expected: Option<&str>) {
    assert_eq!(
        cooked_literal_body(snippet).map(LiteralBody::as_str),
        expected
    );
}

#[rstest::rstest]
#[case("concat!(\"a\", \"b\")", true)]
#[case("concat!(\"a\", \"b\",)", true)]
#[case("concat!(\"a\")", false)]
#[case("concat!(\"a\", \"b\");", false)]
#[case("concatx!(\"a\", \"b\")", false)]
fn validates_the_generated_macro_expression(#[case] source: &str, #[case] expected: bool) {
    assert_eq!(is_concat_macro_expression(source), expected);
}

/// The RFC's §Must fail with a rewrite example, pinned as an independent
/// artefact.
///
/// The UI fixture's `.fixed` golden proves the adapter end to end; this
/// snapshot proves the *pure* generated `concat!()` text. Drift in the
/// multi-line layout then requires two files to be blessed in agreement, which
/// a single end-to-end golden cannot enforce.
#[test]
fn snapshots_the_rfc_header_rewrite() {
    let body_source = concat!(
        "HTTP/1.1 {status_line}\\r\\nContent-Length: {}\\r\\n\\\n         ",
        "Content-Type: application/octet-stream\\r\\nConnection: close\\r\\n\\r\\n",
    );
    let body = LiteralBody::new(body_source);
    let joins = joins_only(body.scan());
    let rewrite = ConcatRewrite::build(body, &joins).expect("the header join is safe");

    insta::assert_snapshot!(rewrite.render(8, Newline::Lf));
}
