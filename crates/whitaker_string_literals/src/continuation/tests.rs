//! Boundary cases for continuation scanning.

use rstest::rstest;

use super::{Continuation, ContinuationKind};
use crate::facts::{BodyOffset, LiteralBody};

#[rstest]
#[case("alpha", 0)]
#[case("alpha\\\nbeta", 1)]
#[case("alpha\\\\\nbeta", 0)]
#[case("alpha\\\\\\\nbeta", 1)]
#[case("alpha\\\\\\\\\nbeta", 0)]
#[case("alpha\\\rbeta", 0)]
#[case("alpha\\\tbeta", 0)]
#[case("alpha\\", 0)]
fn detects_only_odd_backslash_runs_before_line_feed(#[case] body: &str, #[case] expected: usize) {
    let continuations = LiteralBody::new(body).scan();

    assert_eq!(continuations.len(), expected);
}

#[rstest]
#[case("alpha\\\r\nbeta", 1)]
#[case("alpha\\\\\r\nbeta", 0)]
#[case("alpha\\\\\\\r\nbeta", 1)]
#[case("alpha\\\\\\\\\r\nbeta", 0)]
/// Asserts CRLF source, once normalized, keeps the odd-run rule.
fn normalizing_crlf_source_preserves_the_odd_run_rule(#[case] body: &str, #[case] expected: usize) {
    // rustc normalizes CRLF to LF when it loads a source file, so the scanner
    // is handed the normalized body. Applying that normalization first is what
    // makes the same odd-run rule apply to CRLF source.
    let normalized = body.replace("\r\n", "\n");
    let continuations = LiteralBody::new(&normalized).scan();

    assert_eq!(
        continuations.len(),
        expected,
        "normalized body {normalized:?} should contain {expected} continuations"
    );
}

/// Asserts an unnormalized CRLF after a backslash is not a continuation.
#[test]
fn raw_crlf_after_a_backslash_is_not_yet_a_continuation() {
    // `rustc_lexer` triggers a continuation only when LF immediately follows
    // the backslash. A caller that has not normalized CRLF is outside the
    // scanner's documented input contract; reporting no continuation is
    // deliberate, because guessing would make the byte ranges depend on where
    // normalization happened.
    let continuations = LiteralBody::new("alpha\\\r\nbeta").scan();

    assert!(
        continuations.is_empty(),
        "raw CRLF body must not scan as a continuation: {continuations:?}"
    );
}

#[test]
fn escape_range_starts_at_the_unpaired_backslash() {
    let body = "alpha\\\\\\\nbeta";
    let continuations = LiteralBody::new(body).scan();
    let continuation = continuations
        .first()
        .expect("three backslashes before LF contain one continuation");

    assert_eq!(continuation.escape_range.start.get(), 7);
    assert_eq!(continuation.escape_range.end.get(), 9);
}

#[test]
fn consumes_mixed_ascii_whitespace_and_blank_lines_after_the_newline() {
    let body = "alpha\\\n \t\n\r  beta";
    let continuation = LiteralBody::new(body)
        .scan()
        .into_iter()
        .next()
        .expect("the odd slash run before LF is a continuation");

    assert_eq!(
        continuation.escape_range,
        BodyOffset::from_index(5)..BodyOffset::from_index(7)
    );
    assert_eq!(
        continuation.skipped_whitespace_range,
        BodyOffset::from_index(7)..BodyOffset::from_index(13)
    );
    assert_eq!(continuation.kind, ContinuationKind::Join);
}

#[test]
fn stops_before_formfeed_because_rust_does_not_consume_it() {
    let body = "alpha\\\n\u{000c}beta";
    let continuation = only_continuation(LiteralBody::new(body).scan());

    assert_eq!(
        continuation.skipped_whitespace_range.start,
        continuation.skipped_whitespace_range.end
    );
    assert_eq!(continuation.kind, ContinuationKind::Join);
}

#[rstest]
#[case(" \\\nbeta", ContinuationKind::LeadingLayoutTrim)]
#[case("alpha\\\n \n", ContinuationKind::TrailingLayoutTrim)]
#[case("\\\n \n", ContinuationKind::LeadingLayoutTrim)]
#[case("alpha\\\n beta", ContinuationKind::Join)]
fn classifies_content_around_a_continuation(
    #[case] body: &str,
    #[case] expected: ContinuationKind,
) {
    let continuation = only_continuation(LiteralBody::new(body).scan());

    assert_eq!(continuation.kind, expected);
}

/// Classifies leading, interior, and trailing continuations in one body.
#[test]
fn classifies_leading_interior_and_trailing_continuations_in_one_body() {
    let body = "\\\n alpha\\\n beta\\\n ";
    let kinds = LiteralBody::new(body)
        .scan()
        .into_iter()
        .map(|continuation| continuation.kind)
        .collect::<Vec<_>>();

    assert_eq!(
        kinds,
        [
            ContinuationKind::LeadingLayoutTrim,
            ContinuationKind::Join,
            ContinuationKind::TrailingLayoutTrim,
        ],
        "body {body:?} should classify as leading, join, then trailing"
    );
}

/// Reports join ranges without splitting a multibyte character.
#[test]
fn reports_join_ranges_on_unicode_boundaries() {
    let body = "λ🦄\\\nβ";
    let continuation = only_continuation(LiteralBody::new(body).scan());
    let prefix_bytes = "λ🦄".len();

    assert_eq!(
        continuation.escape_range.start.get(),
        prefix_bytes,
        "escape must start at the join backslash after {prefix_bytes} bytes of Unicode prefix in \
         {body:?}"
    );
    assert_eq!(
        continuation.escape_range.end.get(),
        prefix_bytes.saturating_add(2),
        "escape must end after the backslash and LF in {body:?}"
    );
    assert_eq!(
        continuation.kind,
        ContinuationKind::Join,
        "body {body:?} should classify as a join"
    );
}

/// Unwraps a scan expected to hold exactly one continuation.
///
/// The length assertion runs first so a body that scanned to none or several
/// reports that count rather than a confusing "no element" panic.
fn only_continuation(continuations: Vec<Continuation>) -> Continuation {
    assert_eq!(continuations.len(), 1);
    continuations
        .into_iter()
        .next()
        .expect("the test body contains exactly one continuation")
}
