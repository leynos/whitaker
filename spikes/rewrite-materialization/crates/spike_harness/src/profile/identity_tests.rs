//! Toolchain identity query tests for the production `CargoExecutor`.
//!
//! Split from `executor_tests.rs` to keep both under the repository's
//! 400-line file budget; these tests exercise `compiler_commit` and its
//! scrubbed-environment contract.

use super::*;
#[cfg(unix)]
use crate::profile::executor::tests::executable_script;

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

#[test]
fn the_identity_query_program_is_the_bare_rustc_name() {
    // Cargo resolves `rustc` on `PATH` once `RUSTC` is scrubbed, so the
    // default identity query program is the bare name rather than a `rustc`
    // next to `cargo`. Production overrides it with the resolved `PATH`
    // compiler; the bare name also resolves `rustc.exe` on Windows.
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

#[cfg(unix)]
#[test]
fn the_read_only_commit_check_never_compiles_or_creates_trees() {
    // `check_toolchain_commit` is the read-only identity path: it runs
    // `rustc -vV` and writes nothing, so it must succeed without
    // `prepare_probe`, never invoke Cargo, and leave the package and target
    // trees absent even for a prepared production executor.
    use crate::profile::check_toolchain_commit;
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let cargo = root.join("fake-cargo");
    let cargo_log = root.join("cargo.log");
    executable_script(
        &cargo,
        &format!(
            "#!/bin/sh\nprintf 'cargo ran\\n' >> '{}'\nexit 1\n",
            cargo_log.as_str()
        ),
    );
    let rustc = root.join("fake-rustc");
    executable_script(
        &rustc,
        &format!("#!/bin/sh\nprintf 'commit-hash: {PATH_RUSTC_COMMIT}\\n'\n"),
    );
    let packages = root.join("packages");
    let run_root = root.join("run");
    std::fs::create_dir_all(&run_root).expect("the run root must be creatable");
    let mut executor = CargoExecutor::new(&cargo, &run_root, &packages).with_rustc_program(&rustc);
    let verified = check_toolchain_commit(
        &mut executor,
        &[(String::from("own001"), String::from(PATH_RUSTC_COMMIT))],
    )
    .expect("the commit check must run without prepare_probe")
    .expect("the fake compiler must report a commit");
    assert_eq!(
        (verified.found.as_str(), verified.mismatch),
        (PATH_RUSTC_COMMIT, None),
        "a matching commit must be reported with no mismatch"
    );
    assert!(
        !cargo_log.exists(),
        "the read-only commit check must never invoke Cargo"
    );
    assert!(
        !packages.exists() && !run_root.join("targets").exists(),
        "the read-only commit check must not create package or target trees"
    );
}

#[cfg(unix)]
#[test]
fn a_commit_check_names_the_first_mismatched_fixture() {
    use crate::profile::check_toolchain_commit;
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let rustc = root.join("fake-rustc");
    executable_script(
        &rustc,
        &format!("#!/bin/sh\nprintf 'commit-hash: {PATH_RUSTC_COMMIT}\\n'\n"),
    );
    let mut executor = CargoExecutor::new(
        root.join("fake-cargo"),
        root.join("run"),
        root.join("packages"),
    )
    .with_rustc_program(&rustc);
    let verified = check_toolchain_commit(
        &mut executor,
        &[
            (
                String::from("own001"),
                String::from("2222222222222222222222222222222222222222"),
            ),
            (String::from("bor001"), String::from("deadbeef0")),
        ],
    )
    .expect("the commit check must run")
    .expect("the fake compiler must report a commit");
    let mismatch = verified
        .mismatch
        .expect("a disagreeing fixture must mismatch");
    assert!(
        mismatch.contains("bor001") && mismatch.contains("deadbeef0"),
        "the mismatch must name the first disagreeing fixture and commit, got: {mismatch}"
    );
}
