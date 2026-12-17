//! A capture name: a recipe role, optionally followed by `.` and an index.
//!
//! A recipe schema counts captures per role, and the validator checks that
//! each role's indices run from 0 with no gaps. That check only means
//! something if the name itself distinguishes `use` from `use.0`, so the
//! grammar is a type rather than as string convention: `<role>` or
//! `<role>.<index>`.
//!
//! The role segment is a lower-case identifier with underscores, matching the
//! spelling the recipe schemas use (`param_type`, `clone_arg`, `region`). The
//! index is a `u16`, which no fixture approaches and which keeps the parsed
//! form small.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A capture name: a role, optionally followed by `.` and an index.
///
/// ```
/// use spike_contract::CaptureName;
///
/// let name = CaptureName::parse("use.2")?;
/// assert_eq!(name.role(), "use");
/// assert_eq!(name.index(), Some(2));
/// assert_eq!(CaptureName::parse("binding")?.index(), None);
/// # Ok::<(), spike_contract::NameFault>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CaptureName {
    role: String,
    index: Option<u16>,
}

/// Why a candidate string is not a well-formed capture name.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum NameFault {
    /// The name is empty.
    #[error("a capture name must not be empty")]
    Empty,
    /// The role segment is empty, as in `.0` or `use.`.
    #[error("`{0}` has an empty role segment")]
    EmptyRole(String),
    /// The role segment is not a lower-case identifier with underscores.
    #[error("`{0}` is not a lower-case identifier; use `a`-`z`, `0`-`9`, and `_`")]
    InvalidRole(String),
    /// The index segment is not a decimal `u16`.
    #[error("`{0}` is not a decimal capture index")]
    InvalidIndex(String),
    /// There is more than one `.` separator.
    #[error("`{0}` has more than one `.`; a name is `<role>` or `<role>.<index>`")]
    MultipleSeparators(String),
}

impl CaptureName {
    /// Parse a capture name from its textual form.
    ///
    /// # Errors
    ///
    /// Returns the [`NameFault`] describing why `text` is not a capture name.
    pub fn parse(text: &str) -> Result<Self, NameFault> {
        if text.is_empty() {
            return Err(NameFault::Empty);
        }
        let mut segments = text.split('.');
        let role = segments.next().unwrap_or_default();
        let index = segments.next();
        if segments.next().is_some() {
            return Err(NameFault::MultipleSeparators(String::from(text)));
        }
        if role.is_empty() {
            return Err(NameFault::EmptyRole(String::from(text)));
        }
        if !is_role_segment(role) {
            return Err(NameFault::InvalidRole(String::from(role)));
        }
        match index {
            None => Ok(Self {
                role: String::from(role),
                index: None,
            }),
            Some(digits) => {
                let parsed: u16 = digits
                    .parse()
                    .map_err(|_| NameFault::InvalidIndex(String::from(digits)))?;
                Ok(Self {
                    role: String::from(role),
                    index: Some(parsed),
                })
            }
        }
    }

    /// Construct an unindexed name for `role`.
    #[must_use]
    pub fn unindexed(role: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            index: None,
        }
    }

    /// Return the role segment.
    #[must_use]
    pub fn role(&self) -> &str { &self.role }

    /// Return the index, when the name carries one.
    #[must_use]
    pub const fn index(&self) -> Option<u16> { self.index }
}

/// Return whether `segment` is a non-empty lower-case identifier.
fn is_role_segment(segment: &str) -> bool {
    segment.chars().all(|character| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
    })
}

impl fmt::Display for CaptureName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.index {
            None => formatter.write_str(&self.role),
            Some(index) => write!(formatter, "{}.{index}", self.role),
        }
    }
}

impl FromStr for CaptureName {
    type Err = NameFault;

    fn from_str(text: &str) -> Result<Self, Self::Err> { Self::parse(text) }
}

impl Serialize for CaptureName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for CaptureName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_bare_role() {
        let name = CaptureName::parse("binding").expect("a bare role is valid");
        assert_eq!(name.role(), "binding", "the role must round-trip");
        assert_eq!(name.index(), None, "a bare role carries no index");
        assert_eq!(name.to_string(), "binding", "printing must round-trip");
    }

    #[test]
    fn parses_an_indexed_role() {
        let name = CaptureName::parse("use.0").expect("an indexed role is valid");
        assert_eq!(name.role(), "use", "the role is the segment before the dot");
        assert_eq!(name.index(), Some(0), "the index must be parsed");
        assert_eq!(name.to_string(), "use.0", "printing must round-trip");
    }

    #[test]
    fn parses_underscored_roles() {
        for text in ["param_type", "clone_arg.2", "region", "use.10"] {
            let name = CaptureName::parse(text).expect("the role is a legal identifier");
            assert_eq!(
                name.to_string(),
                text,
                "{text} must round-trip through the name type"
            );
        }
    }

    #[test]
    fn rejects_malformed_names() {
        assert_eq!(CaptureName::parse(""), Err(NameFault::Empty), "empty");
        assert_eq!(
            CaptureName::parse(".0"),
            Err(NameFault::EmptyRole(String::from(".0"))),
            "an empty role is rejected"
        );
        assert_eq!(
            CaptureName::parse("Use"),
            Err(NameFault::InvalidRole(String::from("Use"))),
            "upper case is not part of the grammar"
        );
        assert_eq!(
            CaptureName::parse("use."),
            Err(NameFault::InvalidIndex(String::new())),
            "a trailing dot has no index"
        );
        assert_eq!(
            CaptureName::parse("use.x"),
            Err(NameFault::InvalidIndex(String::from("x"))),
            "a non-numeric index is rejected"
        );
        assert_eq!(
            CaptureName::parse("use.0.0"),
            Err(NameFault::MultipleSeparators(String::from("use.0.0"))),
            "two separators are rejected"
        );
    }

    #[test]
    fn rejects_an_index_beyond_u16() {
        assert_eq!(
            CaptureName::parse("use.65536"),
            Err(NameFault::InvalidIndex(String::from("65536"))),
            "an index that does not fit must be rejected, not wrapped"
        );
    }

    #[test]
    fn names_order_by_role_then_index() {
        let mut names: Vec<CaptureName> = ["use.2", "use.0", "binding"]
            .into_iter()
            .map(|text| CaptureName::parse(text).expect("valid"))
            .collect();
        names.sort();
        let rendered: Vec<String> = names.iter().map(ToString::to_string).collect();
        assert_eq!(
            rendered,
            ["binding", "use.0", "use.2"],
            "ordering must be deterministic and role-major"
        );
    }
}
