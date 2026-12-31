// aux-build: rewrite.rs
// edition:2024
//! UI fixture: functions behind a re-emitting attribute macro are scored.
//!
//! The macro writes the `fn` keyword, so each item span is generated while the
//! name and body stay authored. Outside a `--test` build rustc removes the
//! `#[test]` function, so it has nothing to report.

extern crate rewrite;

use rewrite::reemit;

/// Branch above the limit behind a generated item span: reported.
#[reemit]
fn attributed_above_limit() {
    if std::env::args().count() > 0 {}
}

/// Branch above the limit in an `async fn`: reported once.
#[reemit]
async fn attributed_async_above_limit() {
    if std::env::args().count() > 0 {}
}

/// Stay within the limit: silent.
#[reemit]
fn attributed_at_limit() {}

/// Score the closure as its own unit, not as part of this function.
#[reemit]
fn closure_inside_an_attributed_function() {
    let above_limit = |value: usize| if value > 0 { 1 } else { 0 };
    let _ = above_limit(std::env::args().count());
}

/// Disappear before the lint runs outside a `--test` build.
#[test]
fn removed_without_a_test_build() {
    if std::env::args().count() > 0 {}
}

/// Call the fixtures so that none is dead code.
fn main() {
    attributed_above_limit();
    let _ = attributed_async_above_limit();
    attributed_at_limit();
    closure_inside_an_attributed_function();
}
