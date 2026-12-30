//! One caller of the private renderer.

use std::collections::BTreeMap;

use crate::render_label;

/// Sums the rendered width of one borrowed name.
pub fn total(name: String) -> usize {
    let widths: BTreeMap<usize, usize> = BTreeMap::from([(0usize, render_label(name.clone()))]);
    widths.values().copied().sum()
}
