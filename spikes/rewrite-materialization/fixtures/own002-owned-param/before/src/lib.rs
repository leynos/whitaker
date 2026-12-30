//! A label renderer whose owned parameter is only ever cloned from a borrow.

mod alpha;
mod beta;

/// Renders `label` as a width-padded, upper-case field.
#[inline]
fn render_label(label: String) -> usize {
    let width = label.chars().count().max(8);
    let upper = label.to_uppercase();
    width + upper.len()
}

/// Renders one label from the `alpha` module.
pub fn alpha_total(name: &str) -> usize {
    alpha::total(name.to_owned())
}

/// Renders the labels from the `beta` module.
pub fn beta_total(item: &crate::beta::Item) -> usize {
    beta::total(item)
}
