//! Branching a macro generates must not be charged (VP-P).
//!
//! The authored method's own body is trivial. Everything verbose arrives from
//! the macro expansion, whose nodes are generated. If the generated branches
//! were charged, WMC would reach 7 and the configured deny threshold of 5.

macro_rules! verbose {
    () => {{
        let mut total = 0;
        if total == 0 {
            total += 1;
        }
        if total == 1 {
            total += 1;
        }
        if total == 2 {
            total += 1;
        }
        if total == 3 {
            total += 1;
        }
        if total == 4 {
            total += 1;
        }
        if total == 5 {
            total += 1;
        }
        total
    }};
}

/// A type whose method defers to a macro, plus a disjoint control method.
pub struct Shell {
    seeds: Vec<usize>,
    runs: usize,
}

impl Shell {
    /// Run the macro-generated body.
    pub fn run(&mut self) -> usize {
        let value = verbose!();
        self.seeds.push(value);
        let total = value + 1;
        total
    }

    /// Touch the disjoint counter so LCOM4 has a second component.
    pub fn reset(&mut self) -> usize {
        if self.runs > 0 {
            self.runs -= 1;
        }
        self.runs
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
