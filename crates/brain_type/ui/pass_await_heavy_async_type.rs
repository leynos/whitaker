//! `.await` scaffolding is transparent (VP-P).
//!
//! Each `.await` lowers to a `match` around a `loop`. Charging that scaffolding
//! would report every async method, so the mapping skips it and this method
//! stays below the fixture's thresholds.

/// Await one ready value.
async fn ready(value: usize) -> usize { value }

/// A type with many await points and no authored branching.
pub struct Downloader {
    pages: Vec<usize>,
}

impl Downloader {
    /// Await every page.
    pub async fn fetch_all(&mut self) -> usize {
        let mut total = 0;
        total += ready(1).await;
        total += ready(2).await;
        total += ready(3).await;
        total += ready(4).await;
        total += ready(5).await;
        total += ready(6).await;
        for page in &self.pages {
            total += ready(*page).await;
        }
        total
    }
}

/// Provide the entry point the fixture builds as a binary.
fn main() {}
