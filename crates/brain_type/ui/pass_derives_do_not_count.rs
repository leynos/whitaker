//! Derive output must not inflate LCOM4 (D-4).
//!
//! The derived trait impls carry `#[automatically_derived]` and are
//! compiler-generated, so their methods are not members of the subject. The
//! authored method is a brain method that touches no field, so LCOM4 stays at
//! one and the warn rule cannot hold. If a derived `clone` were counted, it
//! would access `label` and split the type into two components, which the
//! configured warn rule would report.

/// A value with derived impls and one field-free method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagged {
    label: String,
}

impl Tagged {
    /// Branch enough to be a brain method without touching a field.
    pub fn label(&self) -> usize {
        let mut total = 0;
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
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
