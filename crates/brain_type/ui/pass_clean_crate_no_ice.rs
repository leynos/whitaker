//! A crate with foreign references and no findings must not ICE.
//!
//! Paths are rendered from the def path plus crate name rather than
//! `def_path_str`, so no trimmed path is constructed without a diagnostic and
//! the session ends cleanly (ADR 0015 location rule 8).

use std::collections::HashMap;
use std::fmt::Debug;

/// A small map wrapper with no complexity.
pub struct Registry {
    entries: HashMap<String, usize>,
}

impl Registry {
    /// Look an entry up.
    pub fn get(&self, key: &str) -> Option<&usize> { self.entries.get(key) }

    /// Insert an entry.
    pub fn insert(&mut self, key: String, value: usize) { self.entries.insert(key, value); }

    /// Render a debug view into a string.
    pub fn describe<T: Debug>(value: &T) -> String { format!("{value:?}") }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
