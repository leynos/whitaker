#![deny(string_continuation_style)]

//! A `$literal` passed through unchanged keeps its continuation.
//!
//! `bare_literal!` expands to the token alone, so no expansion wraps the
//! literal in the tree. Replacing it with `concat!()` would stop the matcher
//! binding, so the pass stays silent.
//! Control: fail_plain_join.rs

macro_rules! bare_literal {
    ($value:literal) => {
        $value
    };
}

const VALUE: &str = bare_literal!(
    "alpha \
     beta"
);
const _: () = assert!(VALUE.len() == 10, "the literal must keep its bytes");

/// Compile the literal pass-through fixture.
fn main() {}
