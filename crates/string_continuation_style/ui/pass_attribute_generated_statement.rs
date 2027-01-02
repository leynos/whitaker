// aux-build: rewrap_body.rs
// compile-flags: --edition=2021
#![deny(string_continuation_style)]

//! A statement an attribute macro adds is still expansion.
//!
//! Only the containers a macro writes back are forgiven. The literal in the
//! statement it adds is not the user's to rewrite.
//! Control: fail_attribute_rewritten_body.rs

extern crate rewrap_body;

use rewrap_body::add_statement;

/// Receive the added statement.
#[add_statement]
fn receives_a_statement() {}

/// Run the function.
fn main() { receives_a_statement(); }
