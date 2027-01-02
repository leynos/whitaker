//! Unit tests for the `executor` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

#[cfg(unix)]
use std::time::Duration;

use spike_contract::{SourceMap, WorkspaceRelativePath};

use super::*;
use crate::profile::{
    CargoMessage,
    executor_env::{CANARY_SOURCE, SCRUBBED, package_manifest, parse_line},
};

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

#[cfg(unix)]
pub(super) fn executable_script(path: &Utf8Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, body).expect("the fake cargo script must be writable");
    let mut permissions = std::fs::metadata(path)
        .expect("the fake cargo script must be readable")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).expect("the fake cargo script must be executable");
}

#[cfg(unix)]
#[test]
fn a_stalled_compile_becomes_an_inconclusive_deadline_outcome() {
    use crate::profile::{CompileOutcome, classify};
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let cargo = root.join("fake-cargo");
    executable_script(&cargo, "#!/bin/sh\nsleep 5\n");
    let packages = root.join("packages");
    std::fs::create_dir_all(packages.join("probe"))
        .expect("the package directory must be creatable");
    let mut executor = CargoExecutor::new(cargo, root.join("run"), packages)
        .with_compile_deadline(Duration::from_millis(50));
    let report = executor
        .compile("probe", &[])
        .expect("a bounded compile must return a report");
    assert_eq!(
        report.exit_code, None,
        "a stalled compile must have no exit code"
    );
    let outcome = classify("probe", &report);
    assert!(
        matches!(outcome, CompileOutcome::Inconclusive { ref cause } if cause.contains("deadline")),
        "a stalled compile must be an inconclusive deadline, got {outcome:?}"
    );
}

/// Return every path under `root`, relative and sorted, for a write check.
#[cfg(unix)]
pub(super) fn tree_paths(root: &Utf8Path) -> Vec<String> {
    fn walk(base: &Utf8Path, dir: &Utf8Path, out: &mut Vec<String>) {
        let mut entries: Vec<String> = std::fs::read_dir(dir)
            .expect("the tree must be listable")
            .map(|entry| {
                entry
                    .expect("the entry must be readable")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        entries.sort();
        for name in entries {
            let path = dir.join(&name);
            out.push(
                path.strip_prefix(base)
                    .expect("the path must be under the root")
                    .to_string(),
            );
            if std::fs::metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                walk(base, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn identical_sources_under_two_package_names_are_not_cached_together() {
    let mut sources = SourceMap::new();
    sources.insert(
        WorkspaceRelativePath::new("Cargo.toml").expect("a valid path"),
        String::from("[package]\nname = \"first\"\n"),
    );
    sources.insert(
        WorkspaceRelativePath::new("src/lib.rs").expect("a valid path"),
        String::from("pub fn name() -> &'static str { env!(\"CARGO_PKG_NAME\") }\n"),
    );
    let flags: Vec<String> = Vec::new();
    let first = cache_key("first-package", &sources, &flags);
    let second = cache_key("second-package", &sources, &flags);
    assert_ne!(
        first, second,
        "the package identity must be part of the compiler cache key"
    );
}

#[cfg(unix)]
#[test]
fn identical_sources_under_two_package_names_compile_separately() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let cargo = root.join("fake-cargo");
    // The fake reports an error only when the package directory name is
    // `second-package`, as a source using `env!("CARGO_PKG_NAME")` would.
    let body = concat!(
        "#!/bin/sh\n",
        "for arg in \"$@\"; do case \"$arg\" in *second-package*) \n",
        "  printf '{\"reason\":\"compiler-message\",\"message\":{\"code\":{\"code\":\"E0425\"},\"\
         level\":\"error\"}}\\n'\n",
        "  printf '{\"reason\":\"build-finished\",\"success\":false}\\n'; exit 1;; esac; done\n",
        "printf '{\"reason\":\"build-finished\",\"success\":true}\\n'\n",
    );
    executable_script(&cargo, body);
    let packages = root.join("packages");
    let mut executor = CargoExecutor::new(cargo, root.join("run"), packages);
    let mut sources = SourceMap::new();
    sources.insert(
        WorkspaceRelativePath::new("Cargo.toml").expect("a valid path"),
        String::from("[package]\nname = \"first-package\"\n"),
    );
    let first = executor
        .compile_sources("first-package", &sources, &[])
        .expect("the first compile must run");
    let second = executor
        .compile_sources("second-package", &sources, &[])
        .expect("the second compile must run");
    assert_eq!(first.exit_code, Some(0), "the first package compiles");
    assert_eq!(
        second.exit_code,
        Some(1),
        "the second package must not reuse the first package's cached report"
    );
}

#[cfg(unix)]
#[test]
fn the_real_rustc_identity_query_writes_nothing() {
    // Run the real `rustc` binary the way the production executor does and
    // confirm the packages root and a fresh target directory are untouched.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let packages = root.join("packages");
    let run_root = root.join("run");
    std::fs::create_dir_all(&run_root).expect("the run root must be creatable");
    let mut executor = CargoExecutor::new(root.join("fake-cargo"), &run_root, &packages)
        .with_compile_deadline(Duration::from_mins(1));
    let commit = executor
        .compiler_commit()
        .expect("the real compiler identity check must run");
    assert!(
        commit.as_deref().is_some_and(|hash| hash.len() == 40),
        "the real rustc must report a 40-character commit hash, got {commit:?}"
    );
    assert!(
        !packages.exists() && !run_root.join("targets").exists(),
        "the identity query must not create package or target directories"
    );
}

#[cfg(unix)]
#[test]
fn a_failed_identity_query_is_rejected() {
    // A compiler that prints a matching commit and then exits unsuccessfully
    // must not supply the accepted identity.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let rustc = root.join("failing-rustc");
    executable_script(
        &rustc,
        concat!(
            "#!/bin/sh\n",
            "printf 'commit-hash: abcdef0123456789abcdef0123456789abcdef01\\n'\n",
            "exit 3\n",
        ),
    );
    let mut executor = CargoExecutor::new(
        root.join("fake-cargo"),
        root.join("run"),
        root.join("packages"),
    )
    .with_rustc_program(&rustc);
    let failure = executor
        .compiler_commit()
        .expect_err("a non-zero identity query must not supply a commit");
    assert!(
        failure.to_string().contains("exited with"),
        "the failure must name the unsuccessful exit, got: {failure}"
    );
}

#[cfg(unix)]
#[test]
fn the_toolchain_commit_query_writes_nothing() {
    // The commit query runs `rustc -vV` directly and must write nothing: no
    // file is created in the packages or run root, and the fake rustc records
    // that only the `-vV` query was asked for.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let rustc = root.join("fake-rustc");
    let args_path = root.join("args.txt");
    executable_script(
        &rustc,
        &format!(
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \"$@\" > '{}'\n",
                "printf 'commit-hash: abcdef0123456789abcdef0123456789abcdef01\\n'\n",
            ),
            args_path
        ),
    );
    let packages = root.join("packages");
    let run_root = root.join("run");
    std::fs::create_dir_all(&run_root).expect("the run root must be creatable");
    let mut executor = CargoExecutor::new(root.join("fake-cargo"), &run_root, &packages)
        .with_rustc_program(&rustc);
    // Exclude the fake compiler's own argument log from the tree comparison.
    let before: Vec<String> = tree_paths(&root)
        .into_iter()
        .filter(|path| path != "args.txt")
        .collect();
    let commit = executor
        .compiler_commit()
        .expect("the compiler identity check must run");
    assert_eq!(
        commit,
        Some(String::from("abcdef0123456789abcdef0123456789abcdef01")),
        "the commit hash must come from the compiler binary"
    );
    let after: Vec<String> = tree_paths(&root)
        .into_iter()
        .filter(|path| path != "args.txt")
        .collect();
    assert_eq!(
        after, before,
        "the commit query must write no file in the packages or run root"
    );
    let args = std::fs::read_to_string(&args_path).expect("the fake rustc must record its args");
    assert_eq!(
        args.trim(),
        "-vV",
        "the identity query must ask the compiler only for -vV, got: {args}"
    );
}
