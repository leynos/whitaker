//! Authored desugarings charge exactly once (VP-P).
//!
//! `for`, `while`, `?`, `if let`, `let … else` and labelled `break` are
//! authored. Their compiler scaffolding is not charged a second time, so the
//! exact `(CC, LOC)` in the golden pins the mapping.

fn fallible(value: usize) -> Result<usize, ()> {
    if value == 0 {
        Err(())
    } else {
        Ok(value)
    }
}

/// A type exercising every authored desugaring.
pub struct Desugared {
    items: Vec<usize>,
    source: Vec<usize>,
}

impl Desugared {
    /// Walks every desugaring the mapping table names.
    pub fn run(&mut self) -> Result<usize, ()> {
        let mut total = 0;
        for item in &self.items {
            total += *item;
        }
        while total < 10 {
            total += 1;
        }
        total = fallible(total)?;
        if let Some(first) = self.items.first() {
            total += *first;
        }
        let Some(second) = self.items.get(1) else {
            return Ok(total);
        };
        total += *second;
        'outer: for item in &self.items {
            if *item > 5 {
                break 'outer;
            }
            if *item > 3 {
                continue;
            }
        }
        Ok(total)
    }

    /// Reads the disjoint `source` field, giving LCOM4 a second component.
    pub fn reload(&mut self) -> usize {
        let mut total = 0;
        for entry in &self.source {
            total += *entry;
        }
        total
    }
}

fn main() {}
