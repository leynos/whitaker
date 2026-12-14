//! Choosing the toolchain an installer release builds with.

use std::io::Write;

use camino::{Utf8Path, Utf8PathBuf};

use crate::{
    cli::InstallArgs,
    clippy_snapshot::embedded_manifest,
    crate_name::CrateName,
    error::{InstallerError, Result},
    pipeline::{PipelineContext, perform_build, stage_libraries},
    toolchain::Toolchain,
};

/// Resolve the toolchain this installer release was built for.
///
/// The channel comes from the Clippy snapshot manifest compiled into the
/// installer, not from `rust-toolchain.toml` in the clone of the default
/// branch. The clone moves whenever the repository's pin does, so reading it
/// made every installed installer follow the tip: a pin move on the default
/// branch changed which toolchain, prebuilt manifest and Clippy snapshot each
/// existing release asked for. An installer release now defines its
/// generation. An explicit `--toolchain` still wins.
pub(super) fn resolve_toolchain(
    workspace_root: &Utf8Path,
    override_channel: Option<&str>,
) -> Result<Toolchain> {
    let channel = match override_channel {
        Some(channel) => channel,
        None => embedded_manifest()?.toolchain.as_str(),
    };
    Ok(Toolchain::with_override(workspace_root, channel))
}

/// Find the channel a clone pins when it differs from the installer's own.
///
/// With neither `--toolchain` nor `--suite-version`, the sources are the
/// default-branch tip while the compiler is this installer's own generation.
/// Once the tip moves its pin on, a source build with the older compiler fails
/// deep inside the build. Returns `Ok(None)` when the clone names no channel or
/// names the same one.
///
/// # Errors
///
/// Returns the detection error when the clone's `rust-toolchain.toml` exists
/// but cannot be read or parsed: the installer cannot tell whether the sources
/// match, and says so rather than building blind.
pub(super) fn clone_pin_differing_from(
    workspace_root: &Utf8Path,
    installer_channel: &str,
) -> Result<Option<String>> {
    match Toolchain::detect(workspace_root) {
        Ok(clone) if clone.channel() != installer_channel => Ok(Some(clone.channel().to_owned())),
        Ok(_) | Err(InstallerError::ToolchainFileNotFound { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Refuse a default-branch source build whose sources outrun the compiler.
///
/// Prebuilt installation is tried first and is unaffected: the release serves
/// the generation each installer asks for. Only a source build has to compile
/// the clone, and only one with neither `--toolchain` nor `--suite-version`
/// follows the default-branch tip with the installer's own toolchain. That
/// build stops here with the mismatch named, instead of failing in the
/// compiler after minutes of work.
///
/// # Errors
///
/// Returns [`InstallerError::ToolchainDetection`] when the clone pins
/// another channel, or the detection error when its pin cannot be read.
fn refuse_skewed_source_build(
    args: &InstallArgs,
    workspace_root: &Utf8Path,
    toolchain: &Toolchain,
) -> Result<()> {
    if !follows_the_tip(args) {
        return Ok(());
    }
    clone_pin_differing_from(workspace_root, toolchain.channel())?.map_or(Ok(()), |clone| {
        Err(InstallerError::ToolchainDetection {
            reason: format!(
                "the Whitaker clone pins {clone}, but this installer builds with {installer}; \
                 pass --suite-version with a release that matches this installer, pass \
                 --toolchain {clone} to build with the clone's toolchain, or install a newer \
                 whitaker-installer",
                installer = toolchain.channel(),
            ),
        })
    })
}

/// Build the requested crates from source and stage them.
///
/// The generation guard runs before the context that `perform_build` needs can
/// exist, and this function is the only place that builds one, so no source
/// build can compile a skewed clone.
///
/// # Errors
///
/// Returns the error [`refuse_skewed_source_build`] raises, or any build or
/// staging error.
pub(super) fn build_from_source(
    args: &InstallArgs,
    inputs: &SourceBuild<'_>,
    stderr: &mut dyn Write,
) -> Result<Utf8PathBuf> {
    let context = source_build_context(args, inputs)?;
    let results = perform_build(&context, inputs.requested_crates, stderr)?;
    stage_libraries(&context, &results, stderr)
}

/// What a source build compiles and where it stages the result.
pub(super) struct SourceBuild<'a> {
    pub(super) workspace_root: &'a Utf8Path,
    pub(super) toolchain: &'a Toolchain,
    pub(super) target_dir: &'a Utf8Path,
    pub(super) requested_crates: &'a [CrateName],
}

/// Describe the source build, once nothing stands in its way.
pub(super) fn source_build_context<'a>(
    args: &InstallArgs,
    inputs: &SourceBuild<'a>,
) -> Result<PipelineContext<'a>> {
    refuse_skewed_source_build(args, inputs.workspace_root, inputs.toolchain)?;
    Ok(PipelineContext {
        workspace_root: inputs.workspace_root,
        toolchain: inputs.toolchain,
        target_dir: inputs.target_dir,
        jobs: args.jobs,
        verbosity: args.verbosity,
        experimental: args.lint_selection.experimental,
        quiet: args.quiet,
    })
}

/// Whether the build takes the default-branch tip with the installer's own
/// toolchain, rather than a pinned suite or an explicit channel.
const fn follows_the_tip(args: &InstallArgs) -> bool {
    args.toolchain.is_none() && args.suite_version.is_none()
}
