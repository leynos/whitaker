//! A subject above `max_methods_for_advice` gets the omission note (VP-C).
//!
//! Four methods exceed the fixture's cap of three, so the clustering never
//! runs and the note names both numbers.

/// A wide type just over the advice cap.
pub struct Wide {
    left: usize,
    right: usize,
}

impl Wide {
    /// Read `left` with branching.
    pub fn one(&self) -> usize {
        let mut total = 0;
        for index in 0..self.left {
            if index > 0 {
                total += 1;
            }
            if index > 1 {
                total += 1;
            }
            if index > 2 {
                total += 1;
            }
        }
        if total > 4 {
            total += 1;
        }
        if total > 5 {
            total += 1;
        }
        total
    }

    /// Read `right` with branching.
    pub fn two(&self) -> usize {
        let mut total = 0;
        for index in 0..self.right {
            if index > 0 {
                total += 1;
            }
            if index > 1 {
                total += 1;
            }
            if index > 2 {
                total += 1;
            }
        }
        if total > 4 {
            total += 1;
        }
        if total > 5 {
            total += 1;
        }
        total
    }

    /// Read both fields.
    pub fn three(&self) -> usize {
        let mut total = 0;
        if self.left > 0 {
            total += 1;
        }
        if self.right > 0 {
            total += 1;
        }
        if self.left > self.right {
            total += 1;
        }
        if self.right > self.left {
            total += 1;
        }
        if total > 2 {
            total += 1;
        }
        total
    }

    /// Read both fields again.
    pub fn four(&self) -> usize {
        let mut total = 0;
        if self.left > 1 {
            total += 1;
        }
        if self.right > 1 {
            total += 1;
        }
        if self.left > self.right {
            total += 1;
        }
        if self.right > self.left {
            total += 1;
        }
        if total > 2 {
            total += 1;
        }
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
