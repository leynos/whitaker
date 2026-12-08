//! Derive output must not inflate LCOM4 (D-4).
//!
//! The derived trait impls carry `#[automatically_derived]`, so their generated
//! methods are not members of the subject. Only `touch` counts, and one method
//! is always cohesive.

/// A value with five derives.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tagged {
    label: String,
}

impl Tagged {
    /// Reads the one field.
    pub fn label(&self) -> &str { &self.label }
}

fn main() {}
