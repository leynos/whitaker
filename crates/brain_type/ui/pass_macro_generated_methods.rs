//! A `macro_rules!` getter generator inside an authored impl adds no methods.
//!
//! The generated identifiers come from the macro's expansion, so D-4 excludes
//! them. Only the authored `new` remains.

/// Two fields with macro-generated getters.
pub struct Settings {
    first: usize,
    second: usize,
}

macro_rules! make_getters {
    ($($field:ident),* $(,)?) => {
        $(paste_getter!($field);)*
    };
}

macro_rules! paste_getter {
    ($field:ident) => {};
}

impl Settings {
    /// Builds the settings.
    pub fn new() -> Self {
        Self { first: 0, second: 0 }
    }
}

make_getters!(first, second);

fn main() {}
