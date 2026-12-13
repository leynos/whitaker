//! A closure body is charged for complexity and counts for cohesion (D-2, D-11).
//!
//! `run` holds all of its branching and its `self.items` access inside a
//! closure; `check` reads `self.items` directly. When the closure body is
//! walked, `run` is a brain method (its closure branches reach
//! `brain_method_min_cc`), and its `self.items` read shares the field with
//! `check`, so LCOM4 is one. WMC, the brain method, and LCOM4 all meet the warn
//! rule, so the type warns. If the nested-body filter stopped at the closure,
//! `run` would be trivial (no brain method) and touch no field (LCOM4 two), so
//! WMC would fall below `wmc_warn` and the fixture would be silent. The warning
//! therefore depends on the closure body being walked.

/// A worker whose behaviour lives in a closure.
pub struct Worker {
    items: Vec<usize>,
}

impl Worker {
    /// Run a closure that branches and reads `self.items`.
    pub fn run(&mut self) -> usize {
        let mut total = 0;
        let mut bump = |value: usize| {
            if value > 0 {
                total += self.items.len();
            }
            if value > 1 {
                total += 1;
            }
            if value > 2 {
                total += 1;
            }
            if value > 3 {
                total += 1;
            }
            if value > 4 {
                total += 1;
            }
        };
        bump(1);
        total
    }

    /// Read `self.items` directly, giving the closure a shared field.
    pub fn check(&self) -> usize { self.items.len() }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
