// aux-build: rewrite.rs
// edition:2024
//! UI fixture: a wrapper an attribute macro puts round a whole body adds no
//! level of nesting.
//!
//! Each body below is an `if` inside an `if`, which scores 3: one for the
//! outer, two for the inner. A wrapper taken for a block or closure the author
//! wrote would score it 5.

extern crate rewrite;

use rewrite::{blocked, boxed, enclosed, instrumented};

/// Score 3 with no wrapper at all.
async fn plain(flag: bool) {
    if flag { if flag {} }
}

/// Score 3 in the shape of `#[async_trait]`.
#[boxed]
async fn like_async_trait(flag: bool) {
    if flag { if flag {} }
}

/// Score 3 in the shape of `#[tracing::instrument]`.
#[instrumented]
async fn like_instrument(flag: bool) {
    if flag { if flag {} }
}

/// Score 3 in the shape of `#[tokio::test]`.
#[blocked]
async fn like_tokio_test(flag: bool) {
    if flag { if flag {} }
}

/// Score 3 in the shape of `#[tracing::instrument(err)]` on a plain function.
#[enclosed]
fn like_instrument_err(flag: bool) {
    if flag { if flag {} }
}

/// Call the fixtures so that none is dead code.
fn main() {
    let _ = plain(true);
    let _ = like_async_trait(true);
    let _ = like_instrument(true);
    like_tokio_test(true);
    like_instrument_err(true);
}
