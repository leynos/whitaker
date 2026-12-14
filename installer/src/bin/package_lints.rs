//! Packaging binary for prebuilt lint library distribution.
//!
//! Thin CLI wrapper around [`whitaker_installer::artefact::packaging`]
//! invoked by both the Makefile `package-lints` target and the
//! rolling-release CI workflow.

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use cap_std::{ambient_authority, fs::Dir};
use clap::Parser;
use thiserror::Error;
use whitaker_installer::{
    artefact::{
        error::ArtefactError,
        git_sha::GitSha,
        manifest::GeneratedAt,
        naming::{legacy_manifest_filename, manifest_filename},
        packaging::{PackageOutput, PackageParams, generate_manifest_json, package_artefact},
        packaging_error::PackagingError,
        target::TargetTriple,
        toolchain_channel::ToolchainChannel,
    },
    output::write_stderr_line,
    resolution::{LINT_CRATES, SUITE_CRATE},
};

/// Package prebuilt lint libraries into `.tar.zst` archives following
/// the ADR-001 naming convention and write a sidecar
/// `manifest-<toolchain>-<target>.json`, plus the same bytes as the legacy
/// `manifest-<target>.json` that installers up to 0.3.0 request.
#[derive(Parser, Debug)]
#[command(name = "whitaker-package-lints", version)]
#[command(about = "Package prebuilt lint libraries into .tar.zst archives")]
struct PackageCli {
    /// Git commit SHA (7–40 lowercase hex characters).
    #[arg(long)]
    git_sha: String,

    /// Rust toolchain channel (e.g. "nightly-2026-05-28").
    #[arg(long)]
    toolchain: String,

    /// Target triple (e.g. "x86_64-unknown-linux-gnu").
    #[arg(long)]
    target: String,

    /// Directory where the output archive will be written.
    #[arg(long)]
    output_dir: PathBuf,

    /// ISO 8601 timestamp for the build [default: current UTC time].
    #[arg(long)]
    generated_at: Option<String>,

    /// Directory containing compiled release libraries. Discovers
    /// files automatically from the canonical crate list.
    #[arg(long, conflicts_with = "library_files")]
    release_dir: Option<PathBuf>,

    /// Paths to compiled library files (required unless --release-dir).
    #[arg(required_unless_present = "release_dir")]
    library_files: Vec<PathBuf>,
}

/// Errors returned by the packaging CLI.
#[derive(Debug, Error)]
enum PackageCliError {
    /// An artefact domain validation error (invalid SHA, target, etc.).
    #[error("{0}")]
    Artefact(#[from] ArtefactError),

    /// An error during archive creation or manifest emission.
    #[error("{0}")]
    Packaging(#[from] PackagingError),

    /// A library file supplied on the command line does not exist.
    #[error("library file not found: {0}")]
    FileNotFound(PathBuf),

    /// The `--generated-at` value is not valid ISO 8601 (`YYYY-MM-DDThh:mm:ssZ`).
    #[error("invalid --generated-at timestamp: {0}")]
    InvalidTimestamp(String),

    /// The `--release-dir` path is not a directory.
    #[error("--release-dir is not a directory: {0}")]
    NotADirectory(PathBuf),

    /// Failed to read the system clock.
    #[error("system time error: {0}")]
    SystemTime(#[from] std::time::SystemTimeError),

    /// Failed to write the success report to standard output.
    #[error("failed to write to stdout: {0}")]
    Stdout(#[from] std::io::Error),
}

fn main() {
    let cli = PackageCli::parse();
    if let Err(err) = run(cli) {
        write_stderr_line(&mut std::io::stderr(), format!("error: {err}"));
        std::process::exit(1);
    }
}

/// Validate CLI inputs, package the libraries, and report the output paths.
///
/// # Errors
///
/// Returns validation, packaging, clock, or stdout errors from the command.
fn run(cli: PackageCli) -> Result<(), PackageCliError> {
    let mut stdout = std::io::stdout();
    run_with_stdout(cli, &mut stdout)
}

/// Validate CLI inputs, package the libraries, and write both output paths.
///
/// # Errors
///
/// Returns validation, packaging, clock, or writer errors from the command.
fn run_with_stdout(cli: PackageCli, stdout: &mut impl Write) -> Result<(), PackageCliError> {
    let git_sha = GitSha::try_from(cli.git_sha.as_str())?;
    let toolchain = ToolchainChannel::try_from(cli.toolchain.as_str())?;
    let target = TargetTriple::try_from(cli.target.as_str())?;

    let library_files = resolve_library_files(cli.release_dir, cli.library_files, &target)?;
    let timestamp = resolve_timestamp(cli.generated_at)?;

    std::fs::create_dir_all(&cli.output_dir).map_err(PackagingError::from)?;

    let out_dir = cli.output_dir.clone();
    let params = PackageParams {
        git_sha,
        toolchain,
        target,
        library_files,
        output_dir: cli.output_dir,
        generated_at: GeneratedAt::new(timestamp),
    };

    let output = package_artefact(&params)?;
    let manifest_path = write_manifest(&output, &out_dir)?;
    writeln!(stdout, "Created {}", output.archive_path.display())?;
    writeln!(stdout, "Manifest {}", manifest_path.display())?;
    Ok(())
}

/// Pick the libraries to package: those discovered in the release directory,
/// or the explicit list after validating it.
fn resolve_library_files(
    release_dir: Option<PathBuf>,
    library_files: Vec<PathBuf>,
    target: &TargetTriple,
) -> Result<Vec<PathBuf>, PackageCliError> {
    let Some(dir) = release_dir else {
        validate_library_files(&library_files)?;
        return Ok(library_files);
    };
    if !dir.is_dir() {
        return Err(PackageCliError::NotADirectory(dir));
    }
    discover_library_files(&dir, target)
}

/// Use the supplied build timestamp after validating it, else the current time.
fn resolve_timestamp(generated_at: Option<String>) -> Result<String, PackageCliError> {
    match generated_at {
        Some(timestamp) => {
            validate_iso8601(&timestamp)?;
            Ok(timestamp)
        }
        None => Ok(now_utc_iso8601()?),
    }
}

/// Write both manifest names beside the archive and return the current one.
fn write_manifest(output: &PackageOutput, out_dir: &Path) -> Result<PathBuf, PackageCliError> {
    let manifest_json = generate_manifest_json(&output.manifest)?;
    let target = output.manifest.target();
    let dir = Dir::open_ambient_dir(out_dir, ambient_authority()).map_err(PackagingError::from)?;
    dir.write(legacy_manifest_filename(target), &manifest_json)
        .map_err(PackagingError::from)?;
    let manifest_name = manifest_filename(output.manifest.toolchain(), target);
    dir.write(&manifest_name, &manifest_json)
        .map_err(PackagingError::from)?;
    Ok(out_dir.join(manifest_name))
}

/// Lint crates that the oldest installer a caller can still select can prune.
///
/// This is the `LINT_CRATES` list of the oldest installer that
/// `leynos/shared-actions` `install-whitaker` still offers (v0.2.9, which
/// lists the same nine crates as v0.2.10 and v0.2.11). That
/// installer removes unrequested standalone libraries only when it knows
/// their crate names. A standalone library for any other crate stays beside
/// `libwhitaker_suite`, both load, and rustc rejects the duplicate lint
/// registration (whitaker #565). The rolling archive therefore ships only
/// these crates, plus the suite, until every pinned installer prunes by what
/// it staged. Add a crate here only when the oldest pinned installer lists it.
pub(crate) const PINNED_INSTALLER_LINT_CRATES: &[&str] = &[
    "bumpy_road_function",
    "conditional_max_n_branches",
    "function_attrs_follow_docs",
    "module_max_lines",
    "module_must_have_inner_docs",
    "no_expect_outside_tests",
    "test_must_not_have_example",
    "no_std_fs_operations",
    "no_unwrap_or_else_panic",
];

/// Discover library files in `release_dir`: the suite plus every crate in
/// [`LINT_CRATES`] that the pinned installer can prune
/// ([`PINNED_INSTALLER_LINT_CRATES`]). Fails if any expected library is
/// missing or not a regular file.
fn discover_library_files(
    release_dir: &Path,
    target: &TargetTriple,
) -> Result<Vec<PathBuf>, PackageCliError> {
    let (prefix, ext) = (target.library_prefix(), target.library_extension());
    LINT_CRATES
        .iter()
        .copied()
        .filter(|name| PINNED_INSTALLER_LINT_CRATES.contains(name))
        .chain(std::iter::once(SUITE_CRATE))
        .map(|name| {
            let filename = format!("{prefix}{name}{ext}");
            let path = release_dir.join(&filename);
            if path.is_file() {
                Ok(path)
            } else {
                Err(PackageCliError::FileNotFound(path))
            }
        })
        .collect()
}

/// Verify that every library file exists on disk and is a regular file.
fn validate_library_files(paths: &[PathBuf]) -> Result<(), PackageCliError> {
    for path in paths {
        if !path.is_file() {
            return Err(PackageCliError::FileNotFound(path.clone()));
        }
    }
    Ok(())
}

/// Verify that `ts` matches the expected `YYYY-MM-DDThh:mm:ssZ` shape.
fn validate_iso8601(ts: &str) -> Result<(), PackageCliError> {
    let &[
        y0,
        y1,
        y2,
        y3,
        b'-',
        mo0,
        mo1,
        b'-',
        d0,
        d1,
        b'T',
        h0,
        h1,
        b':',
        mi0,
        mi1,
        b':',
        s0,
        s1,
        b'Z',
    ] = ts.as_bytes()
    else {
        return Err(PackageCliError::InvalidTimestamp(ts.to_owned()));
    };
    let digits = [y0, y1, y2, y3, mo0, mo1, d0, d1, h0, h1, mi0, mi1, s0, s1];
    if digits.iter().all(u8::is_ascii_digit) {
        Ok(())
    } else {
        Err(PackageCliError::InvalidTimestamp(ts.to_owned()))
    }
}

/// Return the current UTC time as an ISO 8601 string (`YYYY-MM-DDThh:mm:ssZ`).
///
/// Uses `std::time::SystemTime` to avoid pulling in `chrono`.
fn now_utc_iso8601() -> Result<String, std::time::SystemTimeError> {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    Ok(format_epoch_secs(secs))
}

/// Format a Unix epoch timestamp as `YYYY-MM-DDThh:mm:ssZ`.
fn format_epoch_secs(epoch_secs: u64) -> String {
    let (year, month, day) = civil_from_epoch(epoch_secs);
    let day_secs = epoch_secs.rem_euclid(86_400);
    let hour = day_secs.div_euclid(3_600);
    let minute = day_secs.rem_euclid(3_600).div_euclid(60);
    let second = day_secs.rem_euclid(60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Convert a Unix epoch timestamp to a `(year, month, day)` triple.
///
/// Adapted from Howard Hinnant's `civil_from_days` algorithm, which is
/// public domain and widely used in C++ `<chrono>` implementations.
const fn civil_from_epoch(epoch_secs: u64) -> (u64, u64, u64) {
    let z = epoch_secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // day of era [0, 146_096]
    let yoe = (doe - doe.div_euclid(1_460) + doe.div_euclid(36_524) - doe.div_euclid(146_096))
        .div_euclid(365);
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe.div_euclid(4) - yoe.div_euclid(100)); // day of year
    let mp = (5 * doy + 2).div_euclid(153);
    let d = doy - (153 * mp + 2).div_euclid(5) + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

#[cfg(test)]
#[path = "package_lints/tests.rs"]
mod tests;
