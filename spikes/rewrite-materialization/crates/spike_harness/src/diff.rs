//! Unified diffs between two source maps.
//!
//! ADR 0007 step 7 requires the report to say what differs, not merely that
//! something does. A unified diff is the shape a reviewer can paste into a
//! terminal or a pull request; it uses fixture-relative paths only, so no
//! absolute host path leaks into the report.
//!
//! Every file present in either map is diffed in path order. A file present in
//! only one map is shown with an empty counterpart, so an added or removed
//! file is still visible.

use similar::{TextDiff, udiff::UnifiedDiff};
use spike_contract::SourceMap;

/// Render a unified diff for every file in `before` and `after`, in path order.
///
/// Headers are `a/<path>` and `b/<path>`, with `/`-separated fixture-relative
/// paths. The returned text is empty when the two maps are identical.
#[must_use]
pub fn unified_diff(before: &SourceMap, after: &SourceMap) -> String {
    let mut paths: Vec<&spike_contract::WorkspaceRelativePath> = before
        .keys()
        .chain(after.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    paths.sort();
    let mut rendered = String::new();
    for path in paths {
        let old = before.get(path).map_or("", String::as_str);
        let new = after.get(path).map_or("", String::as_str);
        if old == new {
            continue;
        }
        rendered.push_str(&diff_file(path.as_str(), old, new));
    }
    rendered
}

/// Render the unified diff of one file.
///
/// The header names are built here from the fixture-relative path so the
/// `similar` formatter never sees an absolute path.
#[must_use]
pub fn diff_file(path: &str, before: &str, after: &str) -> String {
    let diff = TextDiff::from_lines(before, after);
    let mut unified = UnifiedDiff::from_text_diff(&diff);
    unified.header(&format!("a/{path}"), &format!("b/{path}"));
    unified.to_string()
}

#[cfg(test)]
mod tests {
    use spike_contract::WorkspaceRelativePath;

    use super::*;

    fn path(text: &str) -> WorkspaceRelativePath {
        WorkspaceRelativePath::new(text)
            .unwrap_or_else(|fault| panic!("the test path `{text}` must be valid: {fault}"))
    }

    fn map(entries: &[(&str, &str)]) -> SourceMap {
        entries
            .iter()
            .map(|(key, text)| (path(key), String::from(*text)))
            .collect()
    }

    #[test]
    fn an_identical_pair_renders_nothing() {
        let before = map(&[("src/lib.rs", "fn a() {}\n")]);
        assert!(
            unified_diff(&before, &before).is_empty(),
            "identical trees must render no diff"
        );
    }

    #[test]
    fn a_changed_line_renders_with_fixture_relative_headers() {
        let before = map(&[("src/lib.rs", "fn a() {}\n")]);
        let after = map(&[("src/lib.rs", "fn b() {}\n")]);
        let rendered = unified_diff(&before, &after);
        assert!(
            rendered.contains("--- a/src/lib.rs\n+++ b/src/lib.rs\n"),
            "the headers must use a/ and b/ with the fixture-relative path, got:\n{rendered}"
        );
        assert!(
            rendered.contains("-fn a() {}\n+fn b() {}\n"),
            "the changed line must appear, got:\n{rendered}"
        );
    }

    #[test]
    fn a_file_present_on_one_side_only_is_shown() {
        let before = SourceMap::new();
        let after = map(&[("src/new.rs", "fn new() {}\n")]);
        let rendered = unified_diff(&before, &after);
        assert!(
            rendered.contains("+++ b/src/new.rs\n") && rendered.contains("+fn new() {}\n"),
            "an added file must appear, got:\n{rendered}"
        );
    }
}
