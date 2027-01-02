//! Compiler-identity proxy and PATH-resolution regressions.
//!
//! Split from `nested_build_tests.rs` to keep every test file under the
//! repository's 400-line budget; these tests exercise `resolve_rustc` and the
//! shared compiler program through a prepending Cargo proxy.

#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use super::*;
#[cfg(unix)]
use crate::profile::executor::tests::executable_script;

/// Return `name` found as a file on `PATH`, for a test needing real Cargo.
#[cfg(unix)]
pub(super) fn find_on_path(name: &str) -> Option<Utf8PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter_map(|directory| Utf8PathBuf::from_path_buf(directory.join(name)).ok())
        .find(|candidate| candidate.as_std_path().is_file())
}

/// Return a `PATH` value with `first` ahead of the inherited entries.
#[cfg(unix)]
pub(super) fn path_with_first(first: &Utf8Path) -> std::ffi::OsString {
    prepend_to_path(vec![first.as_std_path().as_os_str().to_owned()])
}

/// Return a `PATH` value whose first component is empty, meaning the current
/// directory on Unix, ahead of the inherited entries.
#[cfg(unix)]
fn path_with_empty_first() -> std::ffi::OsString {
    prepend_to_path(vec![std::ffi::OsString::from("")])
}

/// Join `entries` ahead of the inherited `PATH` entries.
#[cfg(unix)]
fn prepend_to_path(entries: Vec<std::ffi::OsString>) -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut all = entries;
    all.extend(std::env::split_paths(&inherited).map(std::ffi::OsString::from));
    std::env::join_paths(all).expect("the PATH must join")
}

/// The working directory the proxy child uses, passed by its parent test.
#[cfg(unix)]
const PROXY_WORKDIR: &str = "SPIKE_NESTED_PROXY_WORKDIR";

/// The commit a `rustc` in a directory named on `PATH` reports.
#[cfg(unix)]
const PROXY_PATH_RUSTC_COMMIT: &str = "3333333333333333333333333333333333333333";

/// The commit the `CARGO_HOME/bin` `rustc` reports.
#[cfg(unix)]
const PROXY_HOME_RUSTC_COMMIT: &str = "4444444444444444444444444444444444444444";

/// The commit the working-directory `rustc` reports.
#[cfg(unix)]
const PROXY_CWD_RUSTC_COMMIT: &str = "5555555555555555555555555555555555555555";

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

/// The `PATH` shape a proxy regression starts from.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum PathShape {
    /// A directory named on `PATH` ahead of the inherited entries holds the
    /// winning compiler.
    DirectoryFirst,
    /// The working directory, reached by an empty first `PATH` component,
    /// holds the winning compiler.
    EmptyFirstComponent,
}

#[cfg(unix)]
impl PathShape {
    /// The environment marker that turns the test binary into the child.
    const fn child_marker(self) -> &'static str {
        match self {
            Self::DirectoryFirst => "SPIKE_NESTED_PROXY_CHILD",
            Self::EmptyFirstComponent => "SPIKE_NESTED_EMPTY_PATH_CHILD",
        }
    }

    /// The exact test name the child re-runs.
    const fn child_test(self) -> &'static str {
        match self {
            Self::DirectoryFirst => {
                "profile::executor::proxy_tests::\
                 the_identity_and_build_use_the_same_compiler_behind_a_cargo_proxy"
            }
            Self::EmptyFirstComponent => {
                "profile::executor::proxy_tests::\
                 the_identity_and_build_use_the_same_compiler_with_an_empty_path_component"
            }
        }
    }

    /// The `PATH` value the child inherits.
    fn search_path(self, early: &Utf8Path) -> std::ffi::OsString {
        match self {
            Self::DirectoryFirst => path_with_first(early),
            Self::EmptyFirstComponent => path_with_empty_first(),
        }
    }

    /// The commit the winning compiler reports.
    const fn winning_commit(self) -> &'static str {
        match self {
            Self::DirectoryFirst => PROXY_PATH_RUSTC_COMMIT,
            Self::EmptyFirstComponent => PROXY_CWD_RUSTC_COMMIT,
        }
    }

    /// The log the winning compiler must write.
    const fn winning_log(self) -> &'static str {
        match self {
            Self::DirectoryFirst => "early.log",
            Self::EmptyFirstComponent => "cwd.log",
        }
    }

    /// The logs that must stay absent because those compilers must not run.
    const fn absent_logs(self) -> &'static [&'static str] {
        match self {
            Self::DirectoryFirst => &["home.log"],
            Self::EmptyFirstComponent => &["home.log", "early.log"],
        }
    }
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
    run_proxy_case(PathShape::DirectoryFirst);
}

#[cfg(unix)]
#[test]
fn the_identity_and_build_use_the_same_compiler_with_an_empty_path_component() {
    // On Unix an empty PATH component means the current directory. A resolver
    // that returned the bare `rustc` name for such an entry would let a Cargo
    // proxy's `CARGO_HOME/bin` prepend select a different compiler for the
    // build. The resolver resolves the empty component against the working
    // directory, so the identity query and the build both run that absolute
    // path, and the proxy's compiler and the later PATH entry never run.
    run_proxy_case(PathShape::EmptyFirstComponent);
}

/// Set up the fake compilers and proxy, then run the child regression.
#[cfg(unix)]
fn run_proxy_case(shape: PathShape) {
    if std::env::var_os(shape.child_marker()).is_some() {
        run_proxy_child(shape);
        return;
    }
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let workdir = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let early = workdir.join("early");
    let home_bin = workdir.join("cargo-home/bin");
    std::fs::create_dir_all(&early).expect("the early directory must be creatable");
    std::fs::create_dir_all(&home_bin).expect("the cargo home bin must be creatable");
    fake_rustc(
        &workdir.join("rustc"),
        PROXY_CWD_RUSTC_COMMIT,
        &workdir.join("cwd.log"),
    );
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
        .args(["--exact", shape.child_test()])
        .current_dir(workdir.as_std_path())
        .env(shape.child_marker(), "1")
        .env(PROXY_WORKDIR, workdir.as_str())
        .env("PATH", shape.search_path(&early))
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
fn run_proxy_child(shape: PathShape) {
    let workdir = Utf8PathBuf::from(
        std::env::var(PROXY_WORKDIR).expect("the parent must name the working directory"),
    );
    let path = std::env::var_os("PATH");
    let resolved = crate::profile::resolve_rustc(path.as_deref(), &workdir)
        .expect("the search path must resolve to an absolute compiler");
    assert!(
        resolved.is_absolute(),
        "the resolved compiler must be absolute, got {resolved}"
    );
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
        Some(shape.winning_commit()),
        "the identity query must report the winning compiler"
    );
    executor
        .write_probe_packages()
        .expect("the probe packages must be writable");
    let _report = executor
        .compile(crate::profile::CONTROL_PACKAGE, &[])
        .expect("the compile must return a report");
    let winning_log = std::fs::read_to_string(workdir.join(shape.winning_log()))
        .expect("the winning compiler must log its invocation");
    assert!(
        winning_log.contains("crate-name"),
        "the build must run the winning compiler, got: {winning_log}"
    );
    for log in shape.absent_logs() {
        assert!(
            !workdir.join(log).exists(),
            "the build must never run the compiler that logs to {log}"
        );
    }
}

/// Assert the re-run child test passed and ran exactly one test.
#[cfg(unix)]
pub(super) fn assert_child_passed(output: &std::process::Output) {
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
