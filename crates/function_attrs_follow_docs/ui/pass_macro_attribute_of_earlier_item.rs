// aux-build: rstest.rs
//! UI fixture: an earlier item's attribute macro does not precede this doc.
//!
//! The lint recovers attribute-macro attributes from the source text above a
//! doc comment. It must stop at the end of the previous item, so the
//! `#[fixture]` on `first` is never read as an attribute of `second`.
#![warn(function_attrs_follow_docs)]

extern crate rstest;
use rstest::fixture;

/// Documented first, so the attribute macro follows the doc comment.
#[fixture]
fn first() {}

/// A second documented function that sits right after a decorated one.
fn second() {}

fn main() {
    first();
    second();
}
