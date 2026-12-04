//! Generate the embedded Fluent resource manifest and register build inputs.
//!
//! `fluent_templates::static_loader!` scans `locales/` while the macro
//! expands and cannot say which file or locale failed to parse. The build
//! script instead emits an explicit, sorted `(locale, file, source)` table in
//! `OUT_DIR`, so the runtime registry can name the offending path when it
//! rejects a malformed resource.
//!
//! Watching the locale root and every locale directory makes adding a resource
//! rebuild the manifest. A layout the manifest cannot model is rejected here
//! rather than being silently embedded or skipped.

use std::{
    env,
    fmt::Write as _,
    fs,
    io,
    path::{Path, PathBuf},
};

/// One embedded Fluent resource.
struct LocaleFile {
    locale: String,
    file: String,
    path: PathBuf,
}

/// Generate the manifest, failing the build with a path-bearing message.
fn main() {
    if let Err(error) = write_manifest() {
        panic!("locale manifest generation failed: {error}");
    }
}

/// Collect the locale tree and write the generated manifest to `OUT_DIR`.
fn write_manifest() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("CARGO_MANIFEST_DIR is not set")?);
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    let locales_root = manifest_dir.join("locales");

    println!("cargo:rerun-if-changed=locales");

    let entries = collect_entries(&locales_root)?;
    let manifest_path = out_dir.join("locale_manifest.rs");
    fs::write(&manifest_path, render_manifest(&entries))?;
    Ok(())
}

/// Read every immediate locale directory and its Fluent files.
fn collect_entries(root: &Path) -> Result<Vec<LocaleFile>, Box<dyn std::error::Error>> {
    let mut locale_dirs = read_locale_dirs(root)?;
    locale_dirs.sort_by(|left, right| left.0.cmp(&right.0));

    let mut entries = Vec::new();
    for (locale, directory) in locale_dirs {
        println!("cargo:rerun-if-changed={}", directory.display());
        entries.extend(read_locale_files(&locale, &directory)?);
    }

    entries.sort_by(|left, right| (&left.locale, &left.file).cmp(&(&right.locale, &right.file)));
    Ok(entries)
}

/// A directory entry's path and file type.
struct DirectoryEntry {
    path: PathBuf,
    file_type: fs::FileType,
}

/// Read the immediate entries of `directory`.
fn read_directory(directory: &Path) -> io::Result<Vec<DirectoryEntry>> {
    let mut entries = Vec::new();
    for raw_entry in fs::read_dir(directory)? {
        let entry = raw_entry?;
        entries.push(DirectoryEntry {
            path: entry.path(),
            file_type: entry.file_type()?,
        });
    }
    Ok(entries)
}

/// Return the UTF-8 file name of `path`, naming the path on failure.
fn file_name(path: &Path, kind: &str) -> Result<String, Box<dyn std::error::Error>> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("{kind} name is not UTF-8: `{}`", path.display()).into())
}

/// Return the locale subdirectories of `root`, rejecting root-level resources.
fn read_locale_dirs(root: &Path) -> Result<Vec<(String, PathBuf)>, Box<dyn std::error::Error>> {
    let mut directories = Vec::new();
    for entry in read_directory(root)? {
        if entry.file_type.is_file() {
            if is_ftl(&entry.path) {
                return Err(format!(
                    "unmodelled locale layout: root-level Fluent file `{}`",
                    entry.path.display()
                )
                .into());
            }
            continue;
        }

        if !entry.file_type.is_dir() {
            continue;
        }

        let locale = file_name(&entry.path, "locale directory")?;
        directories.push((locale, entry.path));
    }
    Ok(directories)
}

/// Read the Fluent files directly inside one locale directory.
fn read_locale_files(
    locale: &str,
    directory: &Path,
) -> Result<Vec<LocaleFile>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    for entry in read_directory(directory)? {
        if entry.file_type.is_dir() {
            if contains_ftl(&entry.path)? {
                return Err(format!(
                    "unmodelled locale layout: nested Fluent directory `{}`",
                    entry.path.display()
                )
                .into());
            }
            continue;
        }

        if !is_ftl(&entry.path) {
            continue;
        }

        let file = file_name(&entry.path, "locale resource")?;
        files.push(LocaleFile {
            locale: locale.to_owned(),
            file,
            path: entry.path,
        });
    }
    Ok(files)
}

/// Report whether `path` names a Fluent resource.
fn is_ftl(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ftl"))
}

/// Report whether any Fluent resource exists below `directory`.
fn contains_ftl(directory: &Path) -> io::Result<bool> {
    for entry in read_directory(directory)? {
        if entry.file_type.is_dir() {
            if contains_ftl(&entry.path)? {
                return Ok(true);
            }
        } else if is_ftl(&entry.path) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Render the generated Rust source for `entries`.
fn render_manifest(entries: &[LocaleFile]) -> String {
    let mut source = String::from(concat!(
        "// @generated by common/build.rs; do not edit.\n",
        "pub(crate) const LOCALE_RESOURCES: &[(&str, &str, &str)] = &[\n",
    ));

    for entry in entries {
        if let Err(error) = writeln!(
            source,
            "    ({:?}, {:?}, include_str!({:?})),",
            entry.locale,
            entry.file,
            entry.path.display().to_string(),
        ) {
            panic!("writing the locale manifest failed: {error}");
        }
    }

    source.push_str("];\n");
    source
}
