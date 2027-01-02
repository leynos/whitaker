// run-rustfix
// compile-flags: --edition=2021
#![warn(string_continuation_style)]

//! A glob produced by a macro, as `#[rstest]` cases produce one.
//!
//! `#[rstest]` expands each `#[case]` into a module opening with
//! `use super::*;`. The stand-in macro below does the same, so the only glob in
//! this crate is one the user did not type. The literal is still reported.

#[path = "support.rs.inc"]
mod support;

macro_rules! cases {
    ($($name:ident),*) => {
        $(mod $name {
            //! One case module and its glob.
            use super::*;

            /// Measure the shared value.
            pub fn run() -> usize { VALUE.len() }
        })*
    };
}

const VALUE: &str = "alpha \
    beta";
const _: () = assert!(
    support::same_bytes(VALUE.as_bytes(), b"alpha beta"),
    "the rewrite must keep the literal's bytes"
);

cases!(case_1, case_2);

/// Use each generated case.
fn main() {
    let _ = (case_1::run(), case_2::run());
}
