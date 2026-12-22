//! A validated, path-safe release version.
//!
//! The release version is interpolated into an output path and an archive
//! member path, so a version that carried a path separator or whitespace could
//! escape the output directory. [`ReleaseVersion`] admits exactly the
//! characters that `SemVer` 2.0.0 allows, so no unchecked string reaches a path
//! (`INV-VERSION-SAFE`, D-10).
//!
//! A version such as `..` is admissible, but it is harmless: every archive
//! name and member path prefixes a package and target before it and never
//! places a separator after it. Rejecting `..` specifically would also reject
//! the legitimate string `0.4.0-..`, so the character set is the whole rule.
//!
//! # Examples
//!
//! ```
//! use whitaker_installer::release_version::ReleaseVersion;
//!
//! let version = ReleaseVersion::try_from("0.4.0-rc.1+build.5").expect("valid");
//! assert_eq!(
//!     version.as_str(),
//!     "0.4.0-rc.1+build.5",
//!     "the version must keep its input text"
//! );
//! assert!(
//!     ReleaseVersion::try_from("../0.4.0").is_err(),
//!     "a path separator must be rejected"
//! );
//! ```

use std::fmt;

use thiserror::Error;

/// Determine whether a release version may contain `character`.
///
/// Returns whether `character` is an ASCII alphanumeric or a `SemVer`
/// separator. These are the characters `SemVer` 2.0.0 uses for pre-release and
/// build identifiers, so every `SemVer` string is a subset of this set.
const fn is_admissible(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '+')
}

/// A release version whose characters cannot escape a path component.
///
/// # Examples
///
/// ```
/// use whitaker_installer::release_version::ReleaseVersion;
///
/// let version = ReleaseVersion::try_from(String::from("1.0.0")).expect("valid");
/// assert_eq!(
///     version.to_string(),
///     "1.0.0",
///     "Display must print the validated version"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReleaseVersion(String);

impl ReleaseVersion {
    /// Borrow the underlying version string.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_installer::release_version::ReleaseVersion;
    ///
    /// let version = ReleaseVersion::try_from("0.4.0").expect("valid");
    /// assert_eq!(
    ///     version.as_str(),
    ///     "0.4.0",
    ///     "as_str must return the validated version"
    /// );
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str { &self.0 }
}

impl AsRef<str> for ReleaseVersion {
    /// Borrow the validated version string.
    fn as_ref(&self) -> &str { &self.0 }
}

impl fmt::Display for ReleaseVersion {
    /// Format the validated version string.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A version string that is empty or carries a character outside the
/// admissible set.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("invalid release version {version:?}: {reason}")]
pub struct InvalidReleaseVersion {
    /// The rejected version, quoted so the diagnostic names the input.
    pub version: String,
    /// Why the version was rejected, phrased for the release log.
    pub reason: &'static str,
}

/// Reject an empty version or one carrying a disallowed character.
fn validate(raw: &str) -> Result<(), InvalidReleaseVersion> {
    let reason = if raw.is_empty() {
        "the version is empty"
    } else if let Some(character) = raw.chars().find(|character| !is_admissible(*character)) {
        return Err(InvalidReleaseVersion {
            version: raw.to_owned(),
            reason: disallowed_reason(character),
        });
    } else {
        return Ok(());
    };
    Err(InvalidReleaseVersion {
        version: raw.to_owned(),
        reason,
    })
}

/// Name the class of the first disallowed character, for the diagnostic.
///
/// The message names the class rather than the character, so a control
/// character does not corrupt the log line it appears in.
const fn disallowed_reason(character: char) -> &'static str {
    if character.is_ascii_whitespace() {
        "it contains whitespace"
    } else if !character.is_ascii() {
        "it contains a non-ASCII character"
    } else if character == '/' || character == '\\' {
        "it contains a path separator"
    } else {
        "it contains a character outside '.', '-', and '+'"
    }
}

impl TryFrom<&str> for ReleaseVersion {
    type Error = InvalidReleaseVersion;

    /// Validate a borrowed version string.
    fn try_from(raw: &str) -> Result<Self, Self::Error> {
        validate(raw)?;
        Ok(Self(raw.to_owned()))
    }
}

impl TryFrom<String> for ReleaseVersion {
    type Error = InvalidReleaseVersion;

    /// Validate an owned version string.
    fn try_from(raw: String) -> Result<Self, Self::Error> {
        validate(&raw)?;
        Ok(Self(raw))
    }
}

#[cfg(test)]
#[path = "release_version_tests.rs"]
mod tests;
