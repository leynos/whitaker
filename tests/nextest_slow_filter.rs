//! Guards the slow-installer test convention that keeps these binaries out of
//! the default nextest profile.
//!
//! Two things identify a slow installer test: its source file carries the
//! `nextest-slow` marker, and its binary name starts with `slow_`. The default
//! profile excludes the prefix with one regex clause, `binary(/^slow_/)`, so a
//! new slow test is excluded by following the convention; no list in the
//! configuration has to change.
//!
//! The marker is what survives a rename. A guard that only read `slow_*.rs`
//! would accept a rename from `slow_extra.rs` to `extra.rs`: the file is no
//! longer discovered, so nothing fails, and the binary quietly returns to the
//! default profile. The same applies to a split whose unprefixed part keeps
//! the marker while the original file remains. This guard scans every
//! integration-test source, requires the marker and the prefix to agree in
//! both directions, and is exercised by regression cases for exactly those two
//! mistakes.
//!
//! Run via `make test`.

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use toml::Value;

/// The configuration that defines the nextest profiles.
const NEXTEST_CONFIG: &str = ".config/nextest.toml";

/// The directory holding the installer's integration test sources.
const SLOW_TEST_DIRECTORY: &str = "installer/tests";

/// The file-name prefix every slow installer test binary carries.
const SLOW_PREFIX: &str = "slow_";

/// The source marker that declares an integration test binary slow.
///
/// The marker is deliberately plain text: it is copied with the file when a
/// test is renamed or split, so the intent to be slow survives an edit that
/// the binary-name filter alone cannot observe.
const SLOW_MARKER: &str = "nextest-slow";

/// The default filter the profile must carry.
///
/// The binary clause is a regular expression anchored with `^`, so it matches
/// every binary whose name starts with [`SLOW_PREFIX`]. The parentheses are
/// load-bearing: `not` binds tighter than `|`, so without them the example
/// exclusion would be re-included by the union. `kind(example)` stays because
/// Dylint fixture examples are spawned by their own UI harnesses; naming the
/// whole filter here makes any change to the exclusion set a review event.
const REQUIRED_DEFAULT_FILTER: &str = "not (binary(/^slow_/) | kind(example))";

/// One integration-test source file and whether it declares itself slow.
#[derive(Debug)]
struct TestSource {
    /// The file stem, which is the nextest binary name.
    name: String,
    /// Whether the source carries [`SLOW_MARKER`].
    declares_slow: bool,
}

/// Return every violation of the marker/prefix convention.
///
/// A marked source must be excluded by the default filter, which means its
/// binary name must start with [`SLOW_PREFIX`]; a prefixed source must carry
/// the marker so a later rename cannot silently drop the declaration. The
/// filter itself must keep the anchored regex, because that is the clause that
/// makes the prefix exclusion effective. Each message names the offending file
/// so a failure is actionable without reading this guard.
fn convention_violations(sources: &[TestSource], filter: &str) -> Vec<String> {
    let mut violations = Vec::new();

    if filter != REQUIRED_DEFAULT_FILTER {
        violations.push(format!(
            "the default profile filter is {filter:?}; expected {REQUIRED_DEFAULT_FILTER:?} so \
             every `{SLOW_PREFIX}` binary is excluded and the Dylint examples stay excluded"
        ));
    }

    for source in sources {
        let has_prefix = source.name.starts_with(SLOW_PREFIX);
        match (source.declares_slow, has_prefix) {
            (true, false) => violations.push(format!(
                "`{}` carries the `{SLOW_MARKER}` marker but its binary name does not start with \
                 `{SLOW_PREFIX}`, so the default filter would not exclude it; rename the file to \
                 `{SLOW_PREFIX}{}` or remove the marker if it is not slow",
                source.name, source.name
            )),
            (false, true) => violations.push(format!(
                "`{}` starts with `{SLOW_PREFIX}` but does not carry the `{SLOW_MARKER}` marker, \
                 so a later rename would silently drop its slow declaration; add the marker",
                source.name
            )),
            (true, true) | (false, false) => {}
        }
    }

    violations
}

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

/// Return every integration-test source and whether it declares itself slow.
///
/// Only `*.rs` files become test binaries, so the support directories beside
/// the test files are skipped. The marker is read from the source rather than
/// inferred from the name, which is what lets a renamed file still declare its
/// intent.
fn integration_test_sources(root: &Dir) -> Result<Vec<TestSource>, String> {
    let entries = root
        .read_dir(SLOW_TEST_DIRECTORY)
        .map_err(|error| format!("cannot read {SLOW_TEST_DIRECTORY}: {error}"))?;

    let mut sources = Vec::new();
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
        if !is_rust_file {
            continue;
        }
        let relative = format!("{SLOW_TEST_DIRECTORY}/{name}");
        let contents = root
            .read_to_string(&relative)
            .map_err(|error| format!("cannot read {relative}: {error}"))?;
        sources.push(TestSource {
            name: stem.to_owned(),
            declares_slow: contents.contains(SLOW_MARKER),
        });
    }

    sources.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(sources)
}

/// Build one source record for a convention regression case.
fn source(name: &str, declares_slow: bool) -> TestSource {
    TestSource {
        name: name.to_owned(),
        declares_slow,
    }
}

/// Check the marker/prefix convention against the repository's own sources.
#[test]
fn every_slow_installer_binary_follows_the_marker_and_prefix_convention() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let filter = default_filter(&root).expect("the default profile must declare a default-filter");
    let sources =
        integration_test_sources(&root).expect("the installer test directory must be readable");

    let violations = convention_violations(&sources, &filter);
    assert!(
        violations.is_empty(),
        "the slow-installer convention is broken:\n{}",
        violations.join("\n")
    );
    assert!(
        sources.iter().any(|source| source.declares_slow),
        "no installer test declares itself slow with the `{SLOW_MARKER}` marker, so this guard \
         would pass without checking anything"
    );
}

/// Return the sole violation, failing when the count is not exactly one.
fn single_violation<'a>(violations: &'a [String], context: &str) -> &'a str {
    match violations {
        [only] => only,
        _ => panic!("{context}; got {violations:?}"),
    }
}

/// A renamed slow test keeps its marker but loses the prefix.
#[test]
fn a_renamed_slow_test_that_keeps_the_marker_is_reported() {
    let violations = convention_violations(&[source("extra", true)], REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(
        &violations,
        "a marker without the prefix must be reported exactly once",
    );
    assert!(
        violation.contains("extra"),
        "the failure must name the offending file; got {violation:?}"
    );
}

/// A split adds an unprefixed part that keeps the marker, beside the original.
#[test]
fn a_split_with_an_unprefixed_marked_part_is_reported() {
    let sources = [source("slow_extra", true), source("extra_part", true)];
    let violations = convention_violations(&sources, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "only the unprefixed split part is wrong");
    assert!(
        violation.contains("extra_part"),
        "the failure must name the split part; got {violation:?}"
    );
}

/// A prefixed file without the marker cannot survive a later rename.
#[test]
fn a_prefixed_test_without_the_marker_is_reported() {
    let violations = convention_violations(&[source("slow_extra", false)], REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "a prefix without the marker must be reported");
    assert!(
        violation.contains("nextest-slow"),
        "the failure must name the missing marker; got {violation:?}"
    );
}

/// A conforming set, including an ordinary fast test, has no violations.
#[test]
fn a_conforming_set_has_no_violations() {
    let sources = [source("slow_extra", true), source("fast_test", false)];
    let violations = convention_violations(&sources, REQUIRED_DEFAULT_FILTER);
    assert!(
        violations.is_empty(),
        "a conforming set must not be reported; got {violations:?}"
    );
}

/// A filter that no longer carries the anchored prefix clause is reported.
#[test]
fn a_filter_without_the_anchored_prefix_clause_is_reported() {
    let violations = convention_violations(&[], "not (binary(slow_cli) | kind(example))");
    let violation = single_violation(&violations, "the filter change must be reported");
    assert!(
        violation.contains("default profile filter"),
        "the failure must identify the filter; got {violation:?}"
    );
}
