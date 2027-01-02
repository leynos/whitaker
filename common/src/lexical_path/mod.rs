//! Lexical path normalization shared by Whitaker lints.
//!
//! Compiler-reported source paths arrive as the compiler was invoked with
//! them: relative under Cargo, absolute under a test harness, and spelled with
//! `.` or `..` segments. A lint that classifies such a path needs one
//! canonical spelling before it can compare components or check containment.
//! This module owns that decision.
//!
//! Scope and reuse policy (`DEC-005`): the normalizer is lexical only. It
//! edits the component list and never consults the filesystem, so it does not
//! resolve symlinks and must not be used for filesystem access decisions,
//! which go through `cap_std`. It is for classifying compiler-reported source
//! paths, and its public entry point is [`anchor_and_normalize`]. The
//! step-level core (`PathStep` and `normalize_steps`) is crate-private so
//! the Verus model and the Kani harness can reason about the same shape
//! without exposing an internal representation.

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod verification;

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};

/// One lexical component of a path, generic over the name representation so
/// that the Kani bridge can instantiate it with `u8`.
///
/// `Root` stands for a platform prefix together with the root directory, so a
/// Windows path such as `C:\x` maps to one `Root` followed by `Name("x")` and
/// a Unix path `/x` maps to the same two steps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PathStep<N> {
    /// A platform prefix and root directory, or a bare root directory.
    Root,
    /// A `.` segment, which normalizes away.
    Current,
    /// A `..` segment, which pops a name or cancels against a root.
    Parent,
    /// A normal path segment.
    Name(N),
}

/// Normalizes a step sequence in one left fold.
///
/// `Root` resets the stack to a single `Root`. `Current` is dropped. `Parent`
/// pops a `Name` when one is on top, is dropped when `Root` is on top, and is
/// otherwise kept. `Name` is pushed unchanged. On unrooted input a leading
/// `Parent` is therefore kept, which is the lexically correct result; the
/// public entry point never reaches that case because it refuses a relative
/// working directory.
pub(crate) fn normalize_steps<N: Clone>(steps: &[PathStep<N>]) -> Vec<PathStep<N>> {
    let mut stack: Vec<PathStep<N>> = Vec::with_capacity(steps.len());
    for step in steps {
        match step {
            PathStep::Root => {
                stack.clear();
                stack.push(PathStep::Root);
            }
            PathStep::Current => {}
            PathStep::Parent => match stack.last() {
                Some(PathStep::Name(_)) => {
                    stack.pop();
                }
                Some(PathStep::Root) => {}
                _ => stack.push(PathStep::Parent),
            },
            PathStep::Name(_) => stack.push(step.clone()),
        }
    }
    stack
}

/// Resolves a possibly-relative `path` against an absolute `working_dir` and
/// normalizes the result lexically.
///
/// Returns `None` unless `working_dir` is absolute, because a relative
/// working directory cannot anchor a relative path without consulting the
/// process environment. A `path` that is itself absolute ignores
/// `working_dir`, and the caller still must supply an absolute `working_dir`,
/// so on Unix the answer is always an absolute path with no `.` or `..`
/// segments. On Windows a `..` at the root stops there, and a drive-relative
/// path such as `C:x` replaces the working directory as `PathBuf::join` does.
///
/// # Examples
///
/// ```
/// use camino::{Utf8Path, Utf8PathBuf};
/// use whitaker_common::lexical_path::anchor_and_normalize;
///
/// assert_eq!(
///     anchor_and_normalize(Utf8Path::new("/workspace"), Utf8Path::new("src/../main.rs")),
///     Some(Utf8PathBuf::from("/workspace/main.rs")),
/// );
/// assert_eq!(
///     anchor_and_normalize(Utf8Path::new("relative"), Utf8Path::new("x")),
///     None,
/// );
/// ```
#[must_use]
pub fn anchor_and_normalize(working_dir: &Utf8Path, path: &Utf8Path) -> Option<Utf8PathBuf> {
    if !working_dir.is_absolute() {
        return None;
    }
    let (working_prefix, working_steps) = steps_from_path(working_dir);
    let (prefix, steps) = if path.is_absolute() {
        steps_from_path(path)
    } else {
        let (path_prefix, path_steps) = steps_from_path(path);
        if path_prefix.is_some() {
            // A drive-relative path such as `C:x` replaces the base, as
            // `PathBuf::join` does on Windows.
            (path_prefix, path_steps)
        } else {
            let mut combined = working_steps;
            combined.extend(path_steps);
            (working_prefix, combined)
        }
    };
    let normalized = normalize_steps(&steps);
    Some(path_from_steps(prefix.as_deref(), &normalized))
}

/// Splits a path into its platform prefix text and its step sequence.
///
/// The prefix text is kept aside because the step model has no prefix variant:
/// a prefix followed by a root directory becomes one `Root` step, and a prefix
/// without a root (a Windows drive-relative spelling) stays beside a step list
/// with no `Root`.
fn steps_from_path(path: &Utf8Path) -> (Option<String>, Vec<PathStep<String>>) {
    let mut prefix: Option<String> = None;
    let mut steps = Vec::new();
    for component in path.components() {
        match component {
            Utf8Component::Prefix(prefix_component) => {
                prefix = Some(prefix_component.as_str().to_owned());
            }
            Utf8Component::RootDir => steps.push(PathStep::Root),
            Utf8Component::CurDir => steps.push(PathStep::Current),
            Utf8Component::ParentDir => steps.push(PathStep::Parent),
            Utf8Component::Normal(segment) => steps.push(PathStep::Name(segment.to_owned())),
        }
    }
    (prefix, steps)
}

/// Rebuilds a path from a platform prefix and a normalized step sequence.
///
/// The prefix text is pushed first, and the first `Root` step pushes the
/// platform separator, so a Windows `C:` and `Root` rebuild as `C:\`.
fn path_from_steps(prefix: Option<&str>, steps: &[PathStep<String>]) -> Utf8PathBuf {
    let mut result = Utf8PathBuf::new();
    if let Some(prefix_text) = prefix {
        result.push(prefix_text);
    }
    for step in steps {
        match step {
            PathStep::Root => result.push(std::path::MAIN_SEPARATOR_STR),
            PathStep::Current => {}
            PathStep::Parent => result.push(".."),
            PathStep::Name(segment) => result.push(segment.as_str()),
        }
    }
    result
}
