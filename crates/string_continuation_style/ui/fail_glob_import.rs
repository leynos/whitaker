// run-rustfix
// aux-build: glob_concat.rs
// compile-flags: --edition=2021
#![warn(string_continuation_style)]

//! A glob import leaves the lint running and changes the suggested spelling.
//!
//! `use glob_concat::*;` binds a `concat`, so a bare `concat!(...)` here would
//! be rejected as ambiguous (E0659). The pass suggests `::core::concat!(...)`,
//! and compiling the fixed file proves that spelling is unambiguous.
//!
//! `fail_plain_join.rs` is the other half: with only the compiler-injected
//! prelude glob, the suggestion stays the bare `concat!(...)`.

#[path = "support.rs.inc"]
mod support;

extern crate glob_concat;

use glob_concat::*;

const VALUE: &str = "alpha \
    beta";
const _: () = assert!(
    support::same_bytes(VALUE.as_bytes(), b"alpha beta"),
    "the rewrite must keep the literal's bytes"
);

/// Exercise the qualified format-string rewrite.
fn main() {
    println!("gamma \
        delta{}", MARK);
}
