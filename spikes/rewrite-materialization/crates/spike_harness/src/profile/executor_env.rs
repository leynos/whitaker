//! Environment scrubbing, output sanitizing, and probe-package data for the
//! production command executor.
//!
//! Keeping these constants and helpers out of `executor.rs` keeps each file
//! within the repository's 400-line budget without moving any behaviour.

use super::{CANARY_PACKAGE, CONTROL_PACKAGE};

/// Environment variables a nested compile must not inherit.
///
/// Each entry is here because it changes which compiler runs, where output
/// goes, or how output is instrumented — none of which a fixture outcome may
/// depend on.
pub(super) const SCRUBBED: &[&str] = &[
    "CARGO",
    "RUSTUP_TOOLCHAIN",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "CARGO_INCREMENTAL",
    "CARGO_TARGET_DIR",
    "LLVM_PROFILE_FILE",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
];

/// The environment-variable prefixes a nested compile must not inherit.
const SCRUBBED_PREFIXES: &[&str] = &["CARGO_BUILD_", "CARGO_PROFILE_"];

/// The control package's source: a library every flag set must accept.
const CONTROL_SOURCE: &str = concat!(
    "//! A library every candidate flag set must accept.\n",
    "\n",
    "/// Doubles the input.\n",
    "pub const fn double(value: u32) -> u32 { value.saturating_mul(2) }\n",
);

/// The canary package's source: a conditional reborrow NLL rejects.
///
/// The shape is the one Polonius exists for. Under NLL the `else` branch's
/// mutable borrow is considered live across the `if`, so the whole function
/// fails with `E0499`; Polonius proves the branches disjoint and accepts it.
/// It is deliberately tiny so a failure cannot be attributed to anything else.
pub(super) const CANARY_SOURCE: &str = concat!(
    "//! A conditional map access that ordinary non-lexical lifetimes reject.\n",
    "\n",
    "use std::collections::BTreeMap;\n",
    "\n",
    "/// Returns the value for `key`, inserting the default when it is absent.\n",
    "///\n",
    "/// This is the Polonius canary: the `get_mut` scrutinee is borrowed\n",
    "/// mutably for `'a`, and the `None` arm borrows the map mutably again,\n",
    "/// so NLL rejects the second borrow. Polonius proves the arms disjoint\n",
    "/// and accepts the same code.\n",
    "pub fn entry_or_default<'a>(\n",
    "    map: &'a mut BTreeMap<u32, String>,\n",
    "    key: u32,\n",
    ") -> &'a mut String {\n",
    "    // The conditional borrow that NLL rejects: `get_mut` in the `Some`\n",
    "    // arm and `entry` in the `None` arm both borrow `map` mutably for\n",
    "    // `'a`, and NLL treats the whole `match` scrutinee as live across\n",
    "    // both. Polonius proves the arms disjoint.\n",
    "    match map.get_mut(&key) {\n",
    "        Some(value) => value,\n",
    "        None => map.entry(key).or_insert_with(String::new),\n",
    "    }\n",
    "}\n",
    "\n",
    "/// Keeps the crate's public surface exercised without a caller.\n",
    "pub fn demo() -> String {\n",
    "    let mut map = BTreeMap::new();\n",
    "    entry_or_default(&mut map, 1).clone()\n",
    "}\n",
);

/// Return the manifest text for a probe package named `name`.
pub(super) fn package_manifest(name: &str) -> String {
    format!(
        concat!(
            "[package]\n",
            "name = \"{name}\"\n",
            "version = \"0.0.0\"\n",
            "edition = \"2024\"\n",
            "publish = false\n",
            "\n",
            "[workspace]\n",
            "\n",
            "[dependencies]\n",
        ),
        name = name
    )
}

/// Return the probe packages' names, manifests, and sources.
pub(super) fn probe_packages() -> [(&'static str, String, &'static str); 2] {
    [
        (
            CONTROL_PACKAGE,
            package_manifest(CONTROL_PACKAGE),
            CONTROL_SOURCE,
        ),
        (
            CANARY_PACKAGE,
            package_manifest(CANARY_PACKAGE),
            CANARY_SOURCE,
        ),
    ]
}

/// Remove inherited variables that would change which compiler runs.
///
/// `inherited_names` is supplied by the composition root so the executor never
/// reads the process environment itself.
pub(super) fn scrub_environment(command: &mut std::process::Command, inherited_names: &[String]) {
    for name in SCRUBBED {
        command.env_remove(name);
    }
    for name in inherited_names {
        if SCRUBBED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            command.env_remove(name);
        }
    }
}

/// Return `bytes` as text with `root` and ANSI colour escapes removed.
pub(super) fn sanitize_output(bytes: &[u8], root: &str) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\u{1b}' {
            skip_csi(&mut chars);
            continue;
        }
        plain.push(character);
    }
    plain
        .replace(&format!("{root}/"), "")
        .replace(&format!("{root}\\"), "")
        .replace(root, "")
}

/// Skip a CSI sequence after its `ESC`: `[` through the final byte in `@..=~`.
fn skip_csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    if chars.peek() != Some(&'[') {
        return;
    }
    let _introducer = chars.next();
    for next in chars.by_ref() {
        if ('@'..='~').contains(&next) {
            break;
        }
    }
}
