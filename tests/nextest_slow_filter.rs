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

/// The source marker that declares an integration test binary fast.
///
/// Requiring one of the two markers on every installer test target is what
/// makes an undetected slow test fail rather than pass. A new slow test that is
/// never marked, or a split part whose module documentation was not copied, is
/// undeclared, and this guard names it. The markers say what the default
/// profile must do with the binary, so marking is not optional for a file that
/// becomes a test target.
const FAST_MARKER: &str = "nextest-fast";

/// The default filter the profile must carry.
///
/// The binary clause is a regular expression anchored with `^`, so it matches
/// every binary whose name starts with [`SLOW_PREFIX`]. The parentheses are
/// load-bearing: `not` binds tighter than `|`, so without them the example
/// exclusion would be re-included by the union. `kind(example)` stays because
/// Dylint fixture examples are spawned by their own UI harnesses; naming the
/// whole filter here makes any change to the exclusion set a review event.
const REQUIRED_DEFAULT_FILTER: &str = "not (binary(/^slow_/) | kind(example))";

/// What one integration-test source declares about the default profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Classification {
    /// Declared slow, so the default profile must exclude it.
    Slow,
    /// Declared fast, so the default profile must include it.
    Fast,
    /// Declared neither, which is ambiguous and therefore wrong.
    Undeclared,
}

impl Classification {
    /// Read the classification from a source's markers.
    ///
    /// Declaring both is [`Classification::Undeclared`] because the intent is
    /// contradictory; [#rule] returns a message for it rather than guessing.
    fn of(contents: &str) -> Self {
        match (
            contents.contains(SLOW_MARKER),
            contents.contains(FAST_MARKER),
        ) {
            (true, false) => Self::Slow,
            (false, true) => Self::Fast,
            (true, true) | (false, false) => Self::Undeclared,
        }
    }
}

/// One integration-test source file and what it declares.
#[derive(Debug)]
struct TestSource {
    /// The file stem, which is the nextest binary name.
    name: String,
    /// The declaration read from the source.
    classification: Classification,
}

/// Return why this source breaks the convention, if it does.
///
/// The declaration and the binary name must agree with what the default filter
/// does. A slow source must be excluded, so its name must carry the prefix; a
/// prefixed source must declare itself slow, so a later rename cannot drop the
/// declaration; and an undeclared source is refused because the guard cannot
/// tell whether the default profile should run it.
fn classification_violation(source: &TestSource) -> Option<String> {
    let has_prefix = source.name.starts_with(SLOW_PREFIX);
    match (source.classification, has_prefix) {
        (Classification::Slow, false) => Some(format!(
            "`{}` declares `{SLOW_MARKER}` but its binary name does not start with \
             `{SLOW_PREFIX}`, so the default filter would run it; rename the file to \
             `{SLOW_PREFIX}{}`",
            source.name, source.name
        )),
        (Classification::Fast, true) => Some(format!(
            "`{}` declares `{FAST_MARKER}` but starts with `{SLOW_PREFIX}`, so the default filter \
             would skip a fast test; rename the file without the prefix",
            source.name
        )),
        (Classification::Undeclared, _) => Some(format!(
            "`{}` declares neither `{SLOW_MARKER}` nor `{FAST_MARKER}`, so it is not clear \
             whether the default profile should exclude it; add `{FAST_MARKER}` for a fast test, \
             or the `{SLOW_PREFIX}` prefix and `{SLOW_MARKER}` for a slow one",
            source.name
        )),
        (Classification::Slow, true) | (Classification::Fast, false) => None,
    }
}

/// Return every violation of the classification and prefix convention.
///
/// The filter must keep the anchored regex, because that is the clause that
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

    violations.extend(sources.iter().filter_map(classification_violation));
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

/// Return every integration-test source and what it declares.
///
/// Only `*.rs` files become test binaries, so the support directories beside
/// the test files are skipped. The declaration is read from the source rather
/// than inferred from the name, which is what lets a renamed file still declare
/// its intent and lets an unmarked new file be caught.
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
            classification: Classification::of(&contents),
        });
    }

    sources.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(sources)
}

/// Build one source record for a convention regression case.
fn source(name: &str, classification: Classification) -> TestSource {
    TestSource {
        name: name.to_owned(),
        classification,
    }
}

/// Check the classification/prefix convention against the repository's sources.
#[test]
fn every_installer_test_declares_its_classification_and_matches_its_prefix() {
    let root_path = repository_root();
    let root = open_repository(&root_path).expect("the repository root must open");

    let filter = default_filter(&root).expect("the default profile must declare a default-filter");
    let sources =
        integration_test_sources(&root).expect("the installer test directory must be readable");

    let violations = convention_violations(&sources, &filter);
    assert!(
        violations.is_empty(),
        "the installer test convention is broken:\n{}",
        violations.join("\n")
    );
    assert!(
        sources
            .iter()
            .any(|source| source.classification == Classification::Slow),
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
    let violations = convention_violations(
        &[source("extra", Classification::Slow)],
        REQUIRED_DEFAULT_FILTER,
    );
    let violation = single_violation(
        &violations,
        "a slow declaration without the prefix must be reported exactly once",
    );
    assert!(
        violation.contains("extra"),
        "the failure must name the offending file; got {violation:?}"
    );
}

/// A split adds an unprefixed part that keeps the slow marker.
#[test]
fn a_split_with_an_unprefixed_marked_part_is_reported() {
    let sources = [
        source("slow_extra", Classification::Slow),
        source("extra_part", Classification::Slow),
    ];
    let violations = convention_violations(&sources, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "only the unprefixed split part is wrong");
    assert!(
        violation.contains("extra_part"),
        "the failure must name the split part; got {violation:?}"
    );
}

/// A split whose unprefixed part carries no declaration is still reported.
#[test]
fn a_split_with_an_undeclared_part_is_reported() {
    let sources = [
        source("slow_extra", Classification::Slow),
        source("extra_part", Classification::Undeclared),
    ];
    let violations = convention_violations(&sources, REQUIRED_DEFAULT_FILTER);
    let violation = single_violation(&violations, "the undeclared split part must be reported");
    assert!(
        violation.contains("extra_part") && violation.contains(FAST_MARKER),
        "the failure must name the split part and the marker it needs; got {violation:?}"
    );
}

/// A new slow test that never declares itself is reported.
#[test]
fn a_new_undeclared_test_is_reported() {
    let violations = convention_violations(
        &[source("new_slow_test", Classification::Undeclared)],
        REQUIRED_DEFAULT_FILTER,
    );
    let violation = single_violation(&violations, "an undeclared test must be reported");
    assert!(
        violation.contains("new_slow_test"),
        "the failure must name the undeclared test; got {violation:?}"
    );
}

/// A prefixed file without the slow marker cannot survive a later rename.
#[test]
fn a_prefixed_test_without_the_marker_is_reported() {
    let violations = convention_violations(
        &[source("slow_extra", Classification::Undeclared)],
        REQUIRED_DEFAULT_FILTER,
    );
    let violation = single_violation(&violations, "a prefix without the marker must be reported");
    assert!(
        violation.contains(SLOW_MARKER),
        "the failure must name the marker the file needs; got {violation:?}"
    );
}

/// A fast-marked file that carries the prefix contradicts itself.
#[test]
fn a_prefixed_fast_test_is_reported() {
    let violations = convention_violations(
        &[source("slow_extra", Classification::Fast)],
        REQUIRED_DEFAULT_FILTER,
    );
    let violation = single_violation(&violations, "a prefixed fast test must be reported");
    assert!(
        violation.contains(FAST_MARKER),
        "the failure must name the contradiction; got {violation:?}"
    );
}

/// A conforming set, including an ordinary fast test, has no violations.
#[test]
fn a_conforming_set_has_no_violations() {
    let sources = [
        source("slow_extra", Classification::Slow),
        source("fast_test", Classification::Fast),
    ];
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
