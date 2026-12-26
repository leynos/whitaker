//! Guard that keeps this lint crate's library unit tests collectable.
//!
//! The collector, driver configuration, and visitor helpers are crate-private,
//! so their `rstest` tables and `proptest` properties run only as library unit
//! tests. A `test = false` entry under `[lib]` silently removes that target
//! from `make test` without failing any build, which is how those tests went
//! dead before issue #724. This guard reads the manifest at compile time and
//! fails if the library test target is disabled again.

use rstest::rstest;

const MANIFEST: &str = include_str!("../Cargo.toml");

/// Return the `[lib] test` value the manifest declares, if any.
fn declared_lib_test_flag(manifest: &toml::Value) -> Option<bool> {
    manifest
        .get("lib")
        .and_then(|lib| lib.get("test"))
        .and_then(toml::Value::as_bool)
}

#[rstest]
fn library_unit_tests_remain_enabled() {
    let manifest: toml::Value = toml::from_str(MANIFEST).expect("Cargo.toml should parse as TOML");

    assert_ne!(
        declared_lib_test_flag(&manifest),
        Some(false),
        "`[lib] test = false` hides the crate-private unit tests from `make test` (issue #724)"
    );
}

#[rstest]
#[case::absent("[lib]\ncrate-type = [\"rlib\"]\n", None)]
#[case::enabled("[lib]\ntest = true\n", Some(true))]
#[case::disabled("[lib]\ntest = false\n", Some(false))]
#[case::no_lib_table("[package]\nname = \"x\"\n", None)]
fn declared_lib_test_flag_reads_the_lib_table(
    #[case] manifest_text: &str,
    #[case] expected: Option<bool>,
) {
    let manifest: toml::Value = toml::from_str(manifest_text).expect("case manifest should parse");

    assert_eq!(
        declared_lib_test_flag(&manifest),
        expected,
        "the guard should read `test` from the `[lib]` table only"
    );
}
