// run-rustfix
// aux-build: glob_concat.rs
// compile-flags: --edition=2015
#![warn(string_continuation_style)]

//! Edition 2015 spells the qualified call through `::std`.
//!
//! `::core::concat!` does not resolve here (E0433): the crate root holds the
//! injected `extern crate std` and no `core`.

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

/// Use the glob-imported name.
fn main() {
    let _ = MARK;
}
