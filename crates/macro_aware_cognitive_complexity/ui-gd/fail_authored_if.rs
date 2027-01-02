//! Gaelic (`gd`) fixture: an authored `if` above the configured limit.

pub mod fixture {
    //! Function whose authored branch exceeds the configured limit.

    /// Score 2, for the `if` and its `else`, over the zero limit.
    pub fn authored_if(flag: bool) { if flag {} else {} }
}

/// Provide an entry point, which scores nothing.
fn main() {}