//! A `#[cfg(test)] impl` must not be counted (D-12).
//!
//! In a `--test` build these methods exist, but the library build does not have
//! them. Counting them would make the two builds disagree, so they are skipped
//! and the subject stays below the thresholds.

/// A type with test-only helpers.
pub struct Analyser {
    samples: Vec<usize>,
}

impl Analyser {
    /// Reads one sample.
    pub fn read(&self) -> usize {
        self.samples.first().copied().unwrap_or(0)
    }
}

#[cfg(test)]
impl Analyser {
    /// A test-only helper with plenty of branching.
    pub fn drain(&mut self) -> usize {
        let mut total = 0;
        for sample in &self.samples {
            if *sample > 0 {
                total += 1;
            }
            if *sample > 1 {
                total += 1;
            }
            if *sample > 2 {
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
        total
    }
}

#[cfg(test)]
mod tests {
    use super::Analyser;

    #[test]
    fn reading_an_empty_analyser_is_zero() {
        assert_eq!(Analyser { samples: Vec::new() }.read(), 0);
    }
}

fn main() {}
