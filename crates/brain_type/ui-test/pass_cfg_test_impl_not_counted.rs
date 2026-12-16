//! A `#[cfg(test)] impl` must not be counted (D-12).
//!
//! In a `--test` build these methods exist, but the library build does not have
//! them. Counting them would make the two builds disagree, so they are skipped
//! and the subject stays below the thresholds. `drain` touches its own field,
//! so counting it would split the type into two LCOM4 components and warn.

/// A type with test-only helpers.
pub struct Analyser {
    samples: Vec<usize>,
    processed: usize,
}

impl Analyser {
    /// Read one sample.
    pub fn read(&self) -> usize {
        self.samples.first().copied().unwrap_or(0)
    }
}

#[cfg(test)]
impl Analyser {
    /// Drain the processed counter with plenty of branching.
    pub fn drain(&mut self) -> usize {
        let mut total = self.processed;
        for _ in 0..total {
            if total > 0 {
                total += 1;
            }
            if total > 1 {
                total += 1;
            }
            if total > 2 {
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
        self.processed = total;
        total
    }
}

#[cfg(test)]
mod tests {
    //! Tests for the analyser fixture.

    use super::Analyser;

    /// Verify reading an empty analyser reports zero.
    #[test]
    fn reading_an_empty_analyser_is_zero() {
        assert_eq!(
            Analyser {
                samples: Vec::new(),
                processed: 0,
            }
            .read(),
            0,
            "an empty analyser has no samples to read"
        );
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
