//! A `macro_rules!` getter generator inside an authored impl adds no methods.
//!
//! The generated getters come from a macro expansion, so D-4 excludes them.
//! The `brain_method_min_cc` and `brain_method_min_lines` thresholds are zero,
//! so every method with a body counts as a brain method regardless of its
//! (generated or authored) complexity. The type then has exactly one brain
//! method, the authored `new`, which is below `brain_method_deny_count = 2`. If
//! the two generated getters were counted, the type would have three brain
//! methods, reach the deny count, and be reported. Method inclusion therefore
//! changes the outcome, while generated-body complexity plays no part.

/// Two fields with macro-generated getters.
pub struct Settings {
    first: usize,
    second: usize,
}

macro_rules! make_getters {
    ($($field:ident),* $(,)?) => {
        $(
            /// Read the generated field.
            pub fn $field(&self) -> usize { self.$field }
        )*
    };
}

impl Settings {
    /// Build the settings.
    pub fn new() -> Self {
        Self {
            first: 0,
            second: 0,
        }
    }

    make_getters!(first, second);
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
