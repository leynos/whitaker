// edition:2024
//! A free `.await` can raise a score.
//!
//! The return credit is subtracted only while it does not exceed the branch
//! count. Here the baseline and the `match` make two branches and the three
//! returns make a credit of three, so nothing is subtracted and the score is
//! two. With the `.await` charged there were three branches, the credit applied
//! and the score was zero.

/// Verify a score of 2: two branches and a forfeited credit of three.
pub async fn forfeits_the_credit(kind: u8) -> Result<(), ()> {
    std::future::ready(()).await;
    match kind {
        0 => return Err(()),
        1 => return Ok(()),
        _ => return Err(()),
    }
}

/// Satisfy the harness with an empty entry point.
fn main() {}
