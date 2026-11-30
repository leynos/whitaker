//! Guards the `slow_` naming convention that keeps slow installer tests out
//! of the default nextest profile.
//!
//! `.config/nextest.toml` excludes these binaries with one regex clause,
//! `binary(/^slow_/)`, instead of naming each binary. A new slow test is
//! therefore excluded by naming its file `slow_<name>.rs`; no list in the
//! configuration has to change. The trade-off is that a rename which drops the
//! prefix silently returns the binary to the default profile: the filter still
//! parses, nothing fails, and the only symptom is that a slow test starts
//! running locally again.
//!
//! This guard reads the configuration and the test sources together and fails
//! when a slow binary would no longer be excluded, so a rename has to be
//! deliberate. Run via `make test`.

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use toml::Value;

/// The configuration that defines the nextest profiles.
const NEXTEST_CONFIG: &str = ".config/nextest.toml";

/// The directory holding the installer's integration test sources.
const SLOW_TEST_DIRECTORY: &str = "installer/tests";

/// The file-name prefix every slow installer test binary carries.
const SLOW_PREFIX: &str = "slow_";

/// The default filter the profile must carry.
///
/// The binary clause is a regular expression anchored with `^`, so it matches
/// every binary whose name starts with [`SLOW_PREFIX`]. The parentheses are
/// load-bearing: `not` binds tighter than `|`, so without them the example
/// exclusion would be re-included by the union. `kind(example)` stays because
/// Dylint fixture examples are spawned by their own UI harnesses; naming the
/// whole filter here makes any change to the exclusion set a review event.
const REQUIRED_DEFAULT_FILTER: &str = "not (binary(/^slow_/) | kind(example))";

/// The slow installer binaries the repository ships today.
///
/// Pinned so renaming one without keeping the convention fails this guard
/// rather than silently returning to the default profile. A new `slow_` test
/// needs no entry here: [`slow_binary_names`] discovers it automatically.
const EXPECTED_SLOW_BINARIES: &[&str] = &["slow_cli", "slow_toolchain"];

/// Return the repository root the test binary was built in.
fn repository_root() -> Utf8PathBuf { Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

/// Open the repository root as the capability the checks read through.
fn open_repository(root: &Utf8Path) -> Result<Dir, String> {
    Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|error| format!("cannot open repository root {root}: {error}"))
}

/// Return the default profile's filter expression.
fn default_filter(root: &Dir) -> Result<String, String> {
    let text = root
        .read_to_string(NEXTEST_CONFIG)
        .map_err(|error| format!("cannot read {NEXTEST_CONFIG}: {error}"))?;
    let config: Value = toml::from_str(&text)
        .map_err(|error| format!("{NEXTEST_CONFIG} is not valid TOML: {error}"))?;

    config
        .get("profile")
        .and_then(|profiles| profiles.get("default"))
        .and_then(|profile| profile.get("default-filter"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("{NEXTEST_CONFIG} declares no profile.default.default-filter"))
}

/// Return the stems of the `slow_`-prefixed integration test files, sorted.
///
/// Only `*.rs` files become test binaries, so the same-named support
/// directory beside a test file is not a binary and is skipped.
fn slow_binary_names(root: &Dir) -> Result<Vec<String>, String> {
    let entries = root
        .read_dir(SLOW_TEST_DIRECTORY)
        .map_err(|error| format!("cannot read {SLOW_TEST_DIRECTORY}: {error}"))?;

    let mut names = Vec::new();
    for entry_result in entries {
        let entry = entry_result.map_err(|error| {
            format!("cannot read an entry under {SLOW_TEST_DIRECTORY}: {error}")
        })?;
        let is_file = entry
            .file_type()
            .map_err(|error| {
                format!("cannot inspect an entry under {SLOW_TEST_DIRECTORY}: {error}")
            })?
            .is_file();
        if !is_file {
            continue;
        }
        let name = entry.file_name().map_err(|error| {
            format!("cannot read an entry name under {SLOW_TEST_DIRECTORY}: {error}")
        })?;
        let path = Utf8Path::new(&name);
        let is_rust_file = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"));
        let Some(stem) = path.file_stem() else {
            continue;
        };
        if is_rust_file && stem.starts_with(SLOW_PREFIX) {
            names.push(stem.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// Check that the default profile excludes every slow installer binary.
#[test]
fn default_profile_excludes_every_slow_installer_binary() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let filter = default_filter(&root).expect("the default profile must declare a default-filter");
    assert_eq!(
        filter, REQUIRED_DEFAULT_FILTER,
        "the default profile must exclude every binary matching `binary(/^slow_/)` while keeping \
         the Dylint example exclusion; found {filter:?}"
    );

    let slow_binaries =
        slow_binary_names(&root).expect("the installer test directory must be readable");

    for expected in EXPECTED_SLOW_BINARIES {
        assert!(
            slow_binaries.iter().any(|name| name == expected),
            "expected the slow installer test `{expected}.rs` to exist under \
             {SLOW_TEST_DIRECTORY}; found {slow_binaries:?}. If the test was renamed or split, \
             keep the `{SLOW_PREFIX}` prefix and update EXPECTED_SLOW_BINARIES"
        );
        assert!(
            expected.starts_with(SLOW_PREFIX),
            "`{expected}` is listed as a slow binary but does not start with `{SLOW_PREFIX}`, so \
             `{REQUIRED_DEFAULT_FILTER}` would not exclude it from the default profile"
        );
    }
}
