//! Witness that the default profile's `slow_` exclusion is scoped.
//!
//! The nextest default filter excludes `slow_` binaries only in
//! `whitaker-installer`. This target deliberately carries the prefix in
//! another package: `make test-nextest-slow-scope` asserts that the default
//! profile still lists it, so widening the clause fails that gate instead of
//! silently skipping an unrelated test.

/// The witness's own selection is the assertion; running it is the evidence.
#[test]
fn the_witness_is_selected_by_the_default_profile() {}
