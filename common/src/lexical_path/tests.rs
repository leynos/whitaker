//! Tests for lexical path normalization and the `camino` adapter.
//!
//! The step-level tests pin the fold's behaviour on hand-written sequences.
//! The adapter tests cover the platform behaviour that the step model cannot:
//! a Windows prefix and root directory merge into one `Root` step, and a
//! relative working directory is refused. The property test compares the
//! public entry point with the pre-promotion implementation, kept here as an
//! independent test oracle (`LP-D`).

use camino::{Utf8Path, Utf8PathBuf};
use proptest::prelude::*;
use rstest::rstest;

use super::{PathStep, anchor_and_normalize, normalize_steps};

/// Normalize a path and compare with an expected literal.
fn normalized(working_dir: &str, path: &str) -> Option<String> {
    anchor_and_normalize(Utf8Path::new(working_dir), Utf8Path::new(path))
        .map(Utf8PathBuf::into_string)
}

#[rstest]
#[case("/workspace", "target", Some("/workspace/target"))]
#[case("/workspace", "/shared/target", Some("/shared/target"))]
#[case("/workspace", "/workspace/../outside.rs", Some("/outside.rs"))]
#[case("/workspace", "src/./main.rs", Some("/workspace/src/main.rs"))]
#[case("/workspace", "src/../src/main.rs", Some("/workspace/src/main.rs"))]
#[case("/workspace", "../outside.rs", Some("/outside.rs"))]
#[case("/workspace", "..", Some("/"))]
#[case("/workspace", "/", Some("/"))]
#[case("/workspace", "a/b/c/../../d", Some("/workspace/a/d"))]
#[case("/", "x", Some("/x"))]
#[case("relative", "x", None)]
#[case("relative/dir", "/absolute/x", None)]
#[case("", "x", None)]
fn anchoring_and_normalizing_paths(
    #[case] working_dir: &str,
    #[case] path: &str,
    #[case] expected: Option<&str>,
) {
    assert_eq!(
        normalized(working_dir, path).as_deref(),
        expected,
        "anchoring {path:?} at {working_dir:?} should give {expected:?}"
    );
}

#[test]
fn relative_target_paths_are_anchored_at_the_workspace_root() {
    let root = Utf8Path::new("/workspace");
    assert_eq!(
        anchor_and_normalize(root, Utf8Path::new("target")),
        Some(Utf8PathBuf::from("/workspace/target"))
    );
    assert_eq!(
        anchor_and_normalize(root, Utf8Path::new("/shared/target")),
        Some(Utf8PathBuf::from("/shared/target"))
    );
}

#[test]
fn parent_components_are_resolved_before_containment_checks() {
    let root = Utf8Path::new("/workspace");
    assert_eq!(
        anchor_and_normalize(root, Utf8Path::new("/workspace/../outside.rs")),
        Some(Utf8PathBuf::from("/outside.rs"))
    );
    assert_eq!(
        anchor_and_normalize(root, Utf8Path::new("../outside.rs")),
        Some(Utf8PathBuf::from("/outside.rs"))
    );
}

#[test]
fn a_relative_working_directory_is_refused() {
    assert_eq!(
        anchor_and_normalize(Utf8Path::new("relative"), Utf8Path::new("/absolute/x")),
        None
    );
    assert_eq!(
        anchor_and_normalize(Utf8Path::new(""), Utf8Path::new("x")),
        None
    );
}

#[test]
fn a_rooted_path_ignores_the_working_directory() {
    assert_eq!(
        anchor_and_normalize(Utf8Path::new("/workspace"), Utf8Path::new("/x/./y")),
        Some(Utf8PathBuf::from("/x/y"))
    );
}

#[test]
fn step_level_normalisation_pops_names_and_drops_current() {
    let steps: [PathStep<u8>; 5] = [
        PathStep::Root,
        PathStep::Name(b'a'),
        PathStep::Parent,
        PathStep::Current,
        PathStep::Name(b'b'),
    ];
    assert_eq!(
        normalize_steps(&steps),
        vec![PathStep::Root, PathStep::Name(b'b')]
    );
}

#[test]
fn step_level_normalisation_keeps_a_leading_parent_on_unrooted_input() {
    let steps: [PathStep<u8>; 2] = [PathStep::Parent, PathStep::Name(b'a')];
    assert_eq!(normalize_steps(&steps), steps.to_vec());
}

#[test]
fn step_level_normalisation_resets_on_root() {
    let steps: [PathStep<u8>; 3] = [PathStep::Name(b'a'), PathStep::Root, PathStep::Parent];
    assert_eq!(normalize_steps(&steps), vec![PathStep::Root]);
}

#[test]
fn step_level_normalisation_does_not_pop_past_a_root() {
    let steps: [PathStep<u8>; 3] = [PathStep::Root, PathStep::Parent, PathStep::Parent];
    assert_eq!(normalize_steps(&steps), vec![PathStep::Root]);
}

#[test]
fn step_level_normalisation_pops_a_parent_by_a_parent() {
    let steps: [PathStep<u8>; 4] = [
        PathStep::Parent,
        PathStep::Parent,
        PathStep::Name(b'a'),
        PathStep::Parent,
    ];
    assert_eq!(
        normalize_steps(&steps),
        vec![PathStep::Parent, PathStep::Parent]
    );
}

#[cfg(unix)]
#[test]
fn converting_normalized_unix_paths_round_trips() {
    let working_dir = Utf8Path::new("/workspace");
    let cases = [
        "/workspace/src/main.rs",
        "/workspace/target",
        "/outside.rs",
        "/",
        "/workspace/a/d",
    ];
    for case in cases {
        let normalized = anchor_and_normalize(working_dir, Utf8Path::new(case))
            .expect("an absolute unix path should normalize");
        assert_eq!(
            normalized.as_str(),
            case,
            "normalization should be the identity on a normalized unix path"
        );
    }
}

#[cfg(windows)]
#[rstest]
#[case(
    "C:\\workspace",
    "C:\\workspace\\src\\main.rs",
    Some("C:\\workspace\\src\\main.rs")
)]
#[case("C:\\workspace", "src\\main.rs", Some("C:\\workspace\\src\\main.rs"))]
#[case(
    "C:\\workspace",
    "C:\\workspace\\..\\outside.rs",
    Some("C:\\outside.rs")
)]
#[case("C:\\workspace", "\\x", Some("C:\\x"))]
#[case("C:\\workspace", "x", Some("C:\\workspace\\x"))]
#[case("C:\\workspace", "C:x", None)]
#[case("C:\\workspace", "C:", None)]
#[case("C:workspace", "x", None)]
#[case("\\workspace", "x", Some("\\workspace\\x"))]
fn windows_anchoring_and_normalizing_paths(
    #[case] working_dir: &str,
    #[case] path: &str,
    #[case] expected: Option<&str>,
) {
    assert_eq!(
        normalized(working_dir, path).as_deref(),
        expected,
        "anchoring {path:?} at {working_dir:?} should give {expected:?}"
    );
}

/// Pre-promotion oracle: anchor a possibly-relative path and normalize it.
///
/// This is the private `absolute_path` helper that lived in
/// `crates/string_continuation_style/src/driver/edit_policy.rs` before the
/// promotion. It is kept only as the independent oracle for `LP-D`.
fn oracle_absolute_path(root: &Utf8Path, path: Utf8PathBuf) -> Utf8PathBuf {
    let anchored = if path.is_absolute() {
        path
    } else {
        root.join(path)
    };
    let mut normalized = Utf8PathBuf::new();
    for component in anchored.components() {
        use camino::Utf8Component;
        match component {
            Utf8Component::Prefix(_) | Utf8Component::RootDir => {
                normalized.push(component.as_str());
            }
            Utf8Component::CurDir => {}
            Utf8Component::ParentDir => {
                normalized.pop();
            }
            Utf8Component::Normal(segment) => normalized.push(segment),
        }
    }
    normalized
}

/// A working directory that is absolute on this platform.
fn absolute_working_directory() -> impl Strategy<Value = String> {
    let segment = "[A-Za-z0-9_-]{1,12}";
    let components = prop::collection::vec(segment, 1..12);
    components.prop_map(|parts| {
        #[cfg(windows)]
        {
            format!("C:\\{}", parts.join("\\"))
        }
        #[cfg(not(windows))]
        {
            format!("/{}", parts.join("/"))
        }
    })
}

/// One path step fragment: a name, `.`, or `..`.
fn path_fragment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[A-Za-z0-9_-]{1,12}".prop_map(String::from),
        Just(String::from(".")),
        Just(String::from("..")),
    ]
}

/// A relative path of up to 12 fragments.
fn relative_path() -> impl Strategy<Value = String> {
    prop::collection::vec(path_fragment(), 0..12).prop_map(|parts| parts.join("/"))
}

/// An absolute path of up to 12 fragments.
fn absolute_path_of_the_platform() -> impl Strategy<Value = String> {
    relative_path().prop_map(|relative| {
        #[cfg(windows)]
        {
            format!("C:\\{relative}")
        }
        #[cfg(not(windows))]
        {
            format!("/{relative}")
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Adapter agreement: for absolute working directories and paths of up to
    /// 12 fragments, `anchor_and_normalize` equals the pre-promotion oracle.
    #[test]
    fn adapter_agrees_with_the_pre_promotion_oracle(
        working_dir in absolute_working_directory(),
        path in prop_oneof![relative_path(), absolute_path_of_the_platform()],
    ) {
        let root = Utf8Path::new(&working_dir);
        let candidate = Utf8PathBuf::from(&path);
        let expected = oracle_absolute_path(root, candidate.clone());
        prop_assert_eq!(
            anchor_and_normalize(root, &candidate),
            Some(expected),
            "anchoring {} at {} differs from the oracle",
            path,
            working_dir
        );
    }

    /// A path that always contains a `..` that pops a name.
    #[test]
    fn paths_with_a_poppable_parent_match_the_oracle(
        working_dir in absolute_working_directory(),
        name in "[A-Za-z0-9_-]{1,12}",
        suffix in relative_path(),
    ) {
        let root = Utf8Path::new(&working_dir);
        let path = Utf8PathBuf::from(format!("{name}/../{suffix}"));
        let expected = oracle_absolute_path(root, path.clone());
        prop_assert_eq!(
            anchor_and_normalize(root, &path),
            Some(expected),
            "a poppable parent should still agree with the oracle"
        );
    }

    /// A path that always contains a `..` at the root.
    #[test]
    fn paths_with_a_parent_at_the_root_match_the_oracle(
        working_dir in absolute_working_directory(),
        suffix in relative_path(),
    ) {
        let root = Utf8Path::new(&working_dir);
        let path = Utf8PathBuf::from(format!("../{suffix}"));
        let expected = oracle_absolute_path(root, path.clone());
        prop_assert_eq!(
            anchor_and_normalize(root, &path),
            Some(expected),
            "a parent at the root should still agree with the oracle"
        );
    }

    /// A path that always contains a `.`.
    #[test]
    fn paths_with_a_current_directory_match_the_oracle(
        working_dir in absolute_working_directory(),
        suffix in relative_path(),
    ) {
        let root = Utf8Path::new(&working_dir);
        let path = Utf8PathBuf::from(format!("./{suffix}"));
        let expected = oracle_absolute_path(root, path.clone());
        prop_assert_eq!(
            anchor_and_normalize(root, &path),
            Some(expected),
            "a current-directory segment should still agree with the oracle"
        );
    }
}
