//! Compile-fail guard proving `ReleasePackagingError` is non-exhaustive.
//!
//! Matching every current variant without a wildcard must fail for downstream
//! crates so a future variant can arrive without another source-breaking change.

use whitaker_installer::release_packaging::ReleasePackagingError;

/// Match every current packaging error variant exhaustively.
fn error_kind(error: &ReleasePackagingError) -> &'static str {
    match error {
        ReleasePackagingError::Io(_) => "I/O",
        ReleasePackagingError::BinaryNotFound(_) => "binary not found",
        ReleasePackagingError::Zip(_) => "ZIP",
    }
}

/// Keep the exhaustive match reachable during compilation.
fn main() {
    let _ = error_kind;
}
