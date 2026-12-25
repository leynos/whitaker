//! The fresh-consumer canary: a downstream program that uses the public API.
//!
//! The check builds and runs it. It names the install entry point, so all of
//! its dependencies are linked, and does not call it, because an installation
//! would change the host.

use std::io::Write;

use whitaker_installer::{cli::Cli, error::Result, orchestration, toolchain};

/// Name the install entry point and parse a toolchain file.
fn main() {
    let run: fn(&Cli, &mut dyn Write, &mut dyn Write) -> Result<()> = orchestration::run;
    let _ = run;

    let channel = toolchain::parse_toolchain_channel("[toolchain]\nchannel = \"stable\"\n");
    assert_eq!(
        channel.ok().as_deref(),
        Some("stable"),
        "the parsed channel"
    );
}
