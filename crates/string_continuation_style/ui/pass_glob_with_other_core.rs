// aux-build: glob_concat.rs
// compile-flags: --edition=2021
#![warn(string_continuation_style)]

//! Another crate takes the name `core`, so `::core::concat!` would reach it.
//!
//! The dependency's `concat!` refuses to expand. With a glob in the crate no
//! rewrite is sure to resolve, and the lint reports nothing.

extern crate glob_concat as core;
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

/// Use the glob and the renamed crate.
fn main() {
    let _ = (MARK, core::MARK);
}
