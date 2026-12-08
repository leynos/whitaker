//! Methods spread across three impl blocks of one type form one subject.
//!
//! The inherent, trait and `&T` impls all name the same declaration, so LCOM4
//! and the advice see every method (capture rule 7).

trait Persist {
    fn save(&mut self) -> usize;
}

/// Owns one buffer and spreads its behaviour across three impls.
pub struct Store {
    buffer: Vec<u8>,
}

impl Store {
    /// Reads from the buffer.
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

    /// Helper on the same field.
    pub fn clear(&mut self) { self.buffer.clear(); }
}

impl Persist for Store {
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

fn main() {}
