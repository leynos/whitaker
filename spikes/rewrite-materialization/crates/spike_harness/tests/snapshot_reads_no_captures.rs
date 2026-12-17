//! `INV-SNAPSHOT-ONLY`: pipeline step 1 must read no capture.
//!
//! The invariant is what lets the harness exercise the backend's stale-anchor
//! contract at all. If step 1 preflighted captures, a deliberately stale
//! capture would be caught before any backend saw it, and both candidates
//! would appear to reject it identically for a reason the harness caused.
//!
//! A behavioural test cannot show this: the function has no observable
//! difference on a stale capture, because it is *supposed* to pass one. So the
//! check is structural, over the source, and it is paired with the behavioural
//! control below.

use std::path::PathBuf;

/// The `snapshot.rs` source text.
fn snapshot_source() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/fixture/snapshot.rs");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read `{}`: {error}", path.display()))
}

/// Return the source with `//` and `//!` comment lines removed.
fn code_only(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<&str>>()
        .join("\n")
}

#[test]
fn the_snapshot_stage_never_names_a_capture() {
    let code = code_only(&snapshot_source());
    for forbidden in [
        "captures",
        "snippet_sha256",
        "prepare_intent",
        "ValidatedCapture",
    ] {
        assert!(
            !code.contains(forbidden),
            "the snapshot stage must not read captures, but the code mentions `{forbidden}`"
        );
    }
}

#[test]
fn the_snapshot_stage_reads_only_files_and_digests() {
    // The positive half: the stage must actually do its job, so this is not a
    // test that passes because the file is empty.
    let code = code_only(&snapshot_source());
    for required in ["manifest.files", "Digest", "line_endings"] {
        assert!(
            code.contains(required),
            "the snapshot stage must read `{required}`"
        );
    }
}

#[test]
fn a_stale_capture_passes_this_stage() {
    // The behavioural control: a fixture whose capture snippet digest is
    // wrong must still pass step 1, because step 1 never looks at it.
    use spike_harness::fixture::{
        loader::load_fixture,
        manifest::LineEndings,
        snapshot::check_snapshot,
    };

    let raw_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap_or_else(|| panic!("the harness package must have three ancestor directories"))
        .join("fixtures");
    let root = camino::Utf8PathBuf::from_path_buf(raw_root)
        .unwrap_or_else(|path| panic!("the fixture root `{}` must be UTF-8", path.display()));
    let loaded = load_fixture(&root, "own001-clone-only-borrow").expect("the fixture must load");

    // Mutating a capture's digest in memory is the cheapest way to show the
    // stage is indifferent to it.
    let mut manifest = loaded.fixture.manifest.clone();
    for capture in &mut manifest.captures {
        capture.text = String::from("definitely not the captured text");
    }
    let report = check_snapshot(&manifest, &loaded.before, LineEndings::Lf);
    assert!(
        report.is_ok(),
        "a stale capture must pass the snapshot stage, got {report:?}"
    );
}
