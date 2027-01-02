//! Enforce the spike's package dependency direction.
//!
//! ADR 0007 §Migration plan requires each backend to be implemented without
//! importing the other's library, and decision `D2` of the plan turns that into a
//! package graph. Cargo enforces the parts that matter at build time — a
//! backend package that names `spike_plan` simply would not compile — but the
//! rules this test checks are the ones Cargo permits and the plan forbids:
//! a backend reaching the harness, or either candidate library appearing in
//! the graph at all.
//!
//! Reading the manifests directly is deliberate. A `cargo tree` invocation
//! would build the workspace, which is far too slow for a guard that must run
//! on every gate.

#![expect(
    clippy::expect_used,
    reason = "test-binary fixtures construct literal paths and compile-time constants"
)]

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use toml::Value;

/// The spike's package directory.
fn crates_root() -> PathBuf { spike_root().join("crates") }

/// The spike's workspace root, found by walking up to `fixtures/` rather than
/// a fixed ancestor count that would depend on where Cargo puts the manifest.
fn spike_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| candidate.join("fixtures").is_dir())
        .unwrap_or_else(|| panic!("no ancestor of the package holds a `fixtures/` directory"))
        .to_path_buf()
}

/// The dependency table names Cargo reads at top level and under `target`.
const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// One package's declared dependency package names, from every dependency table.
///
/// Cargo reads `dependencies`, `dev-dependencies`, and `build-dependencies`
/// both at the top level and under each `[target.<cfg>]` table. A dependency
/// can also be renamed with `package = "..."`, and can inherit from the
/// workspace table with `workspace = true`; the guard resolves both to the
/// real package name so an alias cannot hide a forbidden package.
fn dependencies(manifest: &Value, workspace: &Value) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    collect_dependency_tables(manifest, workspace, &mut names);
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        for target in targets.values() {
            collect_dependency_tables(target, workspace, &mut names);
        }
    }
    names
}

/// Resolve every dependency in the tables directly under `table` to its
/// package name and insert it into `names`.
fn collect_dependency_tables(table: &Value, workspace: &Value, names: &mut BTreeSet<String>) {
    for dependency_table in DEPENDENCY_TABLES {
        if let Some(entries) = table.get(dependency_table).and_then(Value::as_table) {
            for (key, spec) in entries {
                names.insert(resolve_package_name(key, spec, workspace));
            }
        }
    }
}

/// Resolve one dependency entry to the package it brings into the graph.
///
/// `package` renames the dependency, and `workspace = true` takes the entry
/// from `[workspace.dependencies]`; that entry can rename it again.
fn resolve_package_name(key: &str, spec: &Value, workspace: &Value) -> String {
    if let Some(renamed) = spec.get("package").and_then(Value::as_str) {
        return String::from(renamed);
    }
    let inherited = spec
        .get("workspace")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if inherited
        && let Some(renamed) = workspace
            .get("dependencies")
            .and_then(|deps| deps.get(key))
            .and_then(|entry| entry.get("package"))
            .and_then(Value::as_str)
    {
        return String::from(renamed);
    }
    String::from(key)
}

/// Read every package manifest under `crates/`, keyed by package name.
fn packages() -> BTreeMap<String, BTreeSet<String>> {
    let mut packages = BTreeMap::new();
    let workspace = workspace_dependencies();
    let entries = std::fs::read_dir(crates_root()).expect("the crates directory must be readable");
    for entry in entries {
        let crate_entry =
            entry.unwrap_or_else(|error| panic!("a crate directory must be readable: {error}"));
        let manifest_path = crate_entry.path().join("Cargo.toml");
        if !manifest_path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&manifest_path)
            .unwrap_or_else(|error| panic!("cannot read `{}`: {error}", manifest_path.display()));
        let manifest: Value = toml::from_str(&text)
            .unwrap_or_else(|error| panic!("cannot parse `{}`: {error}", manifest_path.display()));
        let Some(package_name) = manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        packages.insert(
            String::from(package_name),
            dependencies(&manifest, &workspace),
        );
    }
    packages
}

/// The spike workspace's `[workspace]` table, for inherited dependencies.
fn workspace_dependencies() -> Value {
    let text = std::fs::read_to_string(spike_root().join("Cargo.toml"))
        .expect("the spike manifest must be readable");
    let manifest: Value = toml::from_str(&text).expect("the spike manifest must parse");
    let workspace = manifest.get("workspace").cloned();
    workspace.unwrap_or_else(|| Value::Table(toml::Table::new()))
}

/// Wrap one backend package's dependency set in a package graph.
fn graph(dependencies: BTreeSet<String>) -> BTreeMap<String, BTreeSet<String>> {
    BTreeMap::from([(String::from("spike_test_backends"), dependencies)])
}

#[test]
fn a_target_specific_dependency_is_inspected() {
    // Cargo accepts a dependency under `[target.<cfg>.dependencies]`, and the
    // guard must see it; otherwise a target-gated backend or candidate
    // dependency would pass the graph check.
    let manifest: Value = toml::from_str(
        r#"
[package]
name = "spike_test_backends"
version = "0.1.0"

[target.'cfg(unix)'.dependencies]
spike_plan = "0.1.0"
ast-grep-core = "0.1.0"

[target.'cfg(windows)'.dev-dependencies]
ra_ap_syntax = "0.1.0"
"#,
    )
    .expect("the test manifest must parse");
    let dependencies = dependencies(&manifest, &workspace_dependencies());
    for expected in ["spike_plan", "ast-grep-core", "ra_ap_syntax"] {
        assert!(
            dependencies.contains(expected),
            "the guard must inspect target-specific dependency `{expected}`, got {dependencies:?}"
        );
    }
    let package_graph = graph(dependencies);
    assert_eq!(
        forbidden_reaches(&package_graph).len(),
        1,
        "a target-specific backend reach must fail the graph rule"
    );
    assert_eq!(
        candidate_reaches(&package_graph).len(),
        2,
        "a target-specific candidate dependency must be visible to the candidate check"
    );
}

#[test]
fn a_dependency_alias_is_resolved_to_its_package() {
    // Cargo lets a dependency be renamed with `package = "..."` and lets a
    // package inherit a renamed entry from `[workspace.dependencies]`. The
    // guard must see the real package name in both cases, or an alias would
    // evade the backend-reach and candidate-library checks.
    let manifest: Value = toml::from_str(
        r#"
[package]
name = "spike_test_backends"
version = "0.1.0"

[dependencies]
plan_alias = { package = "spike_plan", version = "0.1.0" }
candidate_alias = { package = "ast-grep-core", version = "0.1.0" }
ra_alias = { workspace = true }

[target.'cfg(unix)'.dependencies]
kernel_alias = { package = "spike_harness", version = "0.1.0" }
"#,
    )
    .expect("the test manifest must parse");
    let workspace_manifest: Value = toml::from_str(
        r#"
[workspace.dependencies]
ra_alias = { package = "ra_ap_syntax", version = "0.1.0" }
"#,
    )
    .expect("the test workspace must parse");
    let workspace = workspace_manifest
        .get("workspace")
        .expect("the test workspace table must exist");
    let dependencies = dependencies(&manifest, workspace);
    for expected in [
        "spike_plan",
        "spike_harness",
        "ast-grep-core",
        "ra_ap_syntax",
    ] {
        assert!(
            dependencies.contains(expected),
            "the guard must resolve alias `{expected}`, got {dependencies:?}"
        );
    }
    let package_graph = graph(dependencies);
    let offenders = forbidden_reaches(&package_graph);
    assert_eq!(
        offenders.len(),
        2,
        "both top-level and target aliases must trip the backend-reach rule, got {offenders:?}"
    );
    assert_eq!(
        candidate_reaches(&package_graph).len(),
        2,
        "both alias forms must be visible to the candidate check"
    );
}

#[test]
fn every_spike_package_is_present() {
    let declared: BTreeSet<String> = packages().into_keys().collect();
    let required: BTreeSet<String> = [
        "spike_cli",
        "spike_contract",
        "spike_harness",
        "spike_plan",
        "spike_test_backends",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(
        declared, required,
        "the spike must hold exactly its five packages"
    );
}

/// The spike-owned dependencies in one package's dependency set.
fn spike_only(dependencies: &BTreeSet<String>) -> BTreeSet<&String> {
    dependencies
        .iter()
        .filter(|name| name.starts_with("spike_"))
        .collect()
}

#[test]
fn the_contract_depends_on_no_spike_package() {
    let packages = packages();
    let contract = packages
        .get("spike_contract")
        .expect("spike_contract must exist");
    let spike_dependencies: Vec<&String> = spike_only(contract).into_iter().collect();
    assert!(
        spike_dependencies.is_empty(),
        "spike_contract must depend on no spike package, got {spike_dependencies:?}"
    );
}

#[test]
fn the_kernel_depends_only_on_the_contract() {
    let packages = packages();
    let kernel = packages.get("spike_plan").expect("spike_plan must exist");
    let spike_dependencies: BTreeSet<&String> = spike_only(kernel);
    assert_eq!(
        spike_dependencies,
        BTreeSet::from([&String::from("spike_contract")]),
        "spike_plan's only spike dependency must be the contract, got {spike_dependencies:?}"
    );
}

#[test]
fn the_harness_depends_only_on_the_contract_and_the_kernel() {
    let packages = packages();
    let harness = packages
        .get("spike_harness")
        .expect("spike_harness must exist");
    let spike_dependencies: BTreeSet<&String> = spike_only(harness);
    assert_eq!(
        spike_dependencies.len(),
        2,
        "spike_harness must depend on the contract and the kernel only, got {spike_dependencies:?}"
    );
    for required in ["spike_contract", "spike_plan"] {
        assert!(
            spike_dependencies
                .iter()
                .any(|name| name.as_str() == required),
            "spike_harness must depend on `{required}`, got {spike_dependencies:?}"
        );
    }
}

#[test]
fn the_test_backends_depend_only_on_the_contract() {
    let packages = packages();
    let backends = packages
        .get("spike_test_backends")
        .expect("spike_test_backends must exist");
    let spike_dependencies: BTreeSet<&String> = spike_only(backends);
    assert_eq!(
        spike_dependencies.len(),
        1,
        "a backend may reach the contract only, so it cannot sort or validate its own plan; got \
         {spike_dependencies:?}"
    );
    assert!(
        spike_dependencies
            .iter()
            .any(|name| name.as_str() == "spike_contract"),
        "a backend must depend on the contract, got {spike_dependencies:?}"
    );
}

/// The packages that ship a backend, test doubles included.
fn backend_package_names(packages: &BTreeMap<String, BTreeSet<String>>) -> Vec<&str> {
    packages
        .keys()
        .filter(|name| {
            name.starts_with("spike_test_backends") || name.starts_with("spike_backend_")
        })
        .map(String::as_str)
        .collect()
}

/// Return every dependency of a backend package that it must not reach.
fn forbidden_reaches(packages: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut offenders = Vec::new();
    for name in backend_package_names(packages) {
        let Some(dependencies) = packages.get(name) else {
            continue;
        };
        for forbidden in ["spike_plan", "spike_harness", "spike_cli"] {
            if dependencies.contains(forbidden) {
                offenders.push(format!("{name} depends on {forbidden}"));
            }
        }
    }
    offenders
}

#[test]
fn no_backend_package_reaches_the_kernel_or_the_harness() {
    // The rule that makes the determinism gate honest: a backend that could
    // reach `spike_plan` could canonicalize, hiding the emission-order
    // nondeterminism pipeline step 5 exists to detect.
    let packages = packages();
    let offenders = forbidden_reaches(&packages);
    assert!(
        offenders.is_empty(),
        "no backend package may reach the kernel, harness, or CLI: {offenders:?}"
    );
}

/// Return every package dependency that names a candidate library.
fn candidate_reaches(packages: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut offenders = Vec::new();
    for (name, dependencies) in packages {
        for dependency in dependencies {
            if dependency.starts_with("ast-grep") || dependency.starts_with("ra_ap_") {
                offenders.push(format!("{name} depends on {dependency}"));
            }
        }
    }
    offenders
}

#[test]
fn no_package_names_a_candidate_library() {
    // REQ-ISOLATION: neither candidate may enter any dependency graph before
    // the spike selects one. This is the check the plan's `cargo tree | grep`
    // performs at acceptance time, made cheap and permanent.
    let offenders = candidate_reaches(&packages());
    assert!(
        offenders.is_empty(),
        "no candidate library may appear in this item: {offenders:?}"
    );
}
