//! Boundary fixtures with the limit set to two.

pub mod fixture {
    //! Functions sitting exactly at, and one over, the configured limit.

    // 2, an `if` and its `else`: equal to the limit, so it stays silent.
    pub fn at_limit(flag: bool) { if flag {} else {} }

    // 3, the `for` and the `if` one level deep: one over the limit.
    pub fn above_limit(values: &[u8]) { for value in values { if *value > 0 {} } }
}

// 0: below the limit.
fn main() {}