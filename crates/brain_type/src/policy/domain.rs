//! External-domain derivation for foreign references.
//!
//! Two methods that both touch `std::fs` belong together whether they say
//! `File` or `OpenOptions`. Grouping foreign references by domain rather than
//! by item is what makes a decomposition suggestion readable, and it is what
//! "foreign reach" counts against.

/// Return the external domain of a crate-anchored path.
///
/// The domain is the path's first two segments (`std::fs`, `serde::json`), or
/// its only segment when it has one. An empty path has no domain.
///
/// # Examples
///
/// ```
/// use brain_type::policy::domain_of;
///
/// assert_eq!(domain_of("std::fs::File").as_deref(), Some("std::fs"));
/// assert_eq!(domain_of("serde_json").as_deref(), Some("serde_json"));
/// assert_eq!(domain_of(""), None);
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
