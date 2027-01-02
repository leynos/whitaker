// run-rustfix
// aux-build: glob_concat.rs
// aux-build: glob_println.rs
// compile-flags: --edition=2021 --crate-type=lib
#![no_std]
#![warn(string_continuation_style)]

//! Without the standard prelude, a glob can take over a format macro's name.
//!
//! `println!` here is the dependency's, reached through the glob with no
//! ambiguity error, and its `literal` matcher would reject a `concat!`
//! argument. The pass therefore withholds format strings in such a crate, and
//! still reports the plain literal beside it.

#[path = "support.rs.inc"]
mod support;

extern crate glob_concat;
extern crate glob_println;

use glob_concat::*;
use glob_println::*;

pub const VALUE: &str = "alpha \
    beta";
const _: () = assert!(
    support::same_bytes(VALUE.as_bytes(), b"alpha beta"),
    "the rewrite must keep the literal's bytes"
);

/// Report a format string the lint must leave alone.
pub fn run() -> usize {
    println!("gamma \
        delta");
    MARK
}
