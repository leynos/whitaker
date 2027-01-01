// aux-build: rewrite.rs
// edition:2024
//! UI fixture: each authored function reports once, and generated ones never.
//!
//! The limit is zero, so any function the lint scores is reported, including
//! the macro-written wrappers if they were scored.

extern crate rewrite;

use rewrite::{Branching, cases, hollow, nested, rebrace, reemit};

/// Report once, at the function and not at any of its case wrappers.
#[cases]
fn with_cases() {
    if std::env::args().count() > 0 {}
}

/// Report the inner function and not the wrapper round it.
#[nested]
fn moved_inside_a_wrapper() {
    if std::env::args().count() > 0 {}
}

/// Report the inner `async fn` and not the wrapper round it.
#[nested]
async fn moved_inside_an_async_wrapper() {
    if std::env::args().count() > 0 {}
}

/// Score a test behind a generated item span.
#[reemit]
#[test]
fn reemitted_test() {
    if std::env::args().count() > 0 {}
}

/// Score an authored body even when it holds nothing to charge.
#[reemit]
fn reemitted_without_a_branch() {}

/// Report the authored branch although a macro wrote the braces round it.
#[rebrace]
fn authored_branch_in_generated_braces() {
    if std::env::args().count() > 0 {}
}

/// Stay silent: a macro wrote the whole body, so there is nothing to charge.
#[hollow]
fn wholly_generated_body() {
    if std::env::args().count() > 0 {}
}

/// Stay silent for both derived functions.
#[derive(Branching)]
struct Derived {
    field: u8,
}
