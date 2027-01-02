//! External-domain derivation for foreign references.
//!
//! Two methods that both touch `std::fs` belong together whether they say
//! `File` or `OpenOptions`. Grouping foreign references by domain rather than
//! by item is what makes a decomposition suggestion readable.
//!
//! The domain is only used for decomposition advice. The `foreign reach`
//! *metric* counts distinct reference keys (the crate-anchored item paths), not
//! domains: `CapturedSubject::metrics` reports `ForeignReferenceSet::count`,
//! whose entries are keys, so a type touching `std::fs::File` and
//! `std::fs::OpenOptions` has a foreign reach of two even though both share one
//! domain.

/// Return the external domain of a crate-anchored path.
///
/// The domain is the path's first two segments (`std::fs`, `serde::json`), or
/// its only segment when it has one. An empty path has no domain.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::decomposition::domain_of;
///
/// assert_eq!(
///     domain_of("std::fs::File").as_deref(),
///     Some("std::fs"),
///     "a three-segment path keeps its first two segments"
/// );
/// assert_eq!(
///     domain_of("serde_json").as_deref(),
///     Some("serde_json"),
///     "a single-segment path is its own domain"
/// );
/// assert_eq!(domain_of(""), None, "an empty path has no domain");
/// ```
#[must_use]
pub fn domain_of(path: &str) -> Option<String> {
    let mut segments = path.split("::").filter(|segment| !segment.is_empty());
    let first = segments.next()?;
    let domain = segments
        .next()
        .map_or_else(|| first.to_owned(), |second| format!("{first}::{second}"));
    Some(domain)
}

#[cfg(test)]
#[path = "tests/domain.rs"]
mod tests;
