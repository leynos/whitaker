//! The values the installer test classifier enforces.
//!
//! Kept apart from the checks so the pinned inventory and the two source
//! markers read as data, and so a change to the convention is a change to one
//! small table rather than to the logic that applies it.

/// The file-name prefix every slow installer test binary carries.
pub(crate) const SLOW_PREFIX: &str = "slow_";

/// The source marker that declares an integration test binary slow.
///
/// The marker is deliberately plain text: it is copied with the file when a
/// test is renamed or split, so the intent to be slow survives an edit that
/// the binary-name filter alone cannot observe.
pub(crate) const SLOW_MARKER: &str = "nextest-slow";

/// The source marker that declares an integration test binary fast.
///
/// Requiring one of the two markers on every target is what makes an
/// undetected slow test fail rather than pass. A new slow test that is never
/// marked, or a split part whose module documentation was not copied, is
/// undeclared, and the classifier names it.
pub(crate) const FAST_MARKER: &str = "nextest-fast";

/// The default filter the profile must carry.
///
/// The binary clause is scoped to the installer package, because the prefix is
/// a naming convention rather than a workspace-wide namespace: an unrelated
/// target named `slow_parser` elsewhere in the workspace must stay eligible.
/// The clause is a regular expression anchored with `^`, so it matches every
/// installer binary whose name starts with [`SLOW_PREFIX`]. The parentheses
/// are load-bearing: `not` binds tighter than `|`, so without them the example
/// exclusion would be re-included by the union. `kind(example)` stays because
/// Dylint fixture examples are spawned by their own UI harnesses; naming the
/// whole filter here makes any change to the exclusion set a review event.
///
/// The package name is repeated from `installer/Cargo.toml`; the guard asserts
/// the manifest still names it, so a rename cannot leave this clause pointing
/// at nothing.
pub(crate) const REQUIRED_DEFAULT_FILTER: &str =
    "not ((package(whitaker-installer) & binary(/^slow_/)) | kind(example))";

/// Every installer test target this repository ships today.
///
/// Both directions are pinned. A target added without a declaration is
/// reported by [`super::classifier::convention_violations`]; a target removed
/// or renamed is reported here, so a rename cannot quietly pair a new name
/// with a stale declaration. Update this list in the same change that adds,
/// removes, or renames an installer test target.
pub(crate) const EXPECTED_TEST_TARGETS: &[&str] = &[
    "behaviour_artefact",
    "behaviour_artefact_packaging",
    "behaviour_binstall",
    "behaviour_core",
    "behaviour_dependency_binaries",
    "behaviour_docs",
    "behaviour_install_metrics",
    "behaviour_installer_release",
    "behaviour_packaging_cli",
    "behaviour_prebuilt",
    "behaviour_release_packaging_cli",
    "behaviour_staging",
    "behaviour_workflows",
    "bootstrap_properties",
    "bootstrap_run",
    "clippy_snapshot_cli",
    "dry_run_snapshot",
    "macro_aware_complexity",
    "prebuilt_markers",
    "slow_cli",
    "slow_toolchain",
    "tracing_cli",
    "ui",
    "whitaker_ls_wrapper",
    "windows_verify_installed_bootstrap",
    "windows_wrapper_adjacent",
];

/// What one test target declares about the default profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Classification {
    /// Declared slow, so the default profile must exclude it.
    Slow,
    /// Declared fast, so the default profile must include it.
    Fast,
    /// Declared neither, or declared both, which is ambiguous and wrong.
    Undeclared,
}

impl Classification {
    /// Read the classification from a source's module documentation.
    ///
    /// Only the leading `//!` block declares a class. Searching the whole file
    /// would let a marker quoted in a test body or a fixture string flip the
    /// declaration in either direction. Declaring both markers in that block
    /// is [`Classification::Undeclared`] because the intent is contradictory;
    /// the classifier reports it rather than guessing.
    pub(crate) fn of(contents: &str) -> Self {
        let documentation = module_documentation(contents);
        match (
            documentation.contains(SLOW_MARKER),
            documentation.contains(FAST_MARKER),
        ) {
            (true, false) => Self::Slow,
            (false, true) => Self::Fast,
            (true, true) | (false, false) => Self::Undeclared,
        }
    }
}

/// Return the leading `//!` documentation block of a source file.
///
/// The scan stops at the first line that is not module documentation, so an
/// inner attribute or the first item ends the declaration block.
fn module_documentation(contents: &str) -> String {
    contents
        .lines()
        .take_while(|line| line.trim_start().starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n")
}
