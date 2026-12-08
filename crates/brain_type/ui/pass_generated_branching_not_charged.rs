//! Branching a macro generates must not be charged (VP-P).
//!
//! The authored method's own body is trivial. Everything verbose arrives from
//! the macro expansion, whose nodes are generated, so the method is neither
//! complex nor a brain method.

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
        total
    }};
}

/// A type whose only method defers to a macro.
pub struct Shell {
    seeds: Vec<usize>,
}

impl Shell {
    /// Runs the macro-generated body.
    pub fn run(&mut self) -> usize {
        let value = verbose!();
        self.seeds.push(value);
        value
    }
}

fn main() {}
