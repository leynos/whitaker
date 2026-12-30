//! Unit tests for the `executor` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

use super::*;
use crate::profile::executor_env::{CANARY_SOURCE, SCRUBBED, package_manifest};

#[test]
fn an_artefact_message_names_its_package() {
    // Cargo's `package_id` is `name version (source)`, so the parser must
    // take the first whitespace-separated field.
    let line = concat!(
        "{\"reason\":\"compiler-artifact\",",
        "\"package_id\":\"spike_control 0.0.0 (path+file:///x)\"}",
    );
    assert_eq!(
        parse_line(line),
        Some(CargoMessage::Artefact {
            package: String::from("spike_control")
        }),
        "the package name must be extracted"
    );
}

/// Render a compiler-message line whose `code` field is `code_json`.
fn diagnostic_line(code_json: &str) -> String {
    format!(
        concat!(
            "{{\"reason\":\"compiler-message\",\"message\":{{",
            "\"code\":{code_json},\"level\":\"error\"}}}}",
        ),
        code_json = code_json
    )
}

#[test]
fn a_diagnostic_carries_its_code_and_level() {
    let line = diagnostic_line("{\"code\":\"E0499\"}");
    assert_eq!(
        parse_line(&line),
        Some(CargoMessage::Diagnostic {
            code: Some(String::from("E0499")),
            level: String::from("error")
        }),
        "the code and level must be extracted"
    );
}

#[test]
fn a_codeless_diagnostic_has_no_code() {
    let line = diagnostic_line("null");
    assert_eq!(
        parse_line(&line),
        Some(CargoMessage::Diagnostic {
            code: None,
            level: String::from("error")
        }),
        "a codeless diagnostic must report no code"
    );
}

#[test]
fn a_build_finished_message_carries_success() {
    let line = "{\"reason\":\"build-finished\",\"success\":true}";
    assert_eq!(
        parse_line(line),
        Some(CargoMessage::BuildFinished { success: true }),
        "the success flag must be read"
    );
}

#[test]
fn a_non_json_line_is_skipped() {
    // A build script's human output is interleaved with the JSON stream.
    assert_eq!(
        parse_line("Compiling spike_control v0.0.0"),
        None,
        "a non-JSON line must be skipped rather than faulted"
    );
    assert_eq!(
        parse_line("{\"reason\":\"build-script-executed\"}"),
        None,
        "an unused message kind must be skipped"
    );
}

#[test]
fn the_scrub_list_covers_every_variable_the_gates_set() {
    // A gate that sets one of these and is not scrubbed would let a
    // fixture compile under a different compiler than the probe chose.
    for required in [
        "RUSTUP_TOOLCHAIN",
        "CARGO",
        "CARGO_TARGET_DIR",
        "RUSTFLAGS",
        "RUSTDOCFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "LLVM_PROFILE_FILE",
        "CARGO_INCREMENTAL",
    ] {
        assert!(
            SCRUBBED.contains(&required),
            "{required} must be scrubbed from a fixture compile"
        );
    }
}

#[test]
fn the_scrub_list_keeps_the_admission_wrapper() {
    // Compiler admission must not be bypassed, so the wrapper stays.
    assert!(
        !SCRUBBED.contains(&"RUSTC_WRAPPER"),
        "RUSTC_WRAPPER must be kept so admission is not bypassed"
    );
}

#[test]
fn the_canary_really_is_a_conditional_reborrow() {
    // The canary is the whole basis of the capability probe; a canary
    // that no longer has this shape would make the probe vacuous.
    assert!(
        CANARY_SOURCE.contains("match map.get_mut(&key)"),
        "the canary must match on a mutable borrow"
    );
    assert!(
        CANARY_SOURCE.contains("map.entry(key)"),
        "the other arm must borrow the map mutably again"
    );
}

#[test]
fn the_probe_packages_declare_their_own_workspace() {
    // Without an empty `[workspace]` table, Cargo would look upward, find
    // the spike workspace, and refuse the package as a second root.
    for name in ["spike_control", "spike_canary"] {
        let manifest = package_manifest(name);
        assert!(
            manifest.contains("[workspace]"),
            "{name} must declare its own workspace root"
        );
        assert!(
            manifest.contains("edition = \"2024\""),
            "{name} must use the fixtures' edition"
        );
    }
}
