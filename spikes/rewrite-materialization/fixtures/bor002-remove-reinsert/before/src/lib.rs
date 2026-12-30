//! A counter store updated by removing, mutating, and reinserting an entry.

use std::collections::HashMap;

/// How a counter update can fail.
#[derive(Debug, PartialEq, Eq)]
pub enum CounterError {
    /// The raw increment was not a number.
    Parse,
    /// The key was not present in the store.
    Missing,
}

/// One counter's accumulated hits.
pub struct Counter {
    /// How many hits the counter has seen.
    pub hits: u32,
}

/// Adds `raw` to the counter stored under `key`.
pub fn apply_increment(
    counters: &mut HashMap<String, Counter>,
    key: &str,
    raw: &str,
) -> Result<(), CounterError> {
    let increment: u32 = raw.parse().map_err(|_| CounterError::Parse)?;
    let mut counter = counters.remove(key).ok_or(CounterError::Missing)?;
    // Saturate rather than wrap: counters are monotonic.
    counter.hits = counter.hits.saturating_add(increment);
    counters.insert(key.to_owned(), counter);
    Ok(())
}

/// Returns the number of counters the store holds.
pub fn len(counters: &HashMap<String, Counter>) -> usize { counters.len() }
