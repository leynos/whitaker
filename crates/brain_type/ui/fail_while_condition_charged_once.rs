//! A `while` charges once, and the condition check it lowers to charges nothing.
//!
//! The loop node charges at depth zero, and each authored `if` inside the body
//! charges twice (one plus its depth). The synthetic condition `if` that the
//! lowering wraps around the body must stay transparent: if it charged, the
//! golden's `(CC, LOC)` would be two higher.

/// A type whose only non-trivial method is one `while` loop.
pub struct Spinner {
    ticks: usize,
}

impl Spinner {
    /// Spin until the counter reaches three, branching five times per turn.
    pub fn spin(&mut self) -> usize {
        let mut total = 0;
        while total < 3 {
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
            total += self.ticks;
        }
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
