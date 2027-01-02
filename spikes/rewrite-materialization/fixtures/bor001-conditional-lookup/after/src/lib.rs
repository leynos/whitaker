//! A lookup-then-relookup collection accessor.

use std::collections::HashMap;

/// Returns the entry for `key`, inserting an empty value when it is absent.
pub fn entry_or_default(map: &mut HashMap<u32, String>, key: u32) -> &mut String {
    match map.get_mut(&key) {
        Some(value) => {
            // Existing entry: hand out the borrow directly.
            value
        }
        None => {
            // Missing entry: insert, then borrow the new value.
            map.entry(key).or_insert(String::new())
        }
    }
}

/// Returns the number of entries the map holds.
pub fn len(map: &HashMap<u32, String>) -> usize { map.len() }
