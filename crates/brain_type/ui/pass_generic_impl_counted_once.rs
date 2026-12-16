//! A generic impl contributes each method once, whatever its instantiations.
//!
//! HIR holds one `ImplItem` per source method (ADR 0015), so `Wide<T>`'s two
//! methods count twice between them, not once per monomorphization. Each
//! method is a brain method, so duplicate capture would double WMC from 10 to
//! 20 and cross the configured warn threshold of 11.

/// A generic holder with two disjoint counters.
pub struct Wide<T> {
    payload: T,
    left: usize,
    right: usize,
}

impl<T> Wide<T> {
    /// Store a payload and zero both counters.
    pub fn new(payload: T) -> Self {
        Self {
            payload,
            left: 0,
            right: 0,
        }
    }

    /// Total the left counter with branching.
    pub fn first(&self) -> usize {
        let mut total = self.left;
        if total > 0 {
            total += 1;
        }
        if total > 1 {
            total += 1;
        }
        if total > 2 {
            total += 1;
        }
        if total > 3 {
            total += 1;
        }
        if total > 4 {
            total += 1;
        }
        total
    }

    /// Total the right counter with branching.
    pub fn second(&self) -> usize {
        let mut total = self.right;
        if total > 0 {
            total += 1;
        }
        if total > 1 {
            total += 1;
        }
        if total > 2 {
            total += 1;
        }
        if total > 3 {
            total += 1;
        }
        if total > 4 {
            total += 1;
        }
        total
    }
}

/// Provide the entry point and instantiate both payload types.
fn main() {
    let _unsigned = Wide::new(1usize);
    let _text = Wide::new(String::from("payload"));
}
