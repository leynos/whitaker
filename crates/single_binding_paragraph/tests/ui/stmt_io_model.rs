//! Trybuild twin for the statement I/O model fixture.
//!
//! The integration harness compiles this standalone source so the adapter's
//! diagnostic-silent contract is covered independently of the Cargo-backed
//! example path. It is a condensed version of `examples/stmt_io_model.rs` and
//! stays warning-free under `-D warnings`.

fn main() {
    let _ = receiver(3, Vec::new());
    let _ = assignment(3);
    let _ = closure();
    let _ = fallible(Some(1));
    assertion(1);
}

fn receiver(seed: u32, mut items: Vec<u32>) -> Vec<u32> {
    items.push(seed);
    items
}

const fn compute(seed: u32) -> u32 { seed * 3 }

fn assignment(seed: u32) -> u32 {
    let mut count = 0_u32;
    count += 1;
    let total;
    total = compute(seed);
    count + total
}

fn closure() -> usize {
    let mut items = Vec::new();
    let mut push = || items.push(1_u32);
    push();
    items.len()
}

fn fallible(value: Option<u32>) -> Option<u32> {
    let inner = value?;
    Some(inner + 1)
}

fn assertion(value: u32) {
    assert!(value > 0, "the fixture needs a positive value");
}