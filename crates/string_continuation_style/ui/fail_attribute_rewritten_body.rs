// run-rustfix
// aux-build: rewrap_body.rs
// compile-flags: --edition=2021
#![warn(string_continuation_style)]

//! A function an attribute macro writes back is still the user's code.
//!
//! The macro rebuilds the item and its braces, as `#[rstest]` does, and keeps
//! the statements. The literal inside them is reported.

#[path = "support.rs.inc"]
mod support;

extern crate rewrap_body;

use rewrap_body::rewrap_body;

/// Check the literal inside a rebuilt body.
#[rewrap_body]
fn rebuilt() {
    let text = "alpha \
        beta";
    assert!(
        support::same_bytes(text.as_bytes(), b"alpha beta"),
        "the rewrite must keep the literal's bytes"
    );
}

/// Run the rebuilt function.
fn main() { rebuilt(); }
