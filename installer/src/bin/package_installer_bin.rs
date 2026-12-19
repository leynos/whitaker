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

use clap::Parser;
use thiserror::Error;
use whitaker_installer::{
    artefact::error::ArtefactError,
    output::write_stderr_line,
    release_binary::ReleaseBinary,
    release_packaging::{ReleasePackagingError, TargetTriple, package_release_binary},
    release_version::{InvalidReleaseVersion, ReleaseVersion},
};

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
    package: ReleaseBinary,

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
    let params = whitaker_installer::release_packaging::ReleasePackageParams {
        binary: cli.package,
        version: ReleaseVersion::try_from(cli.crate_version)?,
        target: TargetTriple::try_from(cli.target.as_str())?,
        binary_path: cli.binary_path,
        output_dir: cli.output_dir,
    };

    let output = package_release_binary(&params)?;
    writeln!(stdout, "Created {}", output.archive_path.display())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Tests for the release packaging command.

    use std::io::Write;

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

    #[test]
    fn cli_parses_all_required_args() {
        let cli = Cli::parse_from(BASE_ARGS);
        assert_eq!(cli.package, ReleaseBinary::WhitakerInstaller);
        assert_eq!(cli.crate_version, "0.2.1");
        assert_eq!(cli.target, "x86_64-unknown-linux-gnu");
        assert_eq!(cli.binary_path, PathBuf::from("/tmp/whitaker-installer"));
        assert_eq!(cli.output_dir, PathBuf::from("/tmp/dist"));
    }

    #[test]
    fn cli_accepts_the_root_cli_package() {
        let mut args = BASE_ARGS;
        args[2] = "whitaker";
        let cli = Cli::parse_from(args);
        assert_eq!(cli.package, ReleaseBinary::Whitaker);
    }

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

    #[test]
    fn cli_rejects_an_unknown_package() {
        let mut args = BASE_ARGS;
        args[2] = "whitaker-cli";
        Cli::try_parse_from(args).expect_err("clap should reject an unknown --package value");
    }

    #[rstest]
    fn run_rejects_missing_binary() {
        let cli = Cli {
            package: ReleaseBinary::WhitakerInstaller,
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

    #[test]
    fn run_rejects_an_escaping_version() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let binary_path = temp_dir.path().join("whitaker");
        std::fs::write(&binary_path, b"fake binary").expect("write binary");
        let output_dir = temp_dir.path().join("dist");
        let cli = Cli {
            package: ReleaseBinary::Whitaker,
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

    #[test]
    fn run_reports_broken_stdout_after_packaging() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let binary_path = temp_dir.path().join("whitaker-installer");
        std::fs::write(&binary_path, b"fake installer binary").expect("write binary");
        let cli = Cli {
            package: ReleaseBinary::WhitakerInstaller,
            crate_version: "0.2.9".to_owned(),
            target: "x86_64-unknown-linux-gnu".to_owned(),
            binary_path,
            output_dir: temp_dir.path().join("dist"),
        };

        let error = run_with_stdout(cli, &mut BrokenPipeWriter)
            .expect_err("broken stdout should fail the packaging command");

        assert!(matches!(
            error,
            CliError::Stdout(source) if source.kind() == std::io::ErrorKind::BrokenPipe
        ));
    }
}
