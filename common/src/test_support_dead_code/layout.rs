//! Recognizes integration-test crate roots from their file paths.
//!
//! Cargo builds each `tests/<name>.rs` file and each `tests/<name>/main.rs`
//! file as its own integration-test crate (`X-1`). The early lint pass sees
//! only the compiler's crate root path, which is relative under Cargo and
//! absolute under a test harness, so this kernel anchors it at the session's
//! working directory, normalizes it lexically, and matches Cargo's
//! auto-discovery shape by trailing components (`DEC-003`). It does not use
//! `sess.opts.test`, which is wrong for `harness = false` targets and for
//! `--lib --test` unit-test builds alike.

use camino::Utf8Path;

use crate::lexical_path::anchor_and_normalize;

/// Which Cargo auto-discovery shape a crate root has.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum HarnessShape {
    /// `tests/<name>.rs`.
    FlatFile,
    /// `tests/<name>/main.rs`.
    DirectoryMain,
}

/// A crate root recognized as an integration-test crate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntegrationTestRoot {
    normalized_root: camino::Utf8PathBuf,
    shape: HarnessShape,
}

impl IntegrationTestRoot {
    /// Classifies a crate root as an integration-test root, if it has one of
    /// Cargo's auto-discovery shapes.
    ///
    /// The root is anchored at `working_dir` and normalized lexically first,
    /// so `x/../tests/a.rs` and `tests/a.rs` classify alike. Returns `None`
    /// when `working_dir` is not absolute, or when the normalized root is not
    /// `tests/<name>.rs` or `tests/<name>/main.rs` with a non-empty name.
    ///
    /// # Examples
    ///
    /// ```
    /// use camino::Utf8Path;
    /// use whitaker_common::test_support_dead_code::layout::{HarnessShape, IntegrationTestRoot};
    ///
    /// let flat = IntegrationTestRoot::classify(Utf8Path::new("/w"), Utf8Path::new("tests/cli.rs"))
    ///     .expect("a flat integration-test root should classify");
    /// assert_eq!(flat.shape(), HarnessShape::FlatFile);
    /// assert!(
    ///     IntegrationTestRoot::classify(Utf8Path::new("/w"), Utf8Path::new("src/lib.rs"),).is_none()
    /// );
    /// ```
    #[must_use]
    pub fn classify(working_dir: &Utf8Path, crate_root: &Utf8Path) -> Option<Self> {
        let normalized_root = anchor_and_normalize(working_dir, crate_root)?;
        let shape = classify_steps(&normalized_root)?;
        Some(Self {
            normalized_root,
            shape,
        })
    }

    /// Returns the normalized absolute root path.
    #[must_use]
    pub fn normalized_root(&self) -> &Utf8Path { &self.normalized_root }

    /// Returns the recognized Cargo auto-discovery shape.
    #[must_use]
    pub const fn shape(&self) -> HarnessShape { self.shape }
}

/// Matches the trailing components of a normalized root against `DEC-003`.
///
/// The directory shape is tested first, so `tests/tests/main.rs` is a
/// directory-shaped root named `tests`. A flat root's file name must end in
/// `.rs` with a non-empty stem, which rejects `tests/.rs`. Every other
/// component must be ordinary; a normalized absolute path has no `.` or `..`
/// left, and a leading `Root` or platform prefix is skipped.
fn classify_steps(root: &Utf8Path) -> Option<HarnessShape> {
    let mut names: Vec<&str> = Vec::new();
    for component in root.components() {
        match component {
            camino::Utf8Component::Normal(segment) => names.push(segment),
            camino::Utf8Component::Prefix(_) | camino::Utf8Component::RootDir => {}
            camino::Utf8Component::CurDir | camino::Utf8Component::ParentDir => return None,
        }
    }
    match names.as_slice() {
        [.., "tests", name, "main.rs"] if !name.is_empty() => Some(HarnessShape::DirectoryMain),
        [.., "tests", file] if has_rust_extension(file) => Some(HarnessShape::FlatFile),
        _ => None,
    }
}

/// Reports whether `file` ends in `.rs` with a non-empty stem.
///
/// The comparison is deliberately case-sensitive: Cargo recognizes only the
/// lowercase extension on every platform, and a `.RS` file is not a test root.
fn has_rust_extension(file: &str) -> bool {
    file.strip_suffix(".rs")
        .is_some_and(|stem| !stem.is_empty())
}

#[cfg(test)]
#[path = "layout/tests.rs"]
mod tests;
