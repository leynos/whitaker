//! A type whose only cohesion is a direct `Self::assist(self)` call.
//!
//! `run` and `assist` touch disjoint fields, so without the call edge the type
//! would fall into two LCOM4 components and warn: their branch counts sum to
//! 63, over `wmc_warn` 60, and `run` is a brain method. Recording the direct
//! call joins the methods into one component, so the fixture passes; deleting
//! the edge turns it into a warning, which makes it a non-vacuous negative
//! control for the call-edge rule.

/// A type held together only by one direct self call.
pub struct Dispatcher {
    head: usize,
    tail: usize,
}

impl Dispatcher {
    /// The caller: the only brain method, and the source of the edge.
    pub fn run(&mut self) -> usize {
        let mut total = self.head;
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
        if total > 30 {
            total += 1;
        }
        if total > 31 {
            total += 1;
        }
        if total > 32 {
            total += 1;
        }
        if total > 33 {
            total += 1;
        }
        if total > 34 {
            total += 1;
        }
        if total > 35 {
            total += 1;
        }
        if total > 36 {
            total += 1;
        }
        if total > 37 {
            total += 1;
        }
        if total > 38 {
            total += 1;
        }
        if total > 39 {
            total += 1;
        }
        let _ = Self::assist(self);
        total
    }

    /// The callee: too small to be a brain method, so the count stays at one.
    pub fn assist(&mut self) -> usize {
        let mut total = self.tail;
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
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {
    let mut dispatcher = Dispatcher { head: 0, tail: 0 };
    let _ = dispatcher.run();
}
