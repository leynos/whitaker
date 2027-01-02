//! Runs lint UI fixtures under each supported locale.
//!
//! One further test compiles an example as a test harness, to check literals
//! under the real `rstest`, `tokio` and `proptest` macros.

use std::io::{self, Write};

use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs::OpenOptions, fs_utf8::Dir};
use serial_test::serial;
use whitaker_common::test_support::run_in_child;
use whitaker_lint_core::testing::ui::child_test_path;

/// Run the canonical fixtures with no locale override.
#[test]
#[serial]
fn ui() {
    run_in_locale_child("ui", None, || {
        // Only the `ui/` fixture reads the generated file, so only this test
        // needs it. The other three locale runs would otherwise create and
        // delete the same path for no reason.
        let _generated_source = GeneratedSource::create()
            .expect("generated-source UI input should be prepared in the target directory");
        run_ui_directory("ui");
    });
}

/// Check literals inside functions that real attribute macros rebuild.
///
/// The fixtures under `ui/` cannot name `rstest`, `tokio` or `proptest`, so an
/// example target supplies them. `dylint_testing` copies an example into the
/// temporary directory before compiling it, and the lint reports nothing
/// outside the workspace, so the child's temporary directory is an ignored one
/// inside the crate.
#[test]
#[serial]
fn ui_attribute_macros() {
    let test_path = child_test_path(module_path!(), "ui_attribute_macros");
    let temporary = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".ui-tmp");
    Dir::create_ambient_dir_all(temporary.join("no-fixtures"), ambient_authority())
        .expect("the example's temporary directory should be created");
    // Dylint builds a missing driver as a package in the temporary directory,
    // and Cargo refuses a package inside this workspace. Running no fixtures
    // here builds the driver first, so the child finds it.
    run_ui_directory(".ui-tmp/no-fixtures");
    let outcome = run_in_child(
        &test_path,
        &[
            // `TMPDIR` steers the temporary directory on Unix, `TMP` and
            // `TEMP` on Windows.
            ("TMPDIR", Some(temporary.as_str())),
            ("TMP", Some(temporary.as_str())),
            ("TEMP", Some(temporary.as_str())),
            ("DYLINT_LOCALE", Some("en-GB")),
        ],
        run_attribute_macro_example,
    );
    if let Err(error) = outcome {
        panic!("the attribute-macro child test should pass: {error}");
    }
}

/// Compile the example as a test harness and compare its diagnostics.
fn run_attribute_macro_example() {
    let result = whitaker_lint_core::testing::ui::run_with_runner(
        env!("CARGO_PKG_NAME"),
        "examples",
        |crate_name, _| {
            let mut test =
                dylint_testing::ui::Test::example(crate_name, "attribute_macro_literals");
            // An explicit table keeps the repository's `dylint.toml`, which
            // excludes this example from `make lint`, out of the run.
            test.dylint_toml("[string_continuation_style]\napplicability = \"manual\"\n");
            test.rustc_flags(["--test", "-Wstring-continuation-style"]);
            test.run();
            Ok(())
        },
    );
    if let Err(error) = result {
        panic!("the attribute-macro example should match its diagnostics: {error}");
    }
}

/// Run the Welsh fixtures under `cy`.
#[test]
#[serial]
fn ui_cy() { run_with_locale("ui_cy", "ui-cy", Some("cy")); }

/// Run the Gaelic fixtures under `gd`.
#[test]
#[serial]
fn ui_gd() { run_with_locale("ui_gd", "ui-gd", Some("gd")); }

/// Run the fixtures under an unsupported locale, which falls back to English.
#[test]
#[serial]
fn ui_fallback() { run_with_locale("ui_fallback", "ui-fallback", Some("zz")); }

/// Run `directory` in a child process whose `DYLINT_LOCALE` is `locale`.
///
/// The child re-runs the test named `test_fn`, so the locale is set when the
/// process starts rather than changed in this one.
fn run_with_locale(test_fn: &str, directory: &str, locale: Option<&str>) {
    run_in_locale_child(test_fn, locale, || {
        run_ui_directory(directory);
    });
}

/// Run `body` in a child process that re-runs the test named `test_fn`.
fn run_in_locale_child(test_fn: &str, locale: Option<&str>, body: impl FnOnce()) {
    let test_path = child_test_path(module_path!(), test_fn);
    whitaker_lint_core::testing::ui::run_in_locale_child(&test_path, locale, body);
}

/// Run every fixture in `directory`, panicking on a harness or runner failure.
fn run_ui_directory(directory: &str) {
    // Rustfix only applies machine-applicable suggestions, while the shipped
    // default remains manual until this harness proves the fixes end to end.
    let result = whitaker_lint_core::testing::ui::run_with_runner(
        env!("CARGO_PKG_NAME"),
        directory,
        |crate_name, fixture_directory| {
            let mut test = dylint_testing::ui::Test::src_base(crate_name, fixture_directory);
            test.dylint_toml("[string_continuation_style]\napplicability = \"machine\"\n");
            test.run();
            Ok(())
        },
    );
    if let Err(error) = result {
        panic!("UI tests should execute without diffs: {error}");
    }
}

struct GeneratedSource {
    target_directory: Dir,
    path: Utf8PathBuf,
}

impl GeneratedSource {
    fn create() -> io::Result<Self> {
        let target_root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        // `CARGO_TARGET_DIR` can point elsewhere and the directory may not have
        // been created yet, so create the fixed fixture location rather than
        // assuming the default `target/` already exists.
        Dir::create_ambient_dir_all(&target_root, ambient_authority())?;
        let target_directory = Dir::open_ambient_dir(&target_root, ambient_authority())?;
        let path = Utf8PathBuf::from("string_continuation_style-generated-ui.rs");
        // An interrupted earlier run leaves the file behind, and `create_new`
        // would then fail for the rest of the session. Remove it first, but
        // ignore "not found" so a clean target directory still succeeds.
        match target_directory.remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        let mut file = target_directory.open_with(&path, &options)?;
        if let Err(error) = file.write_all(
            br#"const GENERATED: &str = "alpha \
    beta";
"#,
        ) {
            drop(file);
            drop(target_directory.remove_file(&path));
            return Err(error);
        }
        Ok(Self {
            target_directory,
            path,
        })
    }
}

impl Drop for GeneratedSource {
    fn drop(&mut self) { drop(self.target_directory.remove_file(&self.path)); }
}
