//! Nested-build compiler tests for the production `CargoExecutor`.
//!
//! Split from `identity_tests.rs` to keep both under the repository's
//! 400-line file budget; these tests exercise `run_cargo`, its compiler pin,
//! and the environment a nested build sees.

use std::time::Duration;

use super::*;
use crate::profile::executor::tests::executable_script;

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
    // The nested build must force `CARGO_BUILD_RUSTC` to the compiler the
    // identity query reports, so configuration or a proxy cannot pick another
    // one.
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
        "the nested build must pin CARGO_BUILD_RUSTC to the resolved compiler, got: {recorded}"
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
    // different fake `rustc` on `PATH`; the resolved compiler is passed
    // explicitly and the configured one is never executed.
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
            "profile::executor::nested_build_tests::the_nested_build_ignores_a_build_rustc_config",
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
    let resolved = crate::profile::resolve_rustc(std::env::var_os("PATH").as_deref());
    let mut executor = CargoExecutor::new(cargo, workdir.join("run"), packages)
        .with_compile_deadline(Duration::from_mins(1))
        .with_rustc_program(&resolved)
        .with_environment_names(vec![String::from("CARGO_BUILD_RUSTC")]);
    let _report = executor
        .compile("probe", &[])
        .expect("the compile must return a report");
    assert!(
        workdir.join("path.log").exists(),
        "Cargo must run the resolved rustc on PATH"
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

/// The environment marker that turns the test binary into the proxy child.
#[cfg(unix)]
const PROXY_CHILD_MARKER: &str = "SPIKE_NESTED_PROXY_CHILD";

/// The working directory the proxy child uses, passed by its parent test.
#[cfg(unix)]
const PROXY_WORKDIR: &str = "SPIKE_NESTED_PROXY_WORKDIR";

/// The commit the probe `rustc` earlier on `PATH` reports.
#[cfg(unix)]
const PROXY_PATH_RUSTC_COMMIT: &str = "3333333333333333333333333333333333333333";

/// The commit the `CARGO_HOME/bin` `rustc` reports.
#[cfg(unix)]
const PROXY_HOME_RUSTC_COMMIT: &str = "4444444444444444444444444444444444444444";

/// Write a fake `rustc` that logs each invocation and answers `-vV`.
#[cfg(unix)]
fn fake_rustc(path: &Utf8Path, commit: &str, log: &Utf8Path) {
    executable_script(
        path,
        &format!(
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \"$*\" >> '{log}'\n",
                "case \"$*\" in\n",
                "  *-vV*)\n",
                "    printf 'rustc 1.98.0-nightly (0000000 2026-05-28)\\n",
                "binary: rustc\\ncommit-hash: {commit}\\n",
                "commit-date: 2026-05-28\\nhost: x86_64-unknown-linux-gnu\\n",
                "release: 1.98.0-nightly\\nLLVM version: 22.1.6\\n'\n",
                "    exit 0 ;;\n",
                "esac\n",
                "exit 1\n",
            ),
            log = log,
            commit = commit
        ),
    );
}

#[cfg(unix)]
#[test]
fn the_identity_and_build_use_the_same_compiler_behind_a_cargo_proxy() {
    // A Cargo proxy that prepends `CARGO_HOME/bin` can otherwise select a
    // different `rustc` for the build than the one the identity query
    // reported. The production executor resolves `rustc` on the inherited
    // `PATH` and passes the same absolute path to the query and to
    // `CARGO_BUILD_RUSTC`, so the build runs that compiler and never the
    // `CARGO_HOME/bin` one.
    if std::env::var_os(PROXY_CHILD_MARKER).is_some() {
        return run_proxy_child();
    }
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let workdir = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let early = workdir.join("early");
    let home_bin = workdir.join("cargo-home/bin");
    std::fs::create_dir_all(&early).expect("the early directory must be creatable");
    std::fs::create_dir_all(&home_bin).expect("the cargo home bin must be creatable");
    fake_rustc(
        &early.join("rustc"),
        PROXY_PATH_RUSTC_COMMIT,
        &workdir.join("early.log"),
    );
    fake_rustc(
        &home_bin.join("rustc"),
        PROXY_HOME_RUSTC_COMMIT,
        &workdir.join("home.log"),
    );
    let real_cargo = find_on_path("cargo").expect("cargo must be on PATH");
    let proxy = workdir.join("proxy-cargo");
    executable_script(
        &proxy,
        &format!(
            "#!/bin/sh\nPATH=\"$CARGO_HOME/bin:$PATH\"; export PATH\nexec '{}' \"$@\"\n",
            real_cargo.as_str()
        ),
    );
    let exe = std::env::current_exe().expect("the test executable path must resolve");
    let output = std::process::Command::new(&exe)
        .args([
            "--exact",
            "profile::executor::nested_build_tests::the_identity_and_build_use_the_same_compiler_behind_a_cargo_proxy",
        ])
        .current_dir(workdir.as_std_path())
        .env(PROXY_CHILD_MARKER, "1")
        .env(PROXY_WORKDIR, workdir.as_str())
        .env("PATH", path_with_first(&early))
        .env("CARGO_HOME", workdir.join("cargo-home").as_str())
        .env_remove("RUSTC_WRAPPER")
        .env_remove("RUSTC")
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .expect("the child test process must run");
    assert_child_passed(&output);
}

/// Run the proxy regression as the child process and assert the binding.
#[cfg(unix)]
fn run_proxy_child() {
    let workdir = Utf8PathBuf::from(
        std::env::var(PROXY_WORKDIR).expect("the parent must name the working directory"),
    );
    let path = std::env::var_os("PATH");
    let resolved = crate::profile::resolve_rustc(path.as_deref());
    let mut executor = CargoExecutor::new(
        workdir.join("proxy-cargo"),
        workdir.join("run"),
        workdir.join("packages"),
    )
    .with_compile_deadline(Duration::from_mins(1))
    .with_rustc_program(&resolved);
    let commit = executor
        .compiler_commit()
        .expect("the identity query must run");
    assert_eq!(
        commit.as_deref(),
        Some(PROXY_PATH_RUSTC_COMMIT),
        "the identity query must report the compiler earlier on PATH"
    );
    executor
        .write_probe_packages()
        .expect("the probe packages must be writable");
    let _report = executor
        .compile(crate::profile::CONTROL_PACKAGE, &[])
        .expect("the compile must return a report");
    let early_log =
        std::fs::read_to_string(workdir.join("early.log")).expect("the early compiler must log");
    assert!(
        early_log.contains("crate-name"),
        "the build must run the resolved compiler earlier on PATH, got: {early_log}"
    );
    assert!(
        !workdir.join("home.log").exists(),
        "the build must never run the CARGO_HOME/bin compiler the proxy put first"
    );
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
