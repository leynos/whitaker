//! A configured `excluded_paths` entry suppresses the whole module (D-7).
//!
//! The type's crate-anchored path is matched against the configuration, so no
//! finding is produced even though the method would otherwise cross the
//! thresholds.

/// A legacy module's type, exempt through `excluded_paths`.
pub mod legacy {
    /// Carries behaviour the configuration exempts.
    pub struct Reader {
        items: Vec<usize>,
    }

    impl Reader {
        /// Reads every item with plenty of branching.
        pub fn run(&mut self) -> usize {
            let mut total = 0;
            for item in &self.items {
                if *item > 0 {
                    total += 1;
                }
                if *item > 1 {
                    total += 1;
                }
                if *item > 2 {
                    total += 1;
                }
            }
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
            total
        }
    }
}

fn main() {}
