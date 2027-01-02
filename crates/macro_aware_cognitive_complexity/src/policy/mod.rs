//! The compiler-free decisions of the macro-aware complexity lint.
//!
//! The score is the Sonar cognitive complexity that
//! `whitaker_lint_core::hir::sonar_walk` charges. Two questions are left to
//! this lint, and both are answered here without linking rustc: whether a node
//! is a second copy of one already charged, and whether the author wrote the
//! construct at a node's span, which decides whether it charges and nests.

mod ledger;
#[cfg(test)]
mod tests;

pub use ledger::{ChargeLedger, Claim, Construct, Site};
/// Re-exported so that a caller names the same type the ledger was built with.
pub use whitaker_common::node_origin::NodeOrigin;

/// Report whether the source at an `async` block's span reads as one.
///
/// Attribute macros put a function's body inside an `async` block of their own:
/// `#[async_trait]` spans its block at the signature's `async` keyword, and
/// `#[tracing::instrument]` at the body's braces. Neither reads as a block the
/// author wrote, so neither may add a level of nesting to everything inside.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::reads_as_async_block;
///
/// assert!(reads_as_async_block("async move { ready().await }"));
/// assert!(!reads_as_async_block("async"));
/// assert!(!reads_as_async_block("{ ready().await }"));
/// ```
#[must_use]
pub fn reads_as_async_block(source: &str) -> bool {
    starts_with_keyword(source, "async") && source.ends_with('}')
}

/// Report whether the source at a closure's span reads as a closure.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::reads_as_closure;
///
/// assert!(reads_as_closure("move |x| x + 1"));
/// assert!(reads_as_closure("|| 1"));
/// assert!(!reads_as_closure("{ body() }"));
/// ```
#[must_use]
pub fn reads_as_closure(source: &str) -> bool {
    source.starts_with('|')
        || ["move", "async", "static", "const", "for"]
            .iter()
            .any(|keyword| starts_with_keyword(source, keyword))
}

/// Report whether the source at an `if`'s span reads as one.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::reads_as_if;
///
/// assert!(reads_as_if("if ready {}"));
/// assert!(!reads_as_if("handler"));
/// ```
#[must_use]
pub fn reads_as_if(source: &str) -> bool { starts_with_keyword(source, "if") }

/// Report whether the source at a `match`'s span reads as one.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::reads_as_match;
///
/// assert!(reads_as_match("match value {}"));
/// assert!(!reads_as_match("{ value }"));
/// ```
#[must_use]
pub fn reads_as_match(source: &str) -> bool { starts_with_keyword(source, "match") }

/// Report whether the source at a bare `loop`'s span reads as one, labelled or
/// not.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::reads_as_loop;
///
/// assert!(reads_as_loop("'outer: loop {}"));
/// assert!(!reads_as_loop("handler"));
/// ```
#[must_use]
pub fn reads_as_loop(source: &str) -> bool {
    source.starts_with('\'') || starts_with_keyword(source, "loop")
}

/// Report whether `source` begins with `keyword` as a whole word.
fn starts_with_keyword(source: &str, keyword: &str) -> bool {
    source
        .strip_prefix(keyword)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}
