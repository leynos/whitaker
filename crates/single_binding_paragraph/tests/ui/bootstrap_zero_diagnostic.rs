//! Trybuild bootstrap input for the `single_binding_paragraph` UI suite.
//!
//! The integration harness compiles this standalone source to preserve
//! zero-diagnostic coverage independently of the Cargo-backed example path.

fn main() {
    assert_eq!(
        computes_one_binding(3),
        7,
        "the bootstrap should double and increment"
    );
}

const fn computes_one_binding(seed: u32) -> u32 {
    let doubled = seed * 2;
    doubled + 1
}