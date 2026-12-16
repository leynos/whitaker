//! Two more callers of the private renderer.

/// One labelled item.
pub struct Item {
    /// The item's display name.
    pub name: String,
}

/// Sums the rendered width of both of one item's labels.
pub fn total(item: &Item) -> usize {
    let first = crate::render_label(&item.name);
    let second = crate::render_label(&item.name);
    first + second
}
