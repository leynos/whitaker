//! A type with one brain method, low cohesion, and foreign reach warns once.
//!
//! Every warn condition holds at the shipped defaults: WMC 70 clears 60,
//! `parse_all` is a brain method (complexity 30 over 94 lines), and the methods
//! fall into two unrelated field groups. No deny condition holds: 70 < 100,
//! one brain method < 2, and LCOM4 2 < 3, so the finding is a warning that
//! names every measured value.

/// Parse and store a document.
pub struct Parser {
    tokens: Vec<String>,
    tree: Vec<String>,
}

impl Parser {
    /// Parse every token. This is the brain method.
    pub fn parse_all(&mut self) -> usize {
        let mut total = self.tokens.len();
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
        if total > 5 {
            total += 1;
        }
        if total > 6 {
            total += 1;
        }
        if total > 7 {
            total += 1;
        }
        if total > 8 {
            total += 1;
        }
        if total > 9 {
            total += 1;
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
        if total > 15 {
            total += 1;
        }
        if total > 16 {
            total += 1;
        }
        if total > 17 {
            total += 1;
        }
        if total > 18 {
            total += 1;
        }
        if total > 19 {
            total += 1;
        }
        if total > 20 {
            total += 1;
        }
        if total > 21 {
            total += 1;
        }
        if total > 22 {
            total += 1;
        }
        if total > 23 {
            total += 1;
        }
        if total > 24 {
            total += 1;
        }
        if total > 25 {
            total += 1;
        }
        if total > 26 {
            total += 1;
        }
        if total > 27 {
            total += 1;
        }
        if total > 28 {
            total += 1;
        }
        if total > 29 {
            total += 1;
        }
        total
    }

    /// Render the tree.
    pub fn emit(&mut self) -> usize {
        let _ = std::fs::read("unused");
        let mut total = self.tree.len();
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
        if total > 5 {
            total += 1;
        }
        if total > 6 {
            total += 1;
        }
        if total > 7 {
            total += 1;
        }
        if total > 8 {
            total += 1;
        }
        if total > 9 {
            total += 1;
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
        if total > 15 {
            total += 1;
        }
        if total > 16 {
            total += 1;
        }
        if total > 17 {
            total += 1;
        }
        if total > 18 {
            total += 1;
        }
        if total > 19 {
            total += 1;
        }
        total
    }

    /// Annotate the tree, reaching outside the crate.
    pub fn annotate(&mut self) -> usize {
        let mut total = self.tree.len();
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
        if total > 5 {
            total += 1;
        }
        if total > 6 {
            total += 1;
        }
        if total > 7 {
            total += 1;
        }
        if total > 8 {
            total += 1;
        }
        if total > 9 {
            total += 1;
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
        if total > 15 {
            total += 1;
        }
        if total > 16 {
            total += 1;
        }
        if total > 17 {
            total += 1;
        }
        if total > 18 {
            total += 1;
        }
        if total > 19 {
            total += 1;
        }
        total
    }

    /// Discard the parsed tokens.
    pub fn reset(&mut self) {
        self.tokens.clear();
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
