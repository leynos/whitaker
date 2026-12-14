//! Choosing the toolchain an installer release builds with.

use std::io::Write;

use camino::Utf8Path;

use crate::{
    cli::InstallArgs,
    clippy_snapshot::embedded_manifest,
    error::Result,
    output::write_stderr_line,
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

/// Describe a clone that has moved to a newer toolchain than this installer.
///
/// With neither `--toolchain` nor `--suite-version`, the sources are the
/// default-branch tip while the compiler is this installer's own generation.
/// Once the tip moves its pin on, a source build with the older compiler can
/// fail deep inside the build. The warning names the mismatch and both ways
/// out before that happens. Returns `None` when the clone names no channel or
/// names the same one.
pub(super) fn generation_skew_warning(
    workspace_root: &Utf8Path,
    installer_channel: &str,
) -> Option<String> {
    let clone = Toolchain::detect(workspace_root).ok()?;
    (clone.channel() != installer_channel).then(|| {
        format!(
            "Warning: the Whitaker clone pins {clone_channel}, but this installer builds with \
             {installer_channel}. A source build of the default-branch tip may fail. Pass \
             --suite-version with a release matching this installer, or install a newer \
             whitaker-installer.",
            clone_channel = clone.channel(),
        )
    })
}

/// Warn before a default-branch source build whose sources outrun the compiler.
///
/// Only a build with neither `--toolchain` nor `--suite-version` follows the
/// default-branch tip, so only that build can meet a newer pin than its own.
pub(super) fn warn_on_generation_skew(
    args: &InstallArgs,
    workspace_root: &Utf8Path,
    toolchain: &Toolchain,
    stderr: &mut dyn Write,
) {
    if !follows_the_tip(args) {
        return;
    }
    if let Some(warning) = generation_skew_warning(workspace_root, toolchain.channel()) {
        write_stderr_line(stderr, warning);
    }
}

/// Whether the build takes the default-branch tip with the installer's own
/// toolchain, rather than a pinned suite or an explicit channel.
const fn follows_the_tip(args: &InstallArgs) -> bool {
    args.toolchain.is_none() && args.suite_version.is_none()
}
