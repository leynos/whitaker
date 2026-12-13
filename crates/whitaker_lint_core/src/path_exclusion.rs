//! Module-path scoped suppression shared by Whitaker's lint crates.
//!
//! Several lints accept an `excluded_paths` configuration entry that exempts a
//! module and everything nested beneath it. The matching logic is deliberately
//! free of any `rustc` dependency so ordinary unit and behavioural tests can
//! exercise it; a driver supplies the enclosing path it resolved from the HIR.
//!
//! Rejected entries are returned to the caller rather than logged here, so this
//! crate keeps no logging dependency and each lint keeps its own log target
//! and wording.

use whitaker_common::SimplePath;

/// Maximum length of a malformed entry echoed into a warning, so a pathological
/// configuration value cannot produce an unbounded log line.
const MAX_LOGGED_ENTRY_LEN: usize = 64;

/// Set of module-path prefixes whose items are exempt from a lint.
///
/// Each configured entry is a fully qualified path anchored at the crate
/// identifier (for example `my_app::legacy_io`). An item is excluded when one
/// configured path is a *segment-wise* prefix of the item's own path, so
/// `my_app::legacy_io` exempts that module and everything nested beneath it,
/// but never a sibling such as `my_app::legacy_io_utils`.
///
/// Segment-wise matching is what distinguishes this from a naive string prefix
/// test: `a::b` must not be treated as a prefix of `a::bc`.
///
/// # Examples
///
/// ```
/// use whitaker_common::SimplePath;
/// use whitaker_lint_core::path_exclusion::PathExclusions;
///
/// let build = PathExclusions::build(["my_app::legacy_io"]);
/// assert!(
///     build
///         .exclusions
///         .excludes(&SimplePath::parse("my_app::legacy_io::reader")),
///     "a nested item is excluded"
/// );
/// assert!(
///     !build
///         .exclusions
///         .excludes(&SimplePath::parse("my_app::legacy_io_utils")),
///     "a sibling with a shared text prefix is not excluded"
/// );
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PathExclusions {
    prefixes: Vec<SimplePath>,
}

impl PathExclusions {
    /// Build the exclusion set from configured path strings.
    ///
    /// Malformed entries are rejected before parsing, not compacted: an empty
    /// string, a bare `::`, or a syntactically incomplete path such as
    /// `my_app::` (leading, trailing, or repeated separators) is discarded. This
    /// matters because [`SimplePath::parse`] silently drops empty segments, so
    /// `my_app::` would otherwise collapse to the crate-root prefix `my_app` and
    /// suppress the lint across the whole crate — the opposite of the narrow,
    /// module-scoped exclusion the entry was meant to express.
    ///
    /// Rejected entries are reported through [`PathExclusionsBuild::rejected`]
    /// so the calling lint can warn about them under its own log target.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::path_exclusion::PathExclusions;
    ///
    /// let build = PathExclusions::build(["my_app::legacy_io", "my_app::"]);
    /// assert_eq!(
    ///     build.rejected,
    ///     vec![String::from("my_app::")],
    ///     "the malformed entry is reported"
    /// );
    /// ```
    pub fn build(paths: impl IntoIterator<Item: AsRef<str>>) -> PathExclusionsBuild {
        let mut prefixes: Vec<SimplePath> = Vec::new();
        let mut rejected: Vec<String> = Vec::new();
        for configured in paths {
            let candidate = configured.as_ref();
            if is_well_formed_path(candidate) {
                prefixes.push(SimplePath::parse(candidate));
            } else {
                rejected.push(candidate.to_owned());
            }
        }
        // A deterministic order keeps behaviour reproducible across runs and
        // makes any debug logging of the prefixes stable.
        prefixes.sort_by(|left, right| left.segments().cmp(right.segments()));
        rejected.sort();
        PathExclusionsBuild {
            exclusions: Self { prefixes },
            rejected,
        }
    }

    /// Return `true` when no path exclusions are configured.
    ///
    /// A driver consults this before resolving an item's path so the common
    /// case pays no lookup cost.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::path_exclusion::PathExclusions;
    ///
    /// assert!(
    ///     PathExclusions::default().is_empty(),
    ///     "the default set configures no exclusions"
    /// );
    /// ```
    #[must_use]
    pub const fn is_empty(&self) -> bool { self.prefixes.is_empty() }

    /// Return `true` when `item_path` falls within a configured exclusion.
    ///
    /// `item_path` is the fully qualified path of the item under consideration.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::SimplePath;
    /// use whitaker_lint_core::path_exclusion::PathExclusions;
    ///
    /// let build = PathExclusions::build(["my_app"]);
    /// assert!(
    ///     build
    ///         .exclusions
    ///         .excludes(&SimplePath::parse("my_app::network::client")),
    ///     "a crate-root prefix excludes every nested item"
    /// );
    /// ```
    #[must_use]
    pub fn excludes(&self, item_path: &SimplePath) -> bool {
        let item = item_path.segments();
        self.prefixes
            .iter()
            .any(|prefix| item.starts_with(prefix.segments()))
    }
}

/// The outcome of building a [`PathExclusions`] set.
///
/// `rejected` lists the configured entries that were discarded as malformed, in
/// sorted order, so a caller can warn about each one exactly once.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::path_exclusion::PathExclusions;
///
/// let build = PathExclusions::build(["my_app::legacy_io"]);
/// assert!(build.rejected.is_empty(), "a well-formed entry is kept");
/// assert!(
///     !build.exclusions.is_empty(),
///     "the kept entry populates the exclusion set"
/// );
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[must_use]
pub struct PathExclusionsBuild {
    /// The exclusion set assembled from the well-formed entries.
    pub exclusions: PathExclusions,
    /// The configured entries rejected as malformed.
    pub rejected: Vec<String>,
}

/// Return `true` when `path` is a syntactically complete `::`-delimited path.
///
/// A well-formed entry has one or more non-empty segments and no leading,
/// trailing, or repeated separators. A bare crate name (a single segment) is
/// well formed and legitimately exempts the whole crate; only entries whose raw
/// structure would lose a segment during parsing are rejected.
fn is_well_formed_path(path: &str) -> bool {
    !path.is_empty() && path.split("::").all(|segment| !segment.is_empty())
}

/// Render a malformed entry for a warning: quoted (so control characters are
/// escaped rather than emitted raw) and truncated to a bounded length.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::path_exclusion::bounded_entry;
///
/// assert_eq!(
///     bounded_entry("my_app::"),
///     "\"my_app::\"",
///     "a short entry is quoted verbatim"
/// );
/// ```
#[must_use]
pub fn bounded_entry(entry: &str) -> String {
    if entry.len() <= MAX_LOGGED_ENTRY_LEN {
        return format!("{entry:?}");
    }
    // Truncate on a character boundary so the slice stays valid UTF-8.
    let mut end = MAX_LOGGED_ENTRY_LEN;
    while !entry.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    let truncated = entry.get(..end).unwrap_or(entry);
    format!("{truncated:?}… ({} bytes total)", entry.len())
}

#[cfg(test)]
mod tests {
    //! Tests for `PathExclusions`: malformed-entry rejection, segment-wise
    //! prefix matching (example-based and property-based), and the bounded
    //! rendering used when warning about rejected entries.

    use proptest::prelude::*;
    use rstest::rstest;
    use whitaker_common::SimplePath;

    use super::PathExclusions;

    fn exclusions(paths: &[&str]) -> PathExclusions {
        PathExclusions::build(paths.iter().copied()).exclusions
    }

    #[test]
    fn empty_configuration_reports_empty() {
        assert!(
            exclusions(&[]).is_empty(),
            "no entries must yield an empty set"
        );
    }

    #[test]
    fn configuration_of_only_blank_entries_reports_empty() {
        // Blank and separator-only entries are rejected as malformed, so they
        // never disable the lint wholesale.
        assert!(
            exclusions(&["", "::"]).is_empty(),
            "blank entries must be rejected rather than matched"
        );
    }

    #[test]
    fn populated_configuration_reports_non_empty() {
        assert!(
            !exclusions(&["my_app::legacy_io"]).is_empty(),
            "a well-formed entry must populate the set"
        );
    }

    #[rstest]
    #[case::exact_match(&["my_app::legacy_io"], "my_app::legacy_io", true)]
    #[case::nested_child(&["my_app::legacy_io"], "my_app::legacy_io::reader", true)]
    #[case::deeply_nested(&["my_app::legacy_io"], "my_app::legacy_io::reader::inner", true)]
    #[case::sibling_prefix_does_not_match(&["my_app::legacy_io"], "my_app::legacy_io_utils", false)]
    #[case::unrelated_module(&["my_app::legacy_io"], "my_app::network", false)]
    #[case::shorter_item_than_prefix(&["my_app::legacy_io"], "my_app", false)]
    #[case::crate_root_prefix_matches_everything(&["my_app"], "my_app::network::client", true)]
    #[case::multiple_prefixes_first(&["my_app::a", "my_app::b"], "my_app::a::inner", true)]
    #[case::multiple_prefixes_second(&["my_app::a", "my_app::b"], "my_app::b", true)]
    #[case::multiple_prefixes_none(&["my_app::a", "my_app::b"], "my_app::c", false)]
    #[case::no_exclusions(&[], "my_app::anything", false)]
    fn excludes_matches_on_segment_boundaries(
        #[case] configured: &[&str],
        #[case] item: &str,
        #[case] expected: bool,
    ) {
        let exclusions = exclusions(configured);
        assert_eq!(
            exclusions.excludes(&SimplePath::parse(item)),
            expected,
            "exclusion of {item:?} under {configured:?} should be {expected}"
        );
    }

    #[test]
    fn blank_entries_do_not_exclude_arbitrary_items() {
        // Regression guard: a stray empty entry must not turn into a wildcard.
        let exclusions = exclusions(&["", "my_app::legacy_io"]);
        assert!(
            !exclusions.excludes(&SimplePath::parse("other_app::network")),
            "a blank entry must not match an unrelated item"
        );
        assert!(
            exclusions.excludes(&SimplePath::parse("my_app::legacy_io::reader")),
            "the well-formed entry must still match"
        );
    }

    #[rstest]
    #[case::trailing_separator("my_app::")]
    #[case::leading_separator("::my_app")]
    #[case::repeated_separator("my_app::::legacy_io")]
    #[case::only_separators("::")]
    #[case::empty("")]
    fn malformed_entries_are_rejected(#[case] entry: &str) {
        // A malformed entry must be dropped rather than compacted; otherwise a
        // trailing `::` would widen `my_app::` into the crate-root prefix
        // `my_app` and disable the lint across the whole crate.
        assert!(
            exclusions(&[entry]).is_empty(),
            "entry {entry:?} should be rejected"
        );
    }

    /// Check malformed entries are reported to the caller in sorted order.
    #[test]
    fn malformed_entries_are_reported_to_the_caller() {
        let build = PathExclusions::build(["my_app::legacy_io", "my_app::", ""]);
        assert_eq!(
            build.rejected,
            vec![String::new(), String::from("my_app::")],
            "rejected entries must be reported in sorted order"
        );
    }

    #[test]
    fn incomplete_path_does_not_widen_to_crate_root() {
        // Regression guard for the specific `my_app::` widening hazard: it must
        // not suppress unrelated items in `my_app`.
        let exclusions = exclusions(&["my_app::"]);
        assert!(
            !exclusions.excludes(&SimplePath::parse("my_app::network")),
            "a truncated entry must not exempt a sibling module"
        );
        assert!(
            !exclusions.excludes(&SimplePath::parse("my_app")),
            "a truncated entry must not exempt the crate root"
        );
    }

    #[test]
    fn bounded_entry_quotes_short_values() {
        assert_eq!(
            super::bounded_entry("my_app::"),
            "\"my_app::\"",
            "short entries are quoted verbatim"
        );
    }

    #[test]
    fn bounded_entry_truncates_long_multibyte_values_safely() {
        // A long multi-byte value must truncate on a char boundary (no panic)
        // and report the full byte length. `€` is three bytes, so the 64-byte
        // cap falls mid-character and exercises the boundary back-off.
        let entry = "€".repeat(100);
        let rendered = super::bounded_entry(&entry);
        assert!(rendered.contains("bytes total"), "rendered: {rendered}");
        assert!(rendered.contains("300"), "rendered: {rendered}");
        assert!(
            rendered.len() < entry.len(),
            "rendered: {rendered} should be shorter than {} bytes",
            entry.len()
        );
    }

    // Segments are drawn from a small alphabet with mixed lengths (`b` and `bc`
    // both occur), so the generator frequently produces same-length and longer
    // item paths that share segment *text* with a prefix but differ at a segment
    // boundary — exactly the `a::b` vs `a::bc` hazard segment-wise matching must
    // reject.
    fn segment() -> impl Strategy<Value = String> { "[a-c]{1,3}" }

    proptest! {
        /// Check that configured exclusions match only complete path segments.
        #[test]
        fn excludes_matches_segment_wise_prefix_oracle(
            configured in prop::collection::vec(
                prop::collection::vec(segment(), 1..=3),
                0..=4,
            ),
            item in prop::collection::vec(segment(), 0..=5),
        ) {
            // `::`-joining non-empty segments yields well-formed paths that
            // parse back to the same segments, so the exclusion set mirrors the
            // generated prefixes.
            let paths: Vec<String> = configured
                .iter()
                .map(|segments| segments.join("::"))
                .collect();
            let exclusions = PathExclusions::build(paths).exclusions;
            let item_path = SimplePath::new(item.clone());

            // Oracle: excluded iff some configured prefix is a genuine
            // segment-wise prefix of the item path.
            let expected = configured
                .iter()
                .any(|prefix| item.starts_with(prefix.as_slice()));

            prop_assert_eq!(exclusions.excludes(&item_path), expected);
        }
    }
}
