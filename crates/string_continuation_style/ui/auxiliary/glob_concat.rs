// no-prefer-dynamic
//! A dependency whose glob really binds `concat`.
//!
//! The exported macro refuses to expand, so a suggestion that resolved to it
//! would fail to compile. `MARK` gives fixtures a use for the glob that does
//! not depend on the spelling of any suggestion.

#![crate_type = "rlib"]
#![no_std]

/// Gives a glob import of this crate something ordinary to bind.
pub const MARK: usize = 1;

/// Fails to compile wherever a glob-bound `concat!` is reached.
#[macro_export]
macro_rules! concat {
    ($($tokens:tt)*) => {
        ::core::compile_error!("the glob-bound concat! was reached")
    };
}
