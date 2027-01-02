//! Whether the author wrote the construct at a node's span.
//!
//! Attribute macros build some of their own code at the author's spans, so the
//! expansion context calls it authored. `#[tracing::instrument]` puts an
//! `if false { loop {} }` at the function's name and wraps an `async fn` body
//! in a block spanned at its braces; `#[async_trait]` spans its block at the
//! signature's `async` keyword. The source at such a span does not read as the
//! construct, which is what these predicates test.
//!
//! Source that cannot be read is taken to be the author's, so that a lint never
//! stops counting code because a file is unavailable. A macro from another
//! crate is not affected: its nodes carry an expansion context, and
//! [`super::node_origin`] already calls them generated.

use rustc_hir::{
    ClosureKind,
    CoroutineDesugaring,
    CoroutineKind,
    CoroutineSource,
    Expr,
    ExprKind,
    LoopSource,
    MatchSource,
};
use rustc_lint::{LateContext, LintContext};
use rustc_span::Span;

/// Report whether `expr` is an `if`, `match` or bare `loop` whose source does
/// not read as one.
///
/// A `for`, a `while` and a `?` are lowered by the compiler, so their
/// source is not asked.
///
/// # Examples
///
/// ```ignore
/// if is_unwritten_construct(cx, expr) {
///     // Treat the node as macro-generated.
/// }
/// ```
#[must_use]
pub fn is_unwritten_construct(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
    let predicate: fn(&str) -> bool = match expr.kind {
        ExprKind::If(..) => reads_as_if,
        ExprKind::Match(_, _, MatchSource::Normal) => reads_as_match,
        ExprKind::Loop(_, _, LoopSource::Loop, _) => reads_as_loop,
        _ => return false,
    };
    !reads(cx, expr.span, predicate)
}

/// Report whether `expr` is a closure or `async` block that the author did not
/// write, and so one that should open no level of nesting.
///
/// The body of an `async` closure counts too: the closure has already nested
/// it.
///
/// # Examples
///
/// ```ignore
/// if is_unwritten_wrapper(cx, expr) {
///     // Walk the contents at the enclosing depth.
/// }
/// ```
#[must_use]
pub fn is_unwritten_wrapper(cx: &LateContext<'_>, expr: &Expr<'_>) -> bool {
    let ExprKind::Closure(closure) = expr.kind else {
        return false;
    };
    match closure.kind {
        ClosureKind::Coroutine(CoroutineKind::Desugared(
            CoroutineDesugaring::Async,
            CoroutineSource::Block,
        )) => !reads(cx, expr.span, reads_as_async_block),
        ClosureKind::Coroutine(_) => true,
        ClosureKind::Closure | ClosureKind::CoroutineClosure(_) => {
            !reads(cx, expr.span, reads_as_closure)
        }
    }
}

/// Apply `predicate` to the source at `span`, taking unreadable source to be
/// what the author wrote.
fn reads(cx: &LateContext<'_>, span: Span, predicate: fn(&str) -> bool) -> bool {
    cx.sess()
        .source_map()
        .span_to_snippet(span)
        .map_or(true, |source| predicate(&source))
}

fn reads_as_if(source: &str) -> bool { starts_with_keyword(inside(source), "if") }

fn reads_as_match(source: &str) -> bool { starts_with_keyword(inside(source), "match") }

fn reads_as_loop(source: &str) -> bool {
    let code = inside(source);
    code.starts_with('\'') || starts_with_keyword(code, "loop")
}

fn reads_as_async_block(source: &str) -> bool {
    let code = inside(source);
    starts_with_keyword(code, "async") && code.trim_end_matches([')', ' ', '\n']).ends_with('}')
}

fn reads_as_closure(source: &str) -> bool {
    let code = inside(source);
    code.starts_with('|')
        || ["move", "async", "static", "const", "for"]
            .iter()
            .any(|keyword| starts_with_keyword(code, keyword))
}

/// Skip the parentheses, comments and space that may open an expression's span.
///
/// rustc widens the span of a parenthesised expression to its parentheses.
fn inside(mut source: &str) -> &str {
    loop {
        let trimmed = source.trim_start();
        source = if let Some(rest) = trimmed.strip_prefix('(') {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("//") {
            rest.split_once('\n').map_or("", |(_, next)| next)
        } else if let Some(rest) = trimmed.strip_prefix("/*") {
            after_block_comment(rest)
        } else {
            return trimmed;
        };
    }
}

/// Return what follows the block comment whose opening `/*` precedes `source`,
/// counting the comments nested inside it.
fn after_block_comment(source: &str) -> &str {
    let mut depth = 1_usize;
    let mut rest = source;
    while depth > 0 {
        let Some(at) = rest.find(['*', '/']) else {
            return "";
        };
        let tail = rest.get(at..).unwrap_or_default();
        let (step, next) = if let Some(next) = tail.strip_prefix("*/") {
            (false, next)
        } else if let Some(next) = tail.strip_prefix("/*") {
            (true, next)
        } else {
            rest = tail.get(1..).unwrap_or_default();
            continue;
        };
        depth = if step { depth + 1 } else { depth - 1 };
        rest = next;
    }
    rest
}

/// Report whether `source` begins with `keyword` as a whole word.
fn starts_with_keyword(source: &str, keyword: &str) -> bool {
    source
        .strip_prefix(keyword)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::plain("if ready {}", true)]
    #[case::parenthesised("((if ready {}))", true)]
    #[case::after_comments("( /* a /* nested */ one */ // line\n if ready {})", true)]
    #[case::a_name("handler", false)]
    #[case::longer_word("iffy()", false)]
    #[case::braces("{ if ready {} }", false)]
    fn an_if_is_recognized(#[case] source: &str, #[case] expected: bool) {
        assert_eq!(reads_as_if(source), expected, "{source}");
    }

    #[rstest]
    #[case::labelled("'outer: loop {}", true)]
    #[case::plain("loop {}", true)]
    #[case::a_name("handler", false)]
    fn a_loop_is_recognized(#[case] source: &str, #[case] expected: bool) {
        assert_eq!(reads_as_loop(source), expected, "{source}");
    }

    #[rstest]
    #[case::block("async {}", true)]
    #[case::moved("async move { x }", true)]
    #[case::parenthesised("(async { x })", true)]
    #[case::keyword_alone("async", false)]
    #[case::braces("{ x }", false)]
    fn an_async_block_is_recognized(#[case] source: &str, #[case] expected: bool) {
        assert_eq!(reads_as_async_block(source), expected, "{source}");
    }

    #[rstest]
    #[case::bare("|x| x", true)]
    #[case::moved("move || 1", true)]
    #[case::higher_ranked("for<'a> |x: &'a u8| x", true)]
    #[case::parenthesised("(|| 1)", true)]
    #[case::braces("{ x }", false)]
    fn a_closure_is_recognized(#[case] source: &str, #[case] expected: bool) {
        assert_eq!(reads_as_closure(source), expected, "{source}");
    }
}
