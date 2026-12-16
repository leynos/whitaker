//! An impl inside `#[cfg(test)] mod tests` is not counted (D-12 ancestry).
//!
//! The fixture runs in the `--test` lane, where the module is active. If its
//! methods were counted, the type's WMC would reach `wmc_deny` 12 and the lint
//! would deny; the library impl alone stays below every threshold.

/// The type whose test-only impl must stay invisible.
pub struct Sample {
    items: Vec<usize>,
}

impl Sample {
    /// The only library method: far below every threshold.
    pub fn len(&self) -> usize {
        self.items.len()
    }
}

#[cfg(test)]
mod tests {
    //! Test-only impl and checks for the `cfg(test)` exclusion fixture.

    use super::Sample;

    impl Sample {
        /// A test-only method that would trip the deny threshold if counted.
        pub fn test_only(&mut self) -> usize {
            let mut total = self.items.len();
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
            total
        }
    }

        /// Verify the test-only impl is reachable.
#[test]
    fn the_test_only_impl_is_exercised() {
        let mut sample = Sample { items: Vec::new() };
        let _ = sample.test_only();
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
