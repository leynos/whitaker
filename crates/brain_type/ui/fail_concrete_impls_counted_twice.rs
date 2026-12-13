//! Concrete impls of one generic type each contribute their own methods.
//!
//! `impl Narrow<u8>` and `impl Narrow<String>` are different source impls, so
//! their methods accumulate on the same subject.

/// A generic holder with per-instantiation behaviour.
pub struct Narrow<T> {
    item: T,
}

impl Narrow<u8> {
    /// Read the byte with some branching.
    pub fn read_byte(&self) -> usize {
        let mut total = 0;
        if *&self.item > 0 {
            total += 1;
        }
        if *&self.item > 1 {
            total += 1;
        }
        if *&self.item > 2 {
            total += 1;
        }
        if *&self.item > 3 {
            total += 1;
        }
        if *&self.item > 4 {
            total += 1;
        }
        if *&self.item > 5 {
            total += 1;
        }
        total
    }
}

impl Narrow<String> {
    /// Read the string with some branching.
    pub fn read_string(&self) -> usize {
        let mut total = 0;
        if self.item.len() > 0 {
            total += 1;
        }
        if self.item.len() > 1 {
            total += 1;
        }
        if self.item.len() > 2 {
            total += 1;
        }
        if self.item.len() > 3 {
            total += 1;
        }
        if self.item.len() > 4 {
            total += 1;
        }
        if self.item.len() > 5 {
            total += 1;
        }
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
