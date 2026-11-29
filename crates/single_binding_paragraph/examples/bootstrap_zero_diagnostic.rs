//! Cargo-backed bootstrap input for the Dylint UI harness.
//!
//! `tests/ui.rs` compiles this example through `dylint_testing::ui::Test` to
//! retain zero-diagnostic coverage for ordinary function bodies.
#![feature(rustc_private)]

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
