// aux-build: rewrite.rs
// edition:2024
//! UI fixture: each authored function reports once, and generated ones never.
//!
//! The limit is zero, so any function the lint scores is reported, including
//! the macro-written wrappers if they were scored.

extern crate rewrite;

use rewrite::{Branching, cases, nested, reemit};

#[cases]
fn with_cases() {
    if std::env::args().count() > 0 {}
}

#[nested]
fn moved_inside_a_wrapper() {
    if std::env::args().count() > 0 {}
}

#[nested]
async fn moved_inside_an_async_wrapper() {
    if std::env::args().count() > 0 {}
}

#[reemit]
#[test]
fn reemitted_test() {
    if std::env::args().count() > 0 {}
}

#[reemit]
fn reemitted_without_a_branch() {}

#[derive(Branching)]
struct Derived {
    field: u8,
}
