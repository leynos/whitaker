//! Packaging binary for Whitaker release distribution.
//!
//! Thin command-line wrapper around
//! [`whitaker_installer::release_packaging::package_release_binary`], invoked
//! by the release CI workflow and the `release-installer-dry-run` Make target
//! to create `cargo-binstall`-compatible archives for either release
//! executable.
//!
//! The binary keeps its `whitaker-package-installer` name even though it now
//! packages both executables: renaming it would touch the release workflow,
//! the Makefile, the harness stubs, and the documentation for no behaviour
//! gain (D-2). A tracked follow-up issue owns that rename.

use std::path::PathBuf;

use camino::Utf8PathBuf;
use clap::{Parser, ValueEnum};
use thiserror::Error;
use whitaker_installer::{
    artefact::error::ArtefactError,
    output::write_stderr_line,
    release_binary::ReleaseBinary,
    release_packaging::{ReleasePackagingError, TargetTriple, package_release_binary},
    release_version::{InvalidReleaseVersion, ReleaseVersion},
};

/// Command-line selector for the release executable to package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum PackageArg {
    /// The root `whitaker` command-line interface.
    Whitaker,
    /// The legacy `whitaker-installer` executable.
    WhitakerInstaller,
}

impl From<PackageArg> for ReleaseBinary {
    fn from(value: PackageArg) -> Self {
        match value {
            PackageArg::Whitaker => Self::Whitaker,
            PackageArg::WhitakerInstaller => Self::WhitakerInstaller,
        }
    }
}

/// Package one Whitaker release executable into a release archive.
///
/// Creates a `.tgz` (or `.zip` for Windows) archive following the binstall
/// naming convention, suitable for upload to a GitHub Release.
#[derive(Parser, Debug)]
#[command(name = "whitaker-package-installer", version)]
#[command(about = "Package a Whitaker release binary for release")]
struct Cli {
    /// Which executable to package: `whitaker` or `whitaker-installer`.
    #[arg(long, value_enum)]
    package: PackageArg,

    /// Crate version (e.g. "0.4.0").
    #[arg(long = "crate-version")]
    crate_version: String,

    /// Target triple (e.g. "x86_64-unknown-linux-gnu").
    #[arg(long)]
    target: String,

    /// Path to the compiled executable.
    #[arg(long)]
    binary_path: PathBuf,

    /// Output directory for the archive.
    #[arg(long)]
    output_dir: PathBuf,
}

/// Errors returned by the packaging CLI.
#[derive(Debug, Error)]
enum CliError {
    /// An error during archive creation.
    #[error("{0}")]
    Packaging(#[from] ReleasePackagingError),

    /// An invalid target triple was provided.
    #[error("{0}")]
    Artefact(#[from] ArtefactError),

    /// The release version carries a character that cannot reach a path.
    #[error("{0}")]
    Version(#[from] InvalidReleaseVersion),

    /// A path argument is not valid UTF-8.
    #[error("{0} is not valid UTF-8")]
    NonUtf8Path(&'static str),

    /// Failed to write the success report to standard output.
    #[error("failed to write to stdout: {0}")]
    Stdout(#[from] std::io::Error),
}

fn main() {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        write_stderr_line(&mut std::io::stderr(), format!("error: {err}"));
        std::process::exit(1);
    }
}

/// Validate inputs and delegate to the packaging library.
fn run(cli: Cli) -> Result<(), CliError> { run_with_stdout(cli, &mut std::io::stdout()) }

/// Package the requested executable and write the success report to `stdout`.
///
/// # Errors
///
/// Return the validation, packaging, or output error from the command.
fn run_with_stdout<W: std::io::Write>(cli: Cli, stdout: &mut W) -> Result<(), CliError> {
    let binary_path = Utf8PathBuf::try_from(cli.binary_path)
        .map_err(|_| CliError::NonUtf8Path("--binary-path"))?;
    let output_dir =
        Utf8PathBuf::try_from(cli.output_dir).map_err(|_| CliError::NonUtf8Path("--output-dir"))?;
    let params = whitaker_installer::release_packaging::ReleasePackageParams {
        binary: cli.package.into(),
        version: ReleaseVersion::try_from(cli.crate_version)?,
        target: TargetTriple::try_from(cli.target.as_str())?,
        binary_path,
        output_dir,
    };

    let output = package_release_binary(&params)?;
    writeln!(stdout, "Created {}", output.archive_path.as_str())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Tests for the release packaging command.

    use std::io::Write;

    use cap_std::{ambient_authority, fs::Dir};
    use clap::Parser;
    use rstest::rstest;

    use super::*;

    struct BrokenPipeWriter;

    impl Write for BrokenPipeWriter {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    const BASE_ARGS: [&str; 11] = [
        "whitaker-package-installer",
        "--package",
        "whitaker-installer",
        "--crate-version",
        "0.2.1",
        "--target",
        "x86_64-unknown-linux-gnu",
        "--binary-path",
        "/tmp/whitaker-installer",
        "--output-dir",
        "/tmp/dist",
    ];

    /// Check every required argument is parsed into its typed field.
    #[test]
    fn cli_parses_all_required_args() {
        let cli = Cli::parse_from(BASE_ARGS);
        assert_eq!(
            cli.package,
            PackageArg::WhitakerInstaller,
            "the installer package must parse"
        );
        assert_eq!(cli.crate_version, "0.2.1", "the crate version must parse");
        assert_eq!(
            cli.target, "x86_64-unknown-linux-gnu",
            "the target triple must parse"
        );
        assert_eq!(
            cli.binary_path,
            PathBuf::from("/tmp/whitaker-installer"),
            "the binary path must parse"
        );
        assert_eq!(
            cli.output_dir,
            PathBuf::from("/tmp/dist"),
            "the output directory must parse"
        );
    }

    /// Check the packager accepts the root CLI package selector.
    #[test]
    fn cli_accepts_the_root_cli_package() {
        let mut args = BASE_ARGS;
        args[2] = "whitaker";
        let cli = Cli::parse_from(args);
        assert_eq!(
            cli.package,
            PackageArg::Whitaker,
            "the root CLI package must parse"
        );
        assert_eq!(
            ReleaseBinary::from(cli.package),
            ReleaseBinary::Whitaker,
            "the root CLI selector must map to ReleaseBinary::Whitaker"
        );
    }

    /// Pin the `clap` value names so `--package` cannot drift from the crate
    /// names the archives and binstall tables use.
    #[test]
    fn package_arg_value_names_match_package_names() {
        for (arg, binary) in [
            (PackageArg::Whitaker, ReleaseBinary::Whitaker),
            (
                PackageArg::WhitakerInstaller,
                ReleaseBinary::WhitakerInstaller,
            ),
        ] {
            assert_eq!(
                arg.to_possible_value()
                    .expect("every variant is a value")
                    .get_name(),
                binary.package_name(),
                "the clap value name must equal the package name"
            );
        }
    }

    /// Check clap rejects a command missing any required option.
    #[rstest]
    #[case::missing_package("--package")]
    #[case::missing_crate_version("--crate-version")]
    #[case::missing_binary_path("--binary-path")]
    fn cli_rejects_missing_required_option(#[case] missing_option: &str) {
        let mut args = BASE_ARGS.to_vec();
        let option_index = args
            .iter()
            .position(|argument| *argument == missing_option)
            .expect("required option should be present in base arguments");
        args.drain(option_index..=option_index + 1);

        Cli::try_parse_from(args).expect_err("clap should reject a missing required option");
    }

    /// Check clap rejects a package selector outside the closed set.
    #[test]
    fn cli_rejects_an_unknown_package() {
        let mut args = BASE_ARGS;
        args[2] = "whitaker-cli";
        Cli::try_parse_from(args).expect_err("clap should reject an unknown --package value");
    }

    /// Check a missing binary is reported as `BinaryNotFound`.
    #[rstest]
    fn run_rejects_missing_binary() {
        let cli = Cli {
            package: PackageArg::WhitakerInstaller,
            crate_version: "0.2.1".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binary_path: PathBuf::from("/tmp/does-not-exist-xyz"),
            output_dir: std::env::temp_dir(),
        };
        let err = run(cli).expect_err("should fail with missing binary");
        assert!(
            matches!(
                err,
                CliError::Packaging(ReleasePackagingError::BinaryNotFound(_))
            ),
            "expected BinaryNotFound, got {err:?}"
        );
    }

    /// Check an escaping version is refused before the output directory exists.
    #[test]
    fn run_rejects_an_escaping_version() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let binary_path = temp_dir.path().join("whitaker");
        let dir = Dir::open_ambient_dir(temp_dir.path(), ambient_authority())
            .expect("open temp dir capability");
        dir.write("whitaker", b"fake binary").expect("write binary");
        let output_dir = temp_dir.path().join("dist");
        let cli = Cli {
            package: PackageArg::Whitaker,
            crate_version: "../0.4.0".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binary_path,
            output_dir: output_dir.clone(),
        };

        let error = run(cli).expect_err("an escaping version must be refused");

        assert!(
            matches!(&error, CliError::Version(source) if source.version == "../0.4.0"),
            "expected an invalid-version error, got {error:?}"
        );
        assert!(
            !output_dir.exists(),
            "the output directory must stay untouched"
        );
    }

    /// Check a non-UTF-8 path argument is refused before packaging.
    #[cfg(unix)]
    #[test]
    fn run_rejects_non_utf8_path() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};

        let invalid = OsString::from_vec(vec![0xff]);
        let cli = Cli {
            package: PackageArg::Whitaker,
            crate_version: "0.4.0".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binary_path: PathBuf::from(invalid),
            output_dir: PathBuf::from("dist"),
        };

        let error =
            run_with_stdout(cli, &mut Vec::new()).expect_err("a non-UTF-8 path must be refused");

        assert!(
            matches!(error, CliError::NonUtf8Path("--binary-path")),
            "expected NonUtf8Path for --binary-path, got {error:?}"
        );
    }

    /// Check a broken stdout is reported after packaging completes.
    #[test]
    fn run_reports_broken_stdout_after_packaging() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let binary_path = temp_dir.path().join("whitaker-installer");
        let dir = Dir::open_ambient_dir(temp_dir.path(), ambient_authority())
            .expect("open temp dir capability");
        dir.write("whitaker-installer", b"fake installer binary")
            .expect("write binary");
        let cli = Cli {
            package: PackageArg::WhitakerInstaller,
            crate_version: "0.2.9".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binary_path,
            output_dir: temp_dir.path().join("dist"),
        };

        let error = run_with_stdout(cli, &mut BrokenPipeWriter)
            .expect_err("broken stdout should fail the packaging command");

        assert!(
            matches!(
                error,
                CliError::Stdout(source) if source.kind() == std::io::ErrorKind::BrokenPipe
            ),
            "broken stdout must surface as CliError::Stdout with BrokenPipe"
        );
    }
}
