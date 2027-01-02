//! Nested-build compiler tests for the production `CargoExecutor`.
//!
//! Split from `identity_tests.rs` to keep both under the repository's
//! 400-line file budget; these tests exercise `run_cargo`, its compiler pin,
//! and the environment a nested build sees.

#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use super::*;
#[cfg(unix)]
use crate::profile::executor::proxy_tests::{assert_child_passed, find_on_path, path_with_first};
#[cfg(unix)]
use crate::profile::executor::tests::executable_script;

/// The environment marker that turns the test binary into the config child.
#[cfg(unix)]
const CONFIG_CHILD_MARKER: &str = "SPIKE_IDENTITY_CONFIG_CHILD";

/// The working directory the config child uses, passed by its parent test.
#[cfg(unix)]
const CONFIG_WORKDIR: &str = "SPIKE_IDENTITY_CONFIG_WORKDIR";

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
    let resolved = crate::profile::resolve_rustc(std::env::var_os("PATH").as_deref(), &workdir)
        .expect("an absolute rustc must resolve on PATH");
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

/// Write a fake `cargo` answering the profile probe's compiles.
#[cfg(unix)]
fn write_probe_fake_cargo(path: &Utf8Path) {
    executable_script(
        path,
        concat!(
            "#!/bin/sh\n",
            "manifest=''\n",
            "prev=''\n",
            "for arg in \"$@\"; do\n",
            "  if [ \"$prev\" = '--manifest-path' ]; then manifest=\"$arg\"; fi\n",
            "  prev=\"$arg\"\n",
            "done\n",
            "case \"$manifest\" in\n",
            "  *spike_canary*)\n",
            "    case \"$CARGO_ENCODED_RUSTFLAGS\" in\n",
            "      *-Zpolonius=next*)\n",
            "        printf '{\"reason\":\"build-finished\",\"success\":true}\\n'\n",
            "        exit 0 ;;\n",
            "      *)\n",
            "        printf '{\"reason\":\"compiler-message\",\"message\":",
            "{\"code\":{\"code\":\"E0499\"},\"level\":\"error\"}}\\n'\n",
            "        printf '{\"reason\":\"build-finished\",\"success\":false}\\n'\n",
            "        exit 101 ;;\n",
            "    esac ;;\n",
            "  *)\n",
            "    printf '{\"reason\":\"build-finished\",\"success\":true}\\n'\n",
            "    exit 0 ;;\n",
            "esac\n",
            "exit 1\n",
        ),
    );
}

/// Return the sorted names under `root/targets`.
#[cfg(unix)]
fn target_directory_names(root: &Utf8Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("targets"))
        .expect("the target root must exist after the probe compiles")
        .map(|entry| {
            entry
                .expect("the target entry must be readable")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
#[test]
fn the_prepared_probe_compiles_into_fresh_target_dirs() {
    use crate::profile::{ProbeResult, probe_with_expected};
    // `probe_with_expected` is not read-only: after `prepare_probe` writes the
    // packages, its compiles make the production executor create fresh target
    // directories under the run root. This asserts both trees: the package
    // tree appears at the prepare step, and the target tree appears only when
    // the probe compiles.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8PathBuf::from_path_buf(directory.path().to_path_buf())
        .expect("the temporary path must be UTF-8");
    let cargo = root.join("fake-cargo");
    write_probe_fake_cargo(&cargo);
    let rustc = root.join("fake-rustc");
    executable_script(
        &rustc,
        "#!/bin/sh\nprintf 'commit-hash: 57d06900fd7d9ee06d3a7f323bb77f17ab3cfaf8\\n'\n",
    );
    let packages = root.join("packages");
    let run_root = root.join("run");
    std::fs::create_dir_all(&run_root).expect("the run root must be creatable");
    let mut executor = CargoExecutor::new(cargo, &run_root, &packages).with_rustc_program(&rustc);
    assert!(
        !packages.exists() && !run_root.join("targets").exists(),
        "no package or target directory may exist before the probe"
    );
    executor
        .prepare_probe()
        .expect("the probe packages must be written");
    assert!(
        packages.join("spike_control/Cargo.toml").is_file()
            && packages.join("spike_canary/src/lib.rs").is_file(),
        "prepare_probe must write both probe packages"
    );
    assert!(
        !run_root.join("targets").exists(),
        "prepare_probe must not create target directories"
    );
    let probe = probe_with_expected(
        &mut executor,
        &[(String::from("own001"), String::from("57d06900f"))],
    )
    .expect("the prepared probe must run");
    assert!(
        matches!(probe.result, ProbeResult::Available { .. }),
        "the fake compiler must make both profiles available, got {probe:?}"
    );
    let created = target_directory_names(&run_root);
    assert_eq!(
        created.len(),
        4,
        "the probe must create one fresh target directory per package and flag set, got \
         {created:?}"
    );
    assert!(
        created
            .iter()
            .any(|name| name.starts_with("spike_control-"))
            && created.iter().any(|name| name.starts_with("spike_canary-")),
        "the target directories must name both probe packages, got {created:?}"
    );
}
