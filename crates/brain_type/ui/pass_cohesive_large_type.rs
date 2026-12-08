//! A large but cohesive type with one brain method stays below the deny rule.
//!
//! WMC 19 is above the fixture's warn threshold, but every method touches the
//! same field, so LCOM4 is one and the warn rule never holds.

/// Accumulates a running total.
pub struct Counter {
    total: usize,
}

impl Counter {
    /// Adds with a little branching.
    pub fn add(&mut self, value: usize) -> usize {
        if value > 0 {
            self.total += value;
        }
        if value > 1 {
            self.total += 1;
        }
        if value > 2 {
            self.total += 1;
        }
        if value > 3 {
            self.total += 1;
        }
        if value > 4 {
            self.total += 1;
        }
        self.total
    }

    /// Adds again, on the same field.
    pub fn add_more(&mut self, value: usize) -> usize {
        if value > 0 {
            self.total += value;
        }
        if value > 1 {
            self.total += 1;
        }
        if value > 2 {
            self.total += 1;
        }
        if value > 3 {
            self.total += 1;
        }
        self.total
    }
}

fn main() {}
