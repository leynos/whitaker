//! A configured `excluded_paths` entry suppresses the whole module (D-7).
//!
//! The legacy type would cross the warn thresholds: two disconnected methods and
//! a brain method. The path exclusion keeps it silent. The control module has
//! the same shape on an unexcluded path and warns, which proves the thresholds
//! are reachable and the silence comes from the exclusion.

/// An exempt legacy module.
pub mod legacy {
    /// A self-check applied to a reader.
    pub type Check = fn(&Reader) -> usize;

    /// Carries behaviour the configuration decides on.
    pub struct Reader {
        items: Vec<usize>,
        cursor: usize,
    }

    impl Reader {
        /// Read every item, applying each check to the running total.
        pub fn run(&mut self, checks: &[Check]) -> usize {
            let mut total = 0;
            for item in &self.items {
                total += *item;
            }
            for check in checks {
                total += check(self);
                if total > 10 {
                    total += 1;
                }
                if total > 11 {
                    total += 1;
                }
                if total > 12 {
                    total += 1;
                }
                if total > 13 {
                    total += 1;
                }
                if total > 14 {
                    total += 1;
                }
            }
            total
        }

        /// Advance the disjoint cursor field.
        pub fn advance(&mut self) -> usize {
            if self.cursor < usize::MAX {
                self.cursor += 1;
            }
            self.cursor
        }
    }
}

/// An unexcluded control with the same shape.
pub mod control {
    /// A self-check applied to a reader.
    pub type Check = fn(&Reader) -> usize;

    /// Carries the same behaviour on an unexcluded path.
    pub struct Reader {
        items: Vec<usize>,
        cursor: usize,
    }

    impl Reader {
        /// Read every item, applying each check to the running total.
        pub fn run(&mut self, checks: &[Check]) -> usize {
            let mut total = 0;
            for item in &self.items {
                total += *item;
            }
            for check in checks {
                total += check(self);
                if total > 10 {
                    total += 1;
                }
                if total > 11 {
                    total += 1;
                }
                if total > 12 {
                    total += 1;
                }
                if total > 13 {
                    total += 1;
                }
                if total > 14 {
                    total += 1;
                }
            }
            total
        }

        /// Advance the disjoint cursor field.
        pub fn advance(&mut self) -> usize {
            if self.cursor < usize::MAX {
                self.cursor += 1;
            }
            self.cursor
        }
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
