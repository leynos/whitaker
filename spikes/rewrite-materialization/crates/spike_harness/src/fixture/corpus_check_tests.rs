//! Unit tests for the authoring-time corpus check.

use std::fs;

use camino::Utf8Path;

use super::*;
use crate::fixture::loader::load_fixture;

/// Return the checked-in primary fixture directory.
fn fixture_root() -> camino::Utf8PathBuf {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .expect("the harness package sits two levels below the spike root")
        .join("fixtures")
}

/// Copy every regular file under `from` into `to`.
fn copy_tree(from: &Utf8Path, to: &Utf8Path) {
    fs::create_dir_all(to).expect("the destination directory must be creatable");
    let entries = fs::read_dir(from).expect("the source directory must be readable");
    for raw in entries {
        let entry = raw.expect("the directory entry must be readable");
        let path = entry.path();
        let target = to.join(entry.file_name().to_string_lossy().as_ref());
        if path.is_dir() {
            let child = Utf8Path::from_path(&path).expect("the source path must be UTF-8");
            copy_tree(child, &target);
        } else {
            fs::copy(&path, &target).expect("the fixture file must be copyable");
        }
    }
}

#[test]
fn an_after_tree_that_omits_an_unedited_file_is_refused() {
    let source = tempfile::tempdir().expect("a temporary directory must be creatable");
    let root = Utf8Path::from_path(source.path())
        .expect("the temporary path must be UTF-8")
        .join("corpus");
    let copy = root.join("own002-owned-param");
    fs::create_dir_all(&copy).expect("the fixture copy must be creatable");
    let original = fixture_root().join("own002-owned-param");
    for name in ["before", "after"] {
        copy_tree(&original.join(name), &copy.join(name));
    }
    fs::copy(original.join("manifest.toml"), copy.join("manifest.toml"))
        .expect("the manifest must be copyable");
    fs::remove_file(copy.join("after/src/beta.rs"))
        .expect("the omitted after file must be removable");
    let loaded = load_fixture(&root, "own002-owned-param").expect("the fixture must load");
    let violation = check_fixture(&loaded).expect_err("an omitted after file must be refused");
    assert!(
        violation.to_string().contains("src/beta.rs") && violation.to_string().contains("omits"),
        "the refusal must name the omitted file, got {violation}"
    );
}
