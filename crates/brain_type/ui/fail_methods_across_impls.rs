//! Methods spread across three impl blocks of one type form one subject.
//!
//! The inherent, trait and `&T` impls all name the same declaration, so LCOM4
//! and the advice see every method (capture rule 7).

trait Persist {
    /// Save the buffer and report the bytes examined.
    fn save(&mut self) -> usize;
}

/// Owns one buffer and spreads its behaviour across three impls.
pub struct Store {
    buffer: Vec<u8>,
}

impl Store {
    /// Read the buffer.
    pub fn load(&mut self) -> usize {
        let mut total = 0;
        for byte in &self.buffer {
            if *byte > 0 {
                total += 1;
            }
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
        total
    }

    /// Clear the buffer.
    pub fn clear(&mut self) { self.buffer.clear(); }
}

impl Persist for Store {
    /// Save through the borrowed store.
    fn save(&mut self) -> usize {
        let mut total = 0;
        for byte in &self.buffer {
            if *byte > 0 {
                total += 1;
            }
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
        total
    }
}

impl Persist for &Store {
    /// Save through the shared reference impl.
    fn save(&mut self) -> usize {
        let mut total = 0;
        for byte in &self.buffer {
            if *byte > 0 {
                total += 1;
            }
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
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
