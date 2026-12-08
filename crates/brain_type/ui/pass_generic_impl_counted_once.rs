//! A generic impl contributes each method once, whatever its instantiations.
//!
//! HIR holds one `ImplItem` per source method (ADR 0015), so `Wide<T>`'s two
//! methods count twice between them, not once per monomorphization.

/// A generic holder.
pub struct Wide<T> {
    item: T,
}

impl<T> Wide<T> {
    /// Stores an item.
    pub fn new(item: T) -> Self { Self { item } }

    /// Borrows the item.
    pub fn item(&self) -> &T { &self.item }
}

fn main() {}
