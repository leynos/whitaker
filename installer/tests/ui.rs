//! Compile-time guards for installer compatibility contracts.
//!
//! TARGET: installer integration test; nextest class: nextest-fast (default profile runs it)
//!
//! `sha2` 0.11 made two source-breaking changes that the installer had to work
//! around:
//!
//! - `Sha256::finalize()` / `Sha256::digest()` now return `hybrid_array::Array<u8, _>`, which does
//!   not implement [`core::fmt::LowerHex`], so `format!("{:x}", digest)` no longer compiles.
//! - `Sha256` no longer implements [`std::io::Write`], so `io::copy(reader, &mut hasher)` no longer
//!   compiles.
//!
//! These `trybuild` cases pin those breaks: if a future change reintroduces the
//! pre-0.11 pattern — for example by downgrading `sha2` back to 0.10 — the
//! fixtures start compiling and this test fails, flagging the regression.

#[test]
fn sha2_0_11_pre_migration_patterns_fail_to_compile() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/digest_lowerhex.rs");
    cases.compile_fail("tests/ui/hasher_io_write.rs");
}

/// Keep the public dependency-query result and error variant usable downstream.
#[test]
fn dependency_check_result_contract_is_public() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass_dylint_dependency_check_api.rs");
    cases.compile_fail("tests/ui/legacy_dylint_dependency_check_status.rs");
    cases.compile_fail("tests/ui/legacy_installer_error_match.rs");
}

/// Pin the non-exhaustive compile-time contract for release packaging errors.
#[test]
fn release_packaging_error_is_non_exhaustive() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass_release_packaging_error_wildcard_match.rs");
    cases.compile_fail("tests/ui/release_packaging_error_exhaustive_match.rs");
}

#[test]
fn public_const_api_works_in_const_context() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass_const_schema_version.rs");
    cases.pass("tests/ui/pass_const_public_api.rs");
}
