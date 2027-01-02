//! A lookup-then-relookup collection accessor.

use std::collections::HashMap;

/// Returns the entry for `key`, inserting an empty value when it is absent.
pub fn entry_or_default(map: &mut HashMap<u32, String>, key: u32) -> &mut String {
    if map.contains_key(&key) {
        // Existing entry: hand out the borrow directly.
        map.get_mut(&key).unwrap()
    } else {
        // Missing entry: insert, then borrow the new value.
        map.insert(key, String::new());
        map.get_mut(&key).unwrap()
    }
}

/// Returns the number of entries the map holds.
pub fn len(map: &HashMap<u32, String>) -> usize { map.len() }
