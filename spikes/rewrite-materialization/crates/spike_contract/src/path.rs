//! A `/`-separated path relative to the fixture or workspace root.
//!
//! Paths cross the harness/backend process boundary and appear in reports and
//! golden files, so they are normalized once, here, rather than trusted from
//! JSON. The rules reject the four shapes that would make a report either
//! non-portable or ambiguous: an absolute path, a parent traversal, a
//! backslash separator, and a redundant or trailing separator.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A `/`-separated path relative to the fixture or workspace root.
///
/// The inner value is normalized at construction; every accessor therefore
/// sees the same spelling that was validated.
///
/// ```
/// use spike_contract::WorkspaceRelativePath;
///
/// let path = WorkspaceRelativePath::new("src/lib.rs")?;
/// assert_eq!(path.as_str(), "src/lib.rs");
/// assert!(WorkspaceRelativePath::new("/etc/passwd").is_err());
/// # Ok::<(), spike_contract::PathFault>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceRelativePath(String);

/// Why a candidate path is not a usable workspace-relative path.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PathFault {
    /// The path is empty.
    #[error("the path is empty")]
    Empty,
    /// The path starts with `/`, or names a platform root such as `C:`.
    #[error("`{0}` is absolute; paths must be workspace-relative")]
    Absolute(String),
    /// The path contains a `..` component.
    #[error("`{0}` traverses to a parent directory")]
    ParentTraversal(String),
    /// The path contains a `\` separator, which is not portable.
    #[error("`{0}` contains a backslash; use `/` separators")]
    BackslashSeparator(String),
    /// The path has an empty component, such as `a//b` or `a/`.
    #[error("`{0}` has an empty or trailing path component")]
    EmptyComponent(String),
}

impl WorkspaceRelativePath {
    /// Validate `candidate` and wrap it as a workspace-relative path.
    ///
    /// # Errors
    ///
    /// Returns the [`PathFault`] describing the first rule `candidate` breaks.
    pub fn new(candidate: impl Into<String>) -> Result<Self, PathFault> {
        let raw = candidate.into();
        if raw.is_empty() {
            return Err(PathFault::Empty);
        }
        // `starts_with('/')` covers a POSIX root. `C:` or `C:/x` is a Windows
        // drive designator: a single alphabetic character followed by `:`.
        if raw.starts_with('/') || is_drive_designator(&raw) {
            return Err(PathFault::Absolute(raw));
        }
        if raw.contains('\\') {
            return Err(PathFault::BackslashSeparator(raw));
        }
        if raw.split('/').any(str::is_empty) {
            return Err(PathFault::EmptyComponent(raw));
        }
        if raw.split('/').any(|component| component == "..") {
            return Err(PathFault::ParentTraversal(raw));
        }
        Ok(Self(raw))
    }

    /// Return the path as a borrowed string.
    #[must_use]
    pub fn as_str(&self) -> &str { &self.0 }

    /// Consume the wrapper and return the owned path.
    #[must_use]
    pub fn into_inner(self) -> String { self.0 }
}

/// Return whether `raw` begins with a Windows drive designator such as `C:`.
fn is_drive_designator(raw: &str) -> bool {
    let mut characters = raw.chars();
    matches!(
        (characters.next(), characters.next()),
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic()
    )
}

impl fmt::Display for WorkspaceRelativePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for WorkspaceRelativePath {
    fn as_ref(&self) -> &str { &self.0 }
}

impl TryFrom<&str> for WorkspaceRelativePath {
    type Error = PathFault;

    fn try_from(value: &str) -> Result<Self, Self::Error> { Self::new(value) }
}

impl TryFrom<String> for WorkspaceRelativePath {
    type Error = PathFault;

    fn try_from(value: String) -> Result<Self, Self::Error> { Self::new(value) }
}

impl Serialize for WorkspaceRelativePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for WorkspaceRelativePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_nested_relative_path() {
        let path = WorkspaceRelativePath::new("src/lib.rs").expect("a nested path is valid");
        assert_eq!(path.as_str(), "src/lib.rs", "the path must round-trip");
    }

    #[test]
    fn accepts_a_single_file_and_a_deep_path() {
        for candidate in ["lib.rs", "a/b/c/d/e.rs", "src/alpha.rs"] {
            assert!(
                WorkspaceRelativePath::new(candidate).is_ok(),
                "{candidate} must be accepted"
            );
        }
    }

    #[test]
    fn rejects_absolute_paths() {
        for candidate in ["/etc/passwd", "C:/Users/x", "C:relative"] {
            assert!(
                matches!(
                    WorkspaceRelativePath::new(candidate),
                    Err(PathFault::Absolute(_))
                ),
                "{candidate} must be rejected as absolute"
            );
        }
    }

    #[test]
    fn rejects_parent_traversal_even_where_it_is_harmless() {
        for candidate in ["..", "../a", "a/../b", "a/.."] {
            assert!(
                matches!(
                    WorkspaceRelativePath::new(candidate),
                    Err(PathFault::ParentTraversal(_))
                ),
                "{candidate} must be rejected as traversal"
            );
        }
    }

    #[test]
    fn rejects_backslashes_empty_components_and_the_empty_path() {
        assert_eq!(
            WorkspaceRelativePath::new("src\\lib.rs"),
            Err(PathFault::BackslashSeparator(String::from("src\\lib.rs"))),
            "a backslash is not a portable separator"
        );
        for candidate in ["a//b", "a/", "/a"] {
            let outcome = WorkspaceRelativePath::new(candidate);
            assert!(
                outcome.is_err(),
                "{candidate} must be rejected, got {outcome:?}"
            );
        }
        assert_eq!(
            WorkspaceRelativePath::new(""),
            Err(PathFault::Empty),
            "the empty path names nothing"
        );
    }

    #[test]
    fn a_single_dot_is_not_traversal() {
        // `.` is a legal file name component in a manifest; only `..` escapes.
        assert!(
            WorkspaceRelativePath::new(".hidden").is_ok(),
            "a leading dot is part of the file name"
        );
    }
}
