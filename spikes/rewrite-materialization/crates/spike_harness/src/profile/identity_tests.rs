//! Toolchain identity query tests for the production `CargoExecutor`.
//!
//! Split from `executor_tests.rs` to keep both under the repository's
//! 400-line file budget; these tests exercise `compiler_commit` and its
//! scrubbed-environment contract.

use std::time::Duration;

use super::*;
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

/// The environment marker that turns the test binary into the config child.
#[cfg(unix)]
const CONFIG_CHILD_MARKER: &str = "SPIKE_IDENTITY_CONFIG_CHILD";

/// The working directory the config child uses, passed by its parent test.
#[cfg(unix)]
const CONFIG_WORKDIR: &str = "SPIKE_IDENTITY_CONFIG_WORKDIR";

/// Return `name` found as a file on `PATH`, for a test needing real Cargo.
#[cfg(unix)]
fn find_on_path(name: &str) -> Option<Utf8PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter_map(|directory| Utf8PathBuf::from_path_buf(directory.join(name)).ok())
        .find(|candidate| candidate.as_std_path().is_file())
}

#[cfg(unix)]
#[test]
fn the_nested_build_pins_cargo_build_rustc_to_path_rustc() {
    // The nested build must force `CARGO_BUILD_RUSTC=rustc` after scrubbing,
    // so a `build.rustc` setting in configuration cannot pick another compiler
    // than the `rustc` the identity query runs.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let cargo = root.join("fake-cargo");
    let env_path = root.join("env.txt");
    executable_script(
        &cargo,
        &format!(
            concat!(
                "#!/bin/sh\n",
                "printf 'CARGO_BUILD_RUSTC=%s\\nRUSTC=%s\\n' ",
                "\"${{CARGO_BUILD_RUSTC-unset}}\" \"${{RUSTC-unset}}\" > '{}'\n",
                "printf '{{\"reason\":\"build-finished\",\"success\":true}}\\n'\n",
            ),
            env_path
        ),
    );
    let packages = root.join("packages");
    std::fs::create_dir_all(packages.join("probe")).expect("the probe directory must be creatable");
    let mut executor = CargoExecutor::new(cargo, root.join("run"), packages)
        .with_environment_names(vec![
            String::from("CARGO_BUILD_RUSTC"),
            String::from("RUSTC"),
        ]);
    let _report = executor
        .compile("probe", &[])
        .expect("the fake cargo must run");
    let recorded = std::fs::read_to_string(&env_path).expect("the fake cargo must record its env");
    assert!(
        recorded.contains("CARGO_BUILD_RUSTC=rustc"),
        "the nested build must pin CARGO_BUILD_RUSTC to rustc, got: {recorded}"
    );
    assert!(
        recorded.contains("RUSTC=unset"),
        "the nested build must scrub RUSTC, got: {recorded}"
    );
}

#[cfg(unix)]
#[test]
fn the_nested_build_ignores_a_build_rustc_config() {
    // A `build.rustc` setting in `.cargo/config.toml` selecting another
    // compiler must not override the compiler the identity query reports. The
    // child test runs in a directory holding that configuration, with a
    // different fake `rustc` on `PATH`; the pin makes Cargo pick the `PATH`
    // compiler and the configured one is never executed.
    if std::env::var_os(CONFIG_CHILD_MARKER).is_some() {
        return run_config_child();
    }
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let workdir = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let bin = workdir.join("bin");
    std::fs::create_dir_all(&bin).expect("the PATH directory must be creatable");
    executable_script(
        &bin.join("rustc"),
        &format!(
            "#!/bin/sh\nprintf 'path-rustc %s\\n' \"$*\" >> '{}'\nexit 1\n",
            workdir.join("path.log")
        ),
    );
    let config_fake = workdir.join("config-rustc");
    executable_script(
        &config_fake,
        &format!(
            "#!/bin/sh\nprintf 'config-rustc %s\\n' \"$*\" >> '{}'\nexit 1\n",
            workdir.join("config.log")
        ),
    );
    write_cargo_config(&workdir, &config_fake);
    let cargo_home = workdir.join("cargo-home");
    std::fs::create_dir_all(&cargo_home).expect("the cargo home must be creatable");
    let search_path = path_with_first(&bin);
    let exe = std::env::current_exe().expect("the test executable path must resolve");
    let output = std::process::Command::new(&exe)
        .args([
            "--exact",
            "profile::executor::identity_tests::the_nested_build_ignores_a_build_rustc_config",
        ])
        .current_dir(workdir.as_std_path())
        .env(CONFIG_CHILD_MARKER, "1")
        .env(CONFIG_WORKDIR, workdir.as_str())
        .env("PATH", search_path)
        .env("CARGO_HOME", cargo_home.as_str())
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC")
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .expect("the child test process must run");
    assert_child_passed(&output);
}

/// Run the config regression as the child process and assert the pin held.
#[cfg(unix)]
fn run_config_child() {
    let workdir = Utf8PathBuf::from(
        std::env::var(CONFIG_WORKDIR).expect("the parent must name the working directory"),
    );
    let cargo = find_on_path("cargo").expect("cargo must be on PATH");
    let packages = workdir.join("packages");
    let probe = packages.join("probe");
    std::fs::create_dir_all(probe.join("src")).expect("the probe must be creatable");
    std::fs::write(
        probe.join("Cargo.toml"),
        concat!(
            "[package]\nname = \"probe\"\nversion = \"0.0.0\"\n",
            "edition = \"2021\"\n[workspace]\n",
        ),
    )
    .expect("the manifest must be writable");
    std::fs::write(probe.join("src/lib.rs"), "pub fn probe() {}\n")
        .expect("the source must be writable");
    let mut executor = CargoExecutor::new(cargo, workdir.join("run"), packages)
        .with_compile_deadline(Duration::from_mins(1))
        .with_environment_names(vec![String::from("CARGO_BUILD_RUSTC")]);
    let _report = executor
        .compile("probe", &[])
        .expect("the compile must return a report");
    assert!(
        workdir.join("path.log").exists(),
        "Cargo must run the rustc on PATH"
    );
    assert!(
        !workdir.join("config.log").exists(),
        "Cargo must not run the build.rustc configured compiler"
    );
}

/// Write a `.cargo/config.toml` naming `rustc_program` as `build.rustc`.
#[cfg(unix)]
fn write_cargo_config(workdir: &Utf8Path, rustc_program: &Utf8Path) {
    std::fs::create_dir_all(workdir.join(".cargo"))
        .expect("the config directory must be creatable");
    std::fs::write(
        workdir.join(".cargo/config.toml"),
        format!("[build]\nrustc = \"{}\"\n", rustc_program.as_str()),
    )
    .expect("the cargo config must be writable");
}

/// Return a `PATH` value with `first` ahead of the inherited entries.
#[cfg(unix)]
fn path_with_first(first: &Utf8Path) -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut entries = vec![first.as_std_path().as_os_str().to_owned()];
    entries.extend(std::env::split_paths(&inherited).map(std::ffi::OsString::from));
    std::env::join_paths(entries).expect("the PATH must join")
}

/// Assert the re-run child test passed and ran exactly one test.
#[cfg(unix)]
fn assert_child_passed(output: &std::process::Output) {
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
