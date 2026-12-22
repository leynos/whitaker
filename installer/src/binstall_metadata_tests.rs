//! Unit tests for cargo-binstall metadata validation.
//!
//! These tests parse the actual `installer/Cargo.toml` file and verify that
//! the `[package.metadata.binstall]` section matches the specification in
//! the design document (§ Installer release artefacts).

use rstest::rstest;

use super::*;

/// Report whether a URL's final path segment carries the given extension.
///
/// An extension comparison is case-insensitive by convention, so the archive
/// suffix check must not depend on the casing of a generated URL.
fn has_extension(url: &str, expected: &str) -> bool {
    std::path::Path::new(url)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(std::ffi::OsStr::new(expected)))
}

#[rstest]
fn pkg_url_matches_design_document() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let pkg_url = binstall
        .get("pkg-url")
        .and_then(|v| v.as_str())
        .expect("pkg-url not found");
    assert_eq!(pkg_url, PKG_URL_TEMPLATE);
}

#[rstest]
fn bin_dir_matches_design_document() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let bin_dir = binstall
        .get("bin-dir")
        .and_then(|v| v.as_str())
        .expect("bin-dir not found");
    assert_eq!(bin_dir, BIN_DIR_TEMPLATE);
}

#[rstest]
fn default_pkg_fmt_is_tgz() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let pkg_fmt = binstall
        .get("pkg-fmt")
        .and_then(|v| v.as_str())
        .expect("pkg-fmt not found");
    assert_eq!(pkg_fmt, DEFAULT_PKG_FMT);
}

#[rstest]
fn windows_override_uses_zip() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let overrides = binstall
        .get("overrides")
        .and_then(|o| o.as_table())
        .expect("overrides table not found");
    let windows = overrides
        .get(WINDOWS_OVERRIDE_TARGET)
        .and_then(|w| w.as_table())
        .expect("Windows override table not found");
    let pkg_fmt = windows
        .get("pkg-fmt")
        .and_then(|v| v.as_str())
        .expect("pkg-fmt not found in Windows override");
    assert_eq!(pkg_fmt, WINDOWS_PKG_FMT);
    let pkg_url = windows
        .get("pkg-url")
        .and_then(|v| v.as_str())
        .expect("pkg-url not found in Windows override");
    assert_eq!(pkg_url, WINDOWS_PKG_URL_TEMPLATE);
}

#[rstest]
fn pkg_urls_name_their_extension_literally() {
    // `{archive-format}` expands to `tar.gz` for `tgz`, which the release does
    // not publish; the templates must not depend on it.
    assert!(!PKG_URL_TEMPLATE.contains("{archive-format}"));
    assert!(!WINDOWS_PKG_URL_TEMPLATE.contains("{archive-format}"));
    assert!(has_extension(PKG_URL_TEMPLATE, "tgz"));
    assert!(has_extension(WINDOWS_PKG_URL_TEMPLATE, "zip"));
}

#[rstest]
fn no_unexpected_overrides() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let overrides = binstall
        .get("overrides")
        .and_then(|o| o.as_table())
        .expect("overrides table not found");
    assert_eq!(
        overrides.len(),
        1,
        "expected exactly one override (Windows), found {}",
        overrides.len()
    );
    assert!(
        overrides.contains_key(WINDOWS_OVERRIDE_TARGET),
        "expected override key to be {WINDOWS_OVERRIDE_TARGET}"
    );
}

#[rstest]
fn essential_binstall_fields_present() {
    let table = load_cargo_toml().expect("load installer Cargo.toml");
    let binstall = extract_binstall_table(&table).expect("extract binstall table");
    let required = ["pkg-url", "bin-dir", "pkg-fmt"];
    for key in &required {
        assert!(
            binstall.contains_key(*key),
            "missing required binstall field: {key}"
        );
    }
}

#[rstest]
#[case::linux_x86("x86_64-unknown-linux-gnu")]
#[case::linux_arm("aarch64-unknown-linux-gnu")]
#[case::macos_x86("x86_64-apple-darwin")]
#[case::macos_arm("aarch64-apple-darwin")]
fn non_windows_targets_expand_to_tgz(#[case] target: &str) {
    let url = expand_pkg_url("0.2.0", target);
    assert!(
        has_extension(&url, "tgz"),
        "expected URL for {target} to end with .tgz, got {url}"
    );
    assert!(url.contains(target));
    assert!(url.contains("v0.2.0"));
}

#[rstest]
fn windows_target_expands_to_zip() {
    let url = expand_pkg_url("0.2.0", WINDOWS_OVERRIDE_TARGET);
    assert!(
        has_extension(&url, "zip"),
        "expected URL for Windows to end with .zip, got {url}"
    );
}

#[rstest]
fn bin_dir_expands_correctly_for_unix() {
    let dir = expand_bin_dir("0.2.0", "x86_64-unknown-linux-gnu");
    assert_eq!(
        dir,
        "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.0/whitaker-installer"
    );
}

#[rstest]
fn bin_dir_expands_correctly_for_windows() {
    let dir = expand_bin_dir("0.2.0", WINDOWS_OVERRIDE_TARGET);
    assert_eq!(
        dir,
        concat!(
            "whitaker-installer-x86_64-pc-windows-msvc-v0.2.0/",
            "whitaker-installer.exe"
        )
    );
}

#[rstest]
fn pkg_url_contains_repo_url() {
    let url = expand_pkg_url("0.2.0", "x86_64-unknown-linux-gnu");
    assert!(
        url.starts_with(REPO_URL),
        "expected URL to start with {REPO_URL}, got {url}"
    );
}

/// Check `release_for` carries the binary identity and borrowed inputs.
#[test]
fn release_for_carries_the_identity_and_inputs() {
    let version = crate::release_version::ReleaseVersion::try_from("0.4.0").expect("valid version");
    let target = crate::artefact::target::TargetTriple::try_from("x86_64-unknown-linux-gnu")
        .expect("valid target");
    let release = release_for(
        crate::release_binary::ReleaseBinary::Whitaker,
        &version,
        &target,
    );
    assert_eq!(
        release.package_name, "whitaker",
        "package name comes from the binary"
    );
    assert_eq!(
        release.version, "0.4.0",
        "version is borrowed from ReleaseVersion"
    );
    assert_eq!(
        release.target, "x86_64-unknown-linux-gnu",
        "target is borrowed from TargetTriple"
    );
}
