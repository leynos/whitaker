//! Shared assertion helpers for the classifier regression modules.

/// Return the sole violation, failing when the count is not exactly one.
pub(crate) fn single_violation<'a>(violations: &'a [String], context: &str) -> &'a str {
    match violations {
        [only] => only,
        _ => panic!("{context}; got {violations:?}"),
    }
}
