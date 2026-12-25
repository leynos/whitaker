// no-prefer-dynamic
//! A dependency whose glob binds a `println!` with a `literal` matcher.
//!
//! Where the standard prelude does not supply `println!`, this macro wins the
//! name silently. Its matcher takes one literal token, so rewriting that
//! literal into `concat!()` would stop the caller compiling.

#![crate_type = "rlib"]
#![no_std]

/// Formats one literal and discards it.
#[macro_export]
macro_rules! println {
    ($format:literal) => {
        let _ = ::core::format_args!($format);
    };
}
