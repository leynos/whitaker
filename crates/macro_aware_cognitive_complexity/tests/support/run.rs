//! Nested `cargo dylint` runs, and diagnostic parsing.
//!
//! The run captures a JSON message stream rather than relying on exit status.

use std::{
    path::Path,
    process::{Command, Output},
};

use anyhow::Context as _;
use camino::Utf8Path;
use serde_json::Value;

use super::cargo::pinned_toolchain;

/// The diagnostic code this crate emits.
pub(crate) const LINT_CODE: &str = "macro_aware_cognitive_complexity";
/// The phrase the lint places immediately before the reported score.
pub(crate) const SCORE_MARKER: &str = "cognitive complexity of ";

/// Captured output of one lint invocation.
pub(crate) struct RawRun {
    /// Whether the command exited successfully.
    pub(crate) is_success: bool,
    /// The raw JSON message stream.
    pub(crate) stdout: Vec<u8>,
    /// The rendered standard-error text.
    pub(crate) stderr: String,
}

impl RawRun {
    /// Capture one finished command's status and streams.
    pub(crate) fn from_output(output: Output) -> Self {
        Self {
            is_success: output.status.success(),
            stdout: output.stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

/// Run this lint through `cargo dylint` and capture its JSON stream.
///
/// `DYLINT_RUSTFLAGS=-D warnings` denies each finding, so a diagnostic makes
/// the command fail while the JSON stream stays complete. `DYLINT_LOCALE` is
/// pinned to `en-GB` on the child only: a developer environment set to `cy` or
/// `gd` would otherwise render a translated message that the score parser
/// cannot read, because only the English text carries the score marker.
///
/// # Errors
///
/// Return an error when the pinned toolchain cannot be determined, which
/// happens before Cargo starts, or when Cargo cannot be spawned.
pub(crate) fn run_whitaker(
    fixture: &Path,
    target_dir: &Utf8Path,
    library_dir: &Utf8Path,
) -> anyhow::Result<RawRun> {
    let output = Command::new("cargo")
        .args(["dylint", "--all", "--", "--message-format", "json"])
        .current_dir(fixture)
        // Offline: the fixture's dependencies are already in the shared cache.
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", target_dir)
        .env("DYLINT_LIBRARY_PATH", library_dir)
        .env("DYLINT_RUSTFLAGS", "-D warnings")
        .env("DYLINT_LOCALE", "en-GB")
        .env("RUSTUP_TOOLCHAIN", pinned_toolchain()?)
        .env_remove("RUSTFLAGS")
        .output()
        .context("failed to execute cargo dylint")?;
    Ok(RawRun::from_output(output))
}

/// Return the `compiler-message` values from a captured cargo JSON stream.
///
/// Non-JSON lines are skipped because Cargo may interleave plain text.
pub(crate) fn compiler_messages(raw: &RawRun) -> Vec<Value> {
    raw.stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .filter(|message| message.get("reason").and_then(Value::as_str) == Some("compiler-message"))
        .collect()
}

/// Read the leading digits after `"cognitive complexity of "`.
///
/// Absent digits yield `None` so a message-format change fails loudly rather
/// than silently scoring zero.
pub(crate) fn parse_score(message_text: &str) -> Option<u64> {
    let (_, rest) = message_text.split_once(SCORE_MARKER)?;
    let digit_count = rest.bytes().take_while(u8::is_ascii_digit).count();
    rest.get(..digit_count)?.parse().ok()
}
