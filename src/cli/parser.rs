//! Parses localized Whitaker commands and extracts shared root options.

use std::ffi::{OsStr, OsString};

use clap::{CommandFactory, Parser, Subcommand as ClapSubcommand};
use ortho_config::{LocalizedParse as _, Localizer};
use whitaker_installer::cli::{InstallArgs, ListArgs};

use super::check::CheckArgs;
use crate::diagnostics::DiagnosticSettings;

/// Parsed root command and the common options consumed before dispatch.
#[derive(Debug)]
pub struct Cli {
    /// Quiet-mode option shared by Whitaker commands.
    pub quiet: bool,
    /// Verbosity count shared by Whitaker commands.
    pub verbosity: u8,
    /// Required root subcommand.
    pub command: Command,
}

/// Commands owned by the root Whitaker executable.
#[derive(Debug, ClapSubcommand)]
pub enum Command {
    /// Install or repair Whitaker dependencies and lint libraries.
    Install(InstallArgs),
    /// Show installed lints and bundle metadata.
    Ls(ListArgs),
    /// Lint the current package with the Whitaker suite.
    Check(CheckArgs),
}

/// Clap parser for the subcommand surface.
#[derive(Debug, Parser)]
#[command(
    name = "whitaker",
    version,
    about = "Install and inspect Whitaker lint libraries",
    after_help = concat!(
        "Global options accepted before or after a subcommand:\n",
        "  -q, --quiet\n",
        "  -v, --verbose...",
    )
)]
struct ParsedCli {
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    /// Parses arguments with localized command metadata and clap errors.
    ///
    /// Shared quiet and verbose options are extracted before clap parses the
    /// selected command. The installer argument type remains the single source
    /// of truth for its option values and conflicts.
    ///
    /// # Examples
    ///
    /// ```
    /// use ortho_config::NoOpLocalizer;
    /// use whitaker::cli::{Cli, Command};
    ///
    /// let cli =
    ///     Cli::try_parse_localized_from(["whitaker", "install", "--dry-run"], &NoOpLocalizer::new())?;
    /// assert!(matches!(cli.command, Command::Install(_)));
    /// # Ok::<(), clap::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a clap error for invalid options or invalid combinations.
    pub fn try_parse_localized_from<I, T>(
        arguments: I,
        localizer: &dyn Localizer,
    ) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let raw: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
        let (parsed_arguments, quiet, verbosity) = extract_global_options(raw.clone());
        let parsed = ParsedCli::try_parse_localized_from(parsed_arguments, localizer)?;
        if matches!(&parsed.command, Command::Install(_))
            && let (Some(program), Some(install_index)) = (
                raw.first(),
                raw.iter()
                    .enumerate()
                    .skip(1)
                    .find_map(|(index, argument)| {
                        (argument == OsStr::new("install")).then_some(index)
                    }),
            )
        {
            // Keep the installer parser authoritative for value boundaries
            // and repeated flags instead of duplicating its option rules.
            let mut install_arguments = Vec::with_capacity(raw.len() - install_index);
            install_arguments.push(program.clone());
            install_arguments.extend(raw.iter().skip(install_index + 1).cloned());
            InstallArgs::try_parse_localized_from(install_arguments, localizer)?;
        }
        if quiet && verbosity > 0 {
            return Err(ParsedCli::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                "the argument '--quiet' cannot be used with '--verbose'",
            ));
        }
        // Dylint always passes its own `--target-dir` to `cargo check`, and
        // Cargo refuses a second one, so accepting the option would start a run
        // that cannot succeed. Refuse it here with the reason.
        if let Command::Check(check) = &parsed.command
            && check.cargo.target_dir.is_some()
        {
            return Err(ParsedCli::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                concat!(
                    "`--target-dir` is not supported by `whitaker check`: ",
                    "Dylint injects its own target directory and Cargo ",
                    "rejects a second one",
                ),
            ));
        }
        Ok(Self {
            quiet,
            verbosity,
            command: parsed.command,
        })
    }

    /// Returns install arguments with the shared root options applied.
    ///
    /// # Examples
    ///
    /// ```
    /// use ortho_config::NoOpLocalizer;
    /// use whitaker::cli::Cli;
    /// use whitaker_installer::cli::InstallArgs;
    ///
    /// let cli = Cli::try_parse_localized_from(
    ///     ["whitaker", "-v", "install", "--dry-run"],
    ///     &NoOpLocalizer::new(),
    /// )?;
    /// let arguments = cli.install_arguments(&InstallArgs::default());
    /// assert_eq!(arguments.verbosity, 1);
    /// # Ok::<(), clap::Error>(())
    /// ```
    #[must_use]
    pub fn install_arguments(&self, parsed_arguments: &InstallArgs) -> InstallArgs {
        let mut arguments = parsed_arguments.clone();
        arguments.quiet = self.quiet;
        arguments.verbosity = self.verbosity;
        arguments
    }

    /// Returns the diagnostic policy the shared root options selected.
    ///
    /// A command that provisions on the caller's behalf — `check` does — needs
    /// these values as data, because the installer it drives decides how much
    /// progress to print from them.
    ///
    /// # Examples
    ///
    /// ```
    /// use ortho_config::NoOpLocalizer;
    /// use whitaker::cli::Cli;
    ///
    /// let cli = Cli::try_parse_localized_from(
    ///     ["whitaker", "-q", "check", "--no-install"],
    ///     &NoOpLocalizer::new(),
    /// )?;
    /// let settings = cli.diagnostic_settings();
    /// assert!(settings.quiet, "-q must reach a command that installs");
    /// assert_eq!(settings.verbosity, 0, "-q means no verbosity");
    /// # Ok::<(), clap::Error>(())
    /// ```
    #[must_use]
    pub const fn diagnostic_settings(&self) -> DiagnosticSettings {
        DiagnosticSettings {
            quiet: self.quiet,
            verbosity: self.verbosity,
        }
    }
}

/// Resolve the diagnostic policy from the global flags in `arguments`.
///
/// Diagnostics are configured before routing, because the forwarded Dylint
/// route never reaches the clap parser and still honours `-q` and `-v`.
///
/// # Examples
///
/// ```
/// use whitaker::cli::diagnostic_settings;
///
/// let settings = diagnostic_settings(&["whitaker".into(), "-vv".into(), "--all".into()]);
/// assert_eq!(settings.verbosity, 2);
/// assert!(!settings.quiet);
/// ```
#[must_use]
pub fn diagnostic_settings(arguments: &[OsString]) -> DiagnosticSettings {
    let (_, quiet, verbosity) = extract_global_options(arguments.to_vec());
    DiagnosticSettings { quiet, verbosity }
}

#[derive(Debug, Clone, Copy)]
enum CommonOption {
    Quiet,
    Verbose(u8),
    QuietAndVerbose(u8),
}

/// Keeps argv[0], then extracts shared flags until the `--` delimiter.
///
/// Quiet and verbose flags are accepted anywhere before `--`.
fn extract_global_options(arguments: Vec<OsString>) -> (Vec<OsString>, bool, u8) {
    let mut parsed_arguments = Vec::with_capacity(arguments.len());
    let mut quiet = false;
    let mut verbosity = 0_u8;
    let mut shared_options_are_enabled = true;
    for (index, argument) in arguments.into_iter().enumerate() {
        if index == 0 {
            parsed_arguments.push(argument);
            continue;
        }
        if argument == OsStr::new("--") {
            shared_options_are_enabled = false;
            parsed_arguments.push(argument);
            continue;
        }
        if !shared_options_are_enabled {
            parsed_arguments.push(argument);
            continue;
        }
        match common_option(&argument) {
            Some((CommonOption::Quiet, remainder)) => {
                quiet = true;
                parsed_arguments.extend(remainder);
            }
            Some((CommonOption::Verbose(count), remainder)) => {
                verbosity = verbosity.saturating_add(count);
                parsed_arguments.extend(remainder);
            }
            Some((CommonOption::QuietAndVerbose(count), remainder)) => {
                quiet = true;
                verbosity = verbosity.saturating_add(count);
                parsed_arguments.extend(remainder);
            }
            None => parsed_arguments.push(argument),
        }
    }
    (parsed_arguments, quiet, verbosity)
}

/// Recognizes a quiet or verbose flag, including supported short clusters.
fn common_option(argument: &OsStr) -> Option<(CommonOption, Option<OsString>)> {
    match argument.to_str()? {
        "-q" | "--quiet" => Some((CommonOption::Quiet, None)),
        "-v" | "--verbose" | "--verbosity" => Some((CommonOption::Verbose(1), None)),
        value => common_short_cluster(value).map(|(option, remainder)| {
            (
                option,
                remainder.map(|suffix| OsString::from(format!("-{suffix}"))),
            )
        }),
    }
}

/// Reports whether a short cluster contains only shared options.
pub(super) fn is_common_cluster(value: &str) -> bool {
    let Some(short_options) = value.strip_prefix('-') else {
        return false;
    };
    short_options.len() > 1
        && short_options
            .chars()
            .all(|option| matches!(option, 'q' | 'v'))
}

/// Extracts shared flags from a Cargo short-option cluster.
///
/// Cargo lets a cluster mix boolean flags, so `-vrv` means `-v -r -v`. Every
/// shared `q` and `v` is read wherever it appears, and the remaining letters
/// are handed to clap in their original order as one cluster: `-vrv` becomes
/// `-r` with two verbosity steps. A value-taking option — `-j`, `-l`, `-t`,
/// `-p` or `-F` — keeps everything from itself onward verbatim, so `-vFcli`
/// still reaches clap as `-Fcli` with its value attached. Any other letter
/// makes the whole argument clap's to reject, so an unknown option is reported
/// once with the spelling the caller used.
fn common_short_cluster(value: &str) -> Option<(CommonOption, Option<String>)> {
    let short_options = value.strip_prefix('-')?;
    if short_options.starts_with('-') {
        return None;
    }
    let mut quiet = false;
    let mut verbosity = 0_u8;
    let mut remainder = String::new();
    for (index, option) in short_options.char_indices() {
        match option {
            'q' => quiet = true,
            'v' => verbosity = verbosity.saturating_add(1),
            // A boolean flag `check` declares: clap parses it from the
            // remainder, so it is kept rather than read here.
            'r' => remainder.push(option),
            'j' | 'l' | 't' | 'p' | 'F' => {
                // Keep the value-bearing option and everything attached to it.
                remainder.push_str(short_options.get(index..).unwrap_or_default());
                break;
            }
            _ => return None,
        }
    }
    if !quiet && verbosity == 0 {
        // Nothing shared was present, so the argument is not ours to rewrite.
        return None;
    }
    let common_option = match (quiet, verbosity) {
        (true, 0) => CommonOption::Quiet,
        (false, count) => CommonOption::Verbose(count),
        (true, count) => CommonOption::QuietAndVerbose(count),
    };
    let clap_remainder = (!remainder.is_empty()).then_some(remainder);
    Some((common_option, clap_remainder))
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
