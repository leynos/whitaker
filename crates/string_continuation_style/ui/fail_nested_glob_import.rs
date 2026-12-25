// run-rustfix
// aux-build: glob_concat.rs
// compile-flags: --edition=2021
#![warn(string_continuation_style)]

//! A glob nested in a module and in a `use` tree is treated like any other.
//!
//! The literal beside the glob would see an ambiguous bare `concat!`, so the
//! suggestion is qualified.

#[path = "support.rs.inc"]
mod support;

extern crate glob_concat;

mod outer {
    pub mod inner {
        use {glob_concat::*, crate::support};

        pub const VALUE: &str = "alpha \
            beta";
        const _: () = assert!(support::same_bytes(VALUE.as_bytes(), b"alpha beta"));

        pub fn mark() -> usize { MARK }
    }
}

fn main() {
    let _ = (outer::inner::VALUE, outer::inner::mark());
}
