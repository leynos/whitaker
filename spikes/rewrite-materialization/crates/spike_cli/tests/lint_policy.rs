//! Keep the spike's lint policy at least as strict as the repository's.
//!
//! A standalone Cargo workspace inherits none of the root `[workspace.lints]`
//! tables, and — as `EP-M0` measured — Clippy reads a `clippy.toml` from the
//! crate's own directory rather than from a parent. So the spike must copy
//! both, and a copy can silently fall behind.
//!
//! This test is the guard. It reads the root manifest and `clippy.toml` and
//! the spike's, and fails when the root is tightened without the copy
//! following. It deliberately does not compare in the other direction: the
//! spike may be *stricter* than the root, because it adds
//! `disallowed-types`.

use std::{collections::BTreeMap, path::PathBuf};

use toml::Value;

/// Return the spike workspace root, found by walking up to the directory that
/// holds `fixtures/`.
///
/// A fixed ancestor count is fragile: it depends on where Cargo puts
/// `CARGO_MANIFEST_DIR` for an integration test, which is the package
/// directory, not the workspace. Walking to a marker is stable and says what
/// it means.
fn spike_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| candidate.join("fixtures").is_dir())
        .unwrap_or_else(|| panic!("no ancestor of the package holds a `fixtures/` directory"))
        .to_path_buf()
}

/// Return the repository root, found by walking up to the directory that holds
/// a `Cargo.toml` beside `spikes/`.
fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| {
            candidate.join("Cargo.toml").is_file() && candidate.join("spikes").is_dir()
        })
        .unwrap_or_else(|| panic!("no ancestor of the package is the repository root"))
        .to_path_buf()
}

/// Read and parse a TOML file.
fn parse(path: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read `{}`: {error}", path.display()));
    toml::from_str(&text)
        .unwrap_or_else(|error| panic!("cannot parse `{}`: {error}", path.display()))
}

/// Return the lint table at `table.key`, or an empty map.
fn lint_table(manifest: &Value, table: &str, key: &str) -> BTreeMap<String, String> {
    let mut levels = BTreeMap::new();
    let Some(section) = table
        .split('.')
        .try_fold(manifest, |value, segment| value.get(segment))
        .and_then(|value| value.get(key))
    else {
        return levels;
    };
    let Some(entries) = section.as_table() else {
        return levels;
    };
    for (name, value) in entries {
        // A lint may be a bare level (`"deny"`) or a table with a `level` key
        // and options (`{ level = "warn", priority = -1 }`).
        let level = match value {
            Value::String(level) => Some(level.clone()),
            Value::Table(options) => options
                .get("level")
                .and_then(Value::as_str)
                .map(String::from),
            _ => None,
        };
        if let Some(found) = level {
            levels.insert(name.clone(), found);
        }
    }
    levels
}

/// Rank a lint level so "at least as strict" is comparable.
fn strictness(level: &str) -> u8 {
    match level {
        "forbid" => 4,
        "deny" => 3,
        "warn" => 2,
        "allow" => 1,
        _ => 0,
    }
}

#[test]
fn the_spike_copies_every_root_clippy_lint_at_least_as_strictly() {
    let root = parse(&repository_root().join("Cargo.toml"));
    let spike = parse(&spike_root().join("Cargo.toml"));
    let root_levels = lint_table(&root, "workspace.lints", "clippy");
    assert!(
        !root_levels.is_empty(),
        "the root manifest must declare `[workspace.lints.clippy]`"
    );
    let copied = lint_table(&spike, "workspace.lints", "clippy");
    let mut regressions = Vec::new();
    for (lint, root_level) in &root_levels {
        match copied.get(lint) {
            None => regressions.push(format!("{lint} is missing (root: {root_level})")),
            Some(spike_level) if strictness(spike_level) < strictness(root_level) => {
                regressions.push(format!(
                    "{lint} is {spike_level} but the root requires {root_level}"
                ));
            }
            Some(_) => {}
        }
    }
    assert!(
        regressions.is_empty(),
        "the spike's Clippy policy must be at least as strict as the root's: {regressions:#?}"
    );
}

#[test]
fn the_spike_copies_every_root_rust_lint_at_least_as_strictly() {
    let root = parse(&repository_root().join("Cargo.toml"));
    let spike = parse(&spike_root().join("Cargo.toml"));
    let root_rust = lint_table(&root, "workspace.lints", "rust");
    let spike_rust = lint_table(&spike, "workspace.lints", "rust");
    let mut regressions = Vec::new();
    for (lint, root_level) in &root_rust {
        match spike_rust.get(lint) {
            None => regressions.push(format!("{lint} is missing (root: {root_level})")),
            Some(spike_level) if strictness(spike_level) < strictness(root_level) => {
                regressions.push(format!(
                    "{lint} is {spike_level} but the root requires {root_level}"
                ));
            }
            Some(_) => {}
        }
    }
    assert!(
        regressions.is_empty(),
        "the spike's Rust lint policy must be at least as strict as the root's: {regressions:#?}"
    );
}

#[test]
fn the_spike_copies_every_root_rustdoc_lint_at_least_as_strictly() {
    let root = parse(&repository_root().join("Cargo.toml"));
    let spike = parse(&spike_root().join("Cargo.toml"));
    let root_rustdoc = lint_table(&root, "workspace.lints", "rustdoc");
    let spike_rustdoc = lint_table(&spike, "workspace.lints", "rustdoc");
    let mut regressions = Vec::new();
    for (lint, root_level) in &root_rustdoc {
        match spike_rustdoc.get(lint) {
            None => regressions.push(format!("{lint} is missing (root: {root_level})")),
            Some(spike_level) if strictness(spike_level) < strictness(root_level) => {
                regressions.push(format!(
                    "{lint} is {spike_level} but the root requires {root_level}"
                ));
            }
            Some(_) => {}
        }
    }
    assert!(
        regressions.is_empty(),
        "the spike's rustdoc lint policy must be at least as strict as the root's: \
         {regressions:#?}"
    );
}

/// Return a `clippy.toml`'s numeric and boolean settings.
fn clippy_settings(path: &std::path::Path) -> BTreeMap<String, String> {
    let table = parse(path);
    let mut settings = BTreeMap::new();
    let Some(entries) = table.as_table() else {
        return settings;
    };
    for (key, value) in entries {
        let rendered = match value {
            Value::Integer(number) => Some(number.to_string()),
            Value::Boolean(flag) => Some(flag.to_string()),
            Value::String(text) => Some(text.clone()),
            _ => None,
        };
        if let Some(text) = rendered {
            settings.insert(key.clone(), text);
        }
    }
    settings
}

#[test]
fn the_spike_clippy_thresholds_equal_the_roots() {
    // A threshold that differs changes what the gate accepts, in either
    // direction, so equality is the right relation here rather than "at least
    // as strict".
    let root = clippy_settings(&repository_root().join("clippy.toml"));
    let spike = clippy_settings(&spike_root().join("clippy.toml"));
    assert!(
        !root.is_empty(),
        "the root `clippy.toml` must declare at least one setting"
    );
    let mut differences = Vec::new();
    for (key, root_value) in &root {
        match spike.get(key) {
            None => differences.push(format!("{key} is missing")),
            Some(spike_value) if spike_value != root_value => {
                differences.push(format!("{key} is {spike_value}, the root has {root_value}"));
            }
            Some(_) => {}
        }
    }
    assert!(
        differences.is_empty(),
        "the spike's Clippy thresholds must equal the root's: {differences:#?}"
    );
}

#[test]
fn the_spike_forbids_unordered_collections() {
    // The determinism gate's cheapest defence: a `HashMap` in spike code makes
    // output depend on a per-process seed.
    let text = std::fs::read_to_string(spike_root().join("clippy.toml"))
        .expect("the spike's clippy.toml must be readable");
    for forbidden in ["std::collections::HashMap", "std::collections::HashSet"] {
        assert!(
            text.contains(forbidden),
            "`clippy.toml` must make `{forbidden}` a disallowed type"
        );
    }
    assert!(
        text.contains("disallowed-types"),
        "the forbidden collections must be declared under `disallowed-types`"
    );
}
