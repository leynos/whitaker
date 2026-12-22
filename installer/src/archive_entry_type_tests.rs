//! Every published tar archive stores its files as regular entries.
//!
//! `tar::Builder` writes a file with holes as a GNU sparse entry (typeflag
//! `S`) unless told not to, and cargo-binstall's extractor skips every entry
//! that is not `Regular` or `Directory` without an error, so it extracted
//! nothing from the installer archive and fell back to a source build (#461).
//! A linked release binary often has holes on the build runner's filesystem,
//! and a sparse entry reads back correctly through `tar`, so only the entry
//! type shows the defect. Each packager is driven here over a file with a
//! hole, and the fixture is proved to produce a sparse entry under a default
//! builder, so these tests cannot pass on a fixture that never builds the case.

use std::io::{Read, Seek, SeekFrom, Write};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::{fixture, rstest};
use tar::EntryType;

// Only the Linux sparse-proof test reports a skip, so the helper would be an
// unused import on every other target (and `-D warnings` fails the build).
#[cfg(target_os = "linux")]
use crate::output::write_stderr_line;
use crate::{
    artefact::packaging::create_archive,
    dependency_binaries::find_dependency_binary,
    dependency_packaging::{DependencyPackageParams, package_dependency_binary},
    release_binary::ReleaseBinary,
    release_packaging::{ReleasePackageParams, TargetTriple, package_release_binary},
    release_version::ReleaseVersion,
};

/// The hole's length: large enough that every Linux filesystem allocates no
/// blocks for it, so `SEEK_HOLE` reports it.
const HOLE_BYTES: u64 = 4 * 1024 * 1024;

/// A temporary directory holding one file with a hole in its middle.
struct HoleyBinary {
    _temp: tempfile::TempDir,
    root: Utf8PathBuf,
    path: Utf8PathBuf,
}

impl HoleyBinary {
    /// Report whether the filesystem allocated fewer blocks than the file's length.
    #[cfg(target_os = "linux")]
    fn has_allocated_hole(&self) -> bool {
        use cap_std::fs::MetadataExt;

        let dir = Dir::open_ambient_dir(&self.root, ambient_authority())
            .expect("open fixture directory capability");
        let metadata = dir.metadata("binary").expect("fixture metadata");
        // `blocks` counts 512-byte units regardless of the filesystem's block size.
        metadata.blocks() * 512 < metadata.len()
    }
}

/// Write a file of `HOLE_BYTES` with data only at each end.
#[fixture]
fn holey_binary() -> HoleyBinary {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = Utf8PathBuf::try_from(temp.path().to_owned()).expect("temp path must be UTF-8");
    let dir = Dir::open_ambient_dir(&root, ambient_authority()).expect("open temp dir capability");
    let mut file = dir.create("binary").expect("create binary");
    file.write_all(b"head").expect("write head");
    file.seek(SeekFrom::Start(HOLE_BYTES))
        .expect("seek past hole");
    file.write_all(b"tail").expect("write tail");
    let path = root.join("binary");
    HoleyBinary {
        _temp: temp,
        root,
        path,
    }
}

/// Return each entry's path and type from an uncompressed tar stream.
fn entry_types(reader: impl Read) -> Vec<(String, EntryType)> {
    tar::Archive::new(reader)
        .entries()
        .expect("entries")
        .map(|entry| {
            let parsed = entry.expect("valid tar entry");
            let path = parsed.path().expect("entry path").display().to_string();
            (path, parsed.header().entry_type())
        })
        .collect()
}

/// Open a file through its parent directory capability.
fn open_archive(path: &Utf8Path) -> cap_std::fs_utf8::File {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_str().is_empty())
        .unwrap_or_else(|| Utf8Path::new("."));
    let name = path.file_name().expect("archive path must name a file");
    let dir = Dir::open_ambient_dir(parent, ambient_authority()).expect("open archive directory");
    dir.open(name).expect("open archive")
}

/// Return the entries of a `.tgz` archive.
fn tgz_entry_types(path: &Utf8Path) -> Vec<(String, EntryType)> {
    entry_types(flate2::read::GzDecoder::new(open_archive(path)))
}

/// Assert that an archive has entries and that each is a file or directory.
fn assert_regular_entries(entries: &[(String, EntryType)]) {
    assert!(!entries.is_empty(), "the archive has no entries");
    let irregular: Vec<_> = entries
        .iter()
        .filter(|(_, kind)| !matches!(kind, EntryType::Regular | EntryType::Directory))
        .collect();
    assert!(
        irregular.is_empty(),
        "cargo-binstall skips these entries: {irregular:?}"
    );
}

#[cfg(target_os = "linux")]
#[rstest]
fn the_fixture_is_stored_sparse_by_a_default_builder(holey_binary: HoleyBinary) {
    let mut builder = tar::Builder::new(Vec::new());
    builder
        .append_path_with_name(holey_binary.path.as_std_path(), "binary")
        .expect("append");
    let bytes = builder.into_inner().expect("finish archive");
    // A filesystem that stores the hole as zeroes (some FUSE and network
    // mounts) legitimately yields a regular entry, so there is no sparse case
    // to prove on that host. Every filesystem CI runs on keeps the hole.
    if !holey_binary.has_allocated_hole() {
        let mut stderr = std::io::stderr();
        write_stderr_line(
            &mut stderr,
            "skipping the sparse proof: the filesystem does not preserve holes",
        );
        return;
    }
    let entries = entry_types(bytes.as_slice());
    assert_eq!(
        entries,
        vec![("binary".to_owned(), EntryType::GNUSparse)],
        "without a sparse entry here the tests below prove nothing"
    );
}

#[rstest]
#[case::installer(ReleaseBinary::WhitakerInstaller)]
#[case::root_cli(ReleaseBinary::Whitaker)]
fn a_release_archive_holds_regular_entries(
    holey_binary: HoleyBinary,
    #[case] binary: ReleaseBinary,
) {
    let output = package_release_binary(&ReleasePackageParams {
        binary,
        version: ReleaseVersion::try_from("0.4.0").expect("valid version"),
        target: TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target"),
        binary_path: holey_binary.path.clone(),
        output_dir: holey_binary.root.join("dist"),
    })
    .expect("package release binary");
    assert_regular_entries(&tgz_entry_types(&output.archive_path));
}

#[rstest]
fn a_dependency_archive_holds_regular_entries(holey_binary: HoleyBinary) {
    let dependency = find_dependency_binary("dylint-link")
        .expect("dependency manifest should load")
        .expect("dependency should exist");
    let output = package_dependency_binary(&DependencyPackageParams {
        dependency: dependency.clone(),
        target: TargetTriple::try_from("x86_64-unknown-linux-gnu").expect("valid target"),
        binary_path: holey_binary.path.as_std_path().to_path_buf(),
        output_dir: holey_binary.root.join("dist").as_std_path().to_path_buf(),
    })
    .expect("package dependency");
    let archive_path =
        Utf8PathBuf::try_from(output.archive_path).expect("dependency archive path must be UTF-8");
    assert_regular_entries(&tgz_entry_types(&archive_path));
}

#[rstest]
fn a_lint_library_archive_holds_regular_entries(holey_binary: HoleyBinary) {
    let archive_path = holey_binary.root.join("lints.tar.zst");
    let files = [(
        holey_binary.path.as_std_path().to_path_buf(),
        "libwhitaker.so".to_owned(),
    )];
    create_archive(archive_path.as_std_path(), &files).expect("create archive");
    let file = open_archive(&archive_path);
    let decoder = zstd::Decoder::new(file).expect("zstd decoder");
    assert_regular_entries(&entry_types(decoder));
}
