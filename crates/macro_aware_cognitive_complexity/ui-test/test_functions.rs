//! UI fixture for a `--test` build: tests meet the same limit as other code.
//!
//! In a `--test` build rustc removes the authored `#[test]` attribute and
//! leaves a generated descriptor beside the function. The configured limit is
//! one: the descriptor stays silent, and both branching functions report.

/// Branch above the configured limit without being a test.
fn ordinary_above_limit(value: Option<u8>) -> u8 {
    if value.is_some_and(|inner| inner > 9) {
        return 9;
    }
    match value {
        Some(inner) if inner > 0 => inner,
        Some(_) => 0,
        None => 1,
    }
}

/// Branch above the configured limit while being a harness test.
#[test]
fn harness_test_above_limit() {
    if ordinary_above_limit(Some(3)) == 3 {
        assert_eq!(ordinary_above_limit(None), 1, "`None` must map to 1");
    }
    if ordinary_above_limit(Some(0)) == 0 {
        assert_eq!(ordinary_above_limit(None), 1, "`None` must map to 1");
    }
}

/// Verify that a non-branching test stays within the limit.
#[test]
fn harness_test_at_limit() {
    assert_eq!(ordinary_above_limit(None), 1, "`None` must map to 1");
}
