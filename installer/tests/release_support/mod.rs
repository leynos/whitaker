//! Archive-inspection helpers shared by release-packaging behaviour tests.
//!
//! The tests read entry paths back from the packaged `.tgz` and `.zip` files
//! through capabilities so the checks exercise the same file boundaries as the
//! packager.

use std::io;

use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use whitaker_installer::release_packaging::ArchiveFormat;

/// Read entry paths from an archive file.
///
/// # Errors
///
/// Returns an error when the archive cannot be opened or its entries read.
pub fn read_archive_entries(path: &Utf8Path, format: ArchiveFormat) -> Result<Vec<String>, String> {
    match format {
        ArchiveFormat::Tgz => read_tgz_entries(path),
        ArchiveFormat::Zip => read_zip_entries(path),
    }
}

/// Open an archive file through its parent directory capability.
fn open_archive(path: &Utf8Path) -> io::Result<cap_std::fs_utf8::File> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_str().is_empty())
        .unwrap_or_else(|| Utf8Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("archive path must name a file"))?;
    Dir::open_ambient_dir(parent, ambient_authority())?.open(name)
}

/// Read entry paths from a `.tgz` archive.
fn read_tgz_entries(path: &Utf8Path) -> Result<Vec<String>, String> {
    let file = open_archive(path).map_err(|error| format!("open tgz: {error}"))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    archive
        .entries()
        .map_err(|error| format!("list tgz entries: {error}"))?
        .map(|entry| {
            let archive_entry = entry.map_err(|error| format!("read tar entry: {error}"))?;
            let entry_path = archive_entry
                .path()
                .map_err(|error| format!("read tar entry path: {error}"))?;
            Ok(entry_path.to_string_lossy().into_owned())
        })
        .collect()
}

/// Read entry paths from a `.zip` archive.
fn read_zip_entries(path: &Utf8Path) -> Result<Vec<String>, String> {
    let file = open_archive(path).map_err(|error| format!("open zip: {error}"))?;
    let archive =
        zip::ZipArchive::new(file).map_err(|error| format!("open zip archive: {error}"))?;
    (0..archive.len())
        .map(|index| {
            archive
                .name_for_index(index)
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("zip entry {index} has no name"))
        })
        .collect()
}
