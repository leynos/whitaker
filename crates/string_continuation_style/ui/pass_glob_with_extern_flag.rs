// aux-build: glob_concat.rs
// compile-flags: --edition=2021 --extern core
#![warn(string_continuation_style)]

//! `core` is named on the command line, as a renamed dependency would be.
//!
//! The survey cannot see which crate that names, so with a glob in the crate
//! the lint reports nothing.
//!
//! Control: fail_glob_import.rs

#[path = "support.rs.inc"]
mod support;

const VALUE: &str = "alpha \
    beta";
const _: () = assert!(
    support::same_bytes(VALUE.as_bytes(), b"alpha beta"),
    "the literal must keep its bytes"
);

mod marks {
    //! Supplies the glob.

    pub const MARK: usize = 1;
}

use marks::*;

/// Use the glob.
fn main() {
    let _ = MARK;
}
