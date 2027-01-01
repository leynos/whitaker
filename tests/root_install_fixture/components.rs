//! The toolchain components an install needs, checked before it runs.
//!
//! `whitaker install` runs `rustup component add` for these components, which
//! does nothing when they are present. The fixture shares the host's rustup
//! home and blocks downloads, so with one missing the install would stop at a
//! refused connection. This check names the component and the remedy instead.

use std::process::Command;

/// The components the installer adds to its toolchain.
const REQUIRED: [&str; 3] = ["rust-src", "rustc-dev", "llvm-tools-preview"];

/// Fail unless `channel` has every component the install would add.
///
/// # Errors
///
/// Returns the missing components and the command that adds them, or a
/// description of the failed `rustup` query.
pub fn require_components(channel: &str) -> Result<(), String> {
    let output = Command::new("rustup")
        .args(["component", "list", "--installed", "--toolchain", channel])
        .env("RUSTUP_AUTO_INSTALL", "0")
        .output()
        .map_err(|error| format!("rustup should list the components of {channel}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "rustup should list the components of {channel}, stderr:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let missing = missing_components(&String::from_utf8_lossy(&output.stdout));
    if missing.is_empty() {
        return Ok(());
    }
    let names = missing.join(" ");
    Err(format!(
        "toolchain {channel} lacks {names}, and this test does not download components; run: \
         rustup component add --toolchain {channel} {names}"
    ))
}

/// Name the required components that rustup's list of installed ones omits.
fn missing_components(installed: &str) -> Vec<&'static str> {
    REQUIRED
        .into_iter()
        .filter(|name| {
            !installed
                .lines()
                .any(|line| is_component(line.trim(), name))
        })
        .collect()
}

/// Report whether a listed entry is `name`, with or without a target suffix.
///
/// rustup lists `llvm-tools-preview` as `llvm-tools`, so the comparison leaves
/// the `-preview` suffix out.
fn is_component(entry: &str, name: &str) -> bool {
    let stem = name.strip_suffix("-preview").unwrap_or(name);
    entry
        .strip_prefix(stem)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

#[cfg(test)]
mod tests {
    //! Test how rustup's component list is matched against the required names.

    use super::missing_components;

    /// The list rustup prints for a complete toolchain satisfies the check.
    #[test]
    fn a_complete_toolchain_lacks_nothing() {
        let installed = [
            "llvm-tools-x86_64-unknown-linux-gnu",
            "rust-src",
            "rustc-x86_64-unknown-linux-gnu",
            "rustc-dev-x86_64-unknown-linux-gnu",
        ];

        assert!(missing_components(&installed.join("\n")).is_empty());
    }

    /// `rustc` alone does not count as `rustc-dev`.
    #[test]
    fn a_missing_component_is_named() {
        let installed = [
            "llvm-tools-preview-x86_64-pc-windows-msvc",
            "rust-src",
            "rustc-x86_64-pc-windows-msvc",
        ];

        assert_eq!(missing_components(&installed.join("\n")), ["rustc-dev"]);
    }
}
