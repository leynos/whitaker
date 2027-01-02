// aux-build: rewrap_body.rs
// compile-flags: --edition=2021
#![deny(string_continuation_style)]

//! What a macro writes around the user's literal is still expansion.
//!
//! Only the containers an attribute macro writes back are forgiven. It adds a
//! statement around one literal here, and a `macro_rules!` macro invokes
//! another attribute macro around the second. Neither literal is reported.
//! Control: fail_attribute_rewritten_body.rs

extern crate rewrap_body;

use rewrap_body::{add_statement, rewrap_body};

/// Receive a statement around the literal named in the attribute.
#[add_statement("alpha \
    beta")]
fn receives_a_statement() {}

macro_rules! rewrapped {
    ($($body:tt)*) => {
        /// Hold the statements under an attribute this macro invokes.
        #[rewrap_body]
        fn from_a_macro() {
            $($body)*
        }
    };
}

rewrapped! {
    let _text = "gamma \
        delta";
}

/// Run the functions.
fn main() {
    receives_a_statement();
    from_a_macro();
}
