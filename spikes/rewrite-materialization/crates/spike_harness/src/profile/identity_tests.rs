//! Toolchain identity query tests for the production `CargoExecutor`.
//!
//! Split from `executor_tests.rs` to keep both under the repository's
//! 400-line file budget; these tests exercise `compiler_commit` and its
//! scrubbed-environment contract.

use std::time::Duration;

use super::*;
use crate::profile::executor::tests::{executable_script, tree_paths};

#[cfg(unix)]
#[test]
fn the_toolchain_commit_query_does_not_need_a_sibling_rustc() {
    // A Cargo binary whose directory holds no `rustc` (an absolute wrapper or
    // shim) must still query the `rustc` on `PATH`; the same pair of programs
    // the scrubbed nested build runs. The query runs in a child test process
    // so `PATH` is set only for that child.
    if std::env::var_os(SIBLING_CHILD_MARKER).is_some() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
            .expect("the temporary path must be UTF-8");
        let toolchain = root.join("toolchain");
        std::fs::create_dir_all(&toolchain).expect("the toolchain directory must be creatable");
        executable_script(&toolchain.join("cargo"), "#!/bin/sh\nexit 0\n");
        let mut executor = CargoExecutor::new(
            toolchain.join("cargo"),
            root.join("run"),
            root.join("packages"),
        );
        let commit = executor
            .compiler_commit()
            .expect("the PATH rustc must answer");
        assert_eq!(
            commit.as_deref(),
            Some(PATH_RUSTC_COMMIT),
            "an absolute cargo path with no sibling must query the rustc on PATH"
        );
        return;
    }
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the PATH directory must be creatable");
    executable_script(
        &bin.join("rustc"),
        &format!("#!/bin/sh\nprintf 'commit-hash: {PATH_RUSTC_COMMIT}\\n'\n"),
    );
    let exe = std::env::current_exe().expect("the test executable path must resolve");
    let output = std::process::Command::new(&exe)
        .args([
            "--exact",
            "profile::executor::identity_tests::the_toolchain_commit_query_does_not_need_a_sibling_rustc",
        ])
        .env(SIBLING_CHILD_MARKER, "1")
        .env("PATH", bin.as_str())
        .output()
        .expect("the child test process must run");
    assert!(
        output.status.success(),
        "the child must pass, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("1 passed"),
        "the child must run one passing test, stdout: {stdout}"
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

#[test]
fn the_identity_query_program_is_the_bare_rustc_name() {
    // Cargo resolves `rustc` on `PATH` once `RUSTC` is scrubbed, so the
    // identity query must name the same program rather than a `rustc` next
    // to `cargo`. A bare name also resolves `rustc.exe` on Windows, where a
    // sibling lookup of `rustc` would miss the executable suffix.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let toolchain = root.join("toolchain");
    std::fs::create_dir_all(&toolchain).expect("the toolchain directory must be creatable");
    let executor = CargoExecutor::new(
        toolchain.join("cargo"),
        root.join("run"),
        root.join("packages"),
    );
    assert_eq!(
        executor.rustc_program,
        Utf8PathBuf::from("rustc"),
        "the default identity program must be the bare `rustc` name"
    );
}

/// The environment marker that tells the identity-query child it is the child.
#[cfg(unix)]
const IDENTITY_CHILD_MARKER: &str = "SPIKE_IDENTITY_QUERY_CHILD";

/// The environment marker for the no-sibling child test.
#[cfg(unix)]
const SIBLING_CHILD_MARKER: &str = "SPIKE_SIBLING_QUERY_CHILD";

/// The commit the fake `rustc` on `PATH` reports in the scrub regression.
#[cfg(unix)]
const PATH_RUSTC_COMMIT: &str = "2222222222222222222222222222222222222222";

/// The commit an inherited `RUSTC` reports in the scrub regression.
#[cfg(unix)]
const INHERITED_RUSTC_COMMIT: &str = "1111111111111111111111111111111111111111";

#[cfg(unix)]
#[test]
fn the_identity_query_ignores_an_inherited_rustc() {
    // The nested builds scrub `RUSTC` and resolve `rustc` on `PATH`, so the
    // identity query must do the same: an inherited `RUSTC` pointing at a
    // different compiler must not supply the reported commit. The child
    // process is this test binary re-run with a prepared `PATH` and `RUSTC`.
    if std::env::var_os(IDENTITY_CHILD_MARKER).is_some() {
        let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
        let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
            .expect("the temporary path must be UTF-8");
        let mut executor = CargoExecutor::new(
            root.join("fake-cargo"),
            root.join("run"),
            root.join("packages"),
        );
        let commit = executor
            .compiler_commit()
            .expect("the identity query must run");
        assert_eq!(
            commit.as_deref(),
            Some(PATH_RUSTC_COMMIT),
            "the identity query must resolve rustc from PATH, not the inherited RUSTC"
        );
        return;
    }
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("the PATH directory must be creatable");
    executable_script(
        &bin.join("rustc"),
        &format!("#!/bin/sh\nprintf 'commit-hash: {PATH_RUSTC_COMMIT}\\n'\n"),
    );
    let wrong = root.join("wrong-rustc");
    executable_script(
        &wrong,
        &format!("#!/bin/sh\nprintf 'commit-hash: {INHERITED_RUSTC_COMMIT}\\n'\n"),
    );
    let exe = std::env::current_exe().expect("the test executable path must resolve");
    let output = std::process::Command::new(&exe)
        .args([
            "--exact",
            "profile::executor::identity_tests::the_identity_query_ignores_an_inherited_rustc",
        ])
        .env(IDENTITY_CHILD_MARKER, "1")
        .env("PATH", bin.as_str())
        .env("RUSTC", wrong.as_str())
        .output()
        .expect("the child test process must run");
    assert!(
        output.status.success(),
        "the child must pass, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("1 passed"),
        "the child must run one passing test, stdout: {stdout}"
    );
}
