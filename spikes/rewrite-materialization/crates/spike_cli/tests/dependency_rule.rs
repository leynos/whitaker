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

/// The spike's workspace root, found by walking up to the directory that holds
/// `fixtures/`. A fixed ancestor count would depend on where Cargo puts
/// `CARGO_MANIFEST_DIR` for an integration test.
fn spike_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| candidate.join("fixtures").is_dir())
        .unwrap_or_else(|| panic!("no ancestor of the package holds a `fixtures/` directory"))
        .to_path_buf()
}

/// The repository root, found by walking up to the directory that holds both
/// a `Cargo.toml` and a `spikes/` directory.
fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| {
            candidate.join("Cargo.toml").is_file() && candidate.join("spikes").is_dir()
        })
        .unwrap_or_else(|| panic!("no ancestor of the package is the repository root"))
        .to_path_buf()
}

/// The dependency table names Cargo reads at top level and under `target`.
const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

/// One package's declared dependency names, from every dependency table.
///
/// Cargo reads `dependencies`, `dev-dependencies`, and `build-dependencies`
/// both at the top level and under each `[target.<cfg>]` table. The guard
/// must see both locations, or a target-specific backend or candidate
/// dependency would slip past the graph check.
fn dependencies(manifest: &Value) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    collect_dependency_tables(manifest, &mut names);
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        for target in targets.values() {
            collect_dependency_tables(target, &mut names);
        }
    }
    names
}

/// Insert every dependency name from the dependency tables directly under
/// `table` into `names`.
fn collect_dependency_tables(table: &Value, names: &mut BTreeSet<String>) {
    for dependency_table in DEPENDENCY_TABLES {
        if let Some(entries) = table.get(dependency_table).and_then(Value::as_table) {
            for (name, _) in entries {
                names.insert(name.clone());
            }
        }
    }
}

/// Read every package manifest under `crates/`, keyed by package name.
fn packages() -> BTreeMap<String, BTreeSet<String>> {
    let mut packages = BTreeMap::new();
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
        packages.insert(String::from(package_name), dependencies(&manifest));
    }
    packages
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
    let dependencies = dependencies(&manifest);
    for expected in ["spike_plan", "ast-grep-core", "ra_ap_syntax"] {
        assert!(
            dependencies.contains(expected),
            "the guard must inspect target-specific dependency `{expected}`, got {dependencies:?}"
        );
    }
    // The parsed names must also trip the same backend-reach rule the package
    // graph applies, not merely be collected.
    let package_graph = BTreeMap::from([(String::from("spike_test_backends"), dependencies)]);
    let offenders = forbidden_reaches(&package_graph);
    assert!(
        offenders
            .iter()
            .any(|offender| offender.contains("spike_plan")),
        "a target-specific backend reach must fail the graph rule, got {offenders:?}"
    );
    let candidates: Vec<&String> = package_graph
        .get("spike_test_backends")
        .into_iter()
        .flatten()
        .filter(|name| name.starts_with("ast-grep") || name.starts_with("ra_ap_"))
        .collect();
    assert_eq!(
        candidates.len(),
        2,
        "a target-specific candidate dependency must be visible to the candidate check, got \
         {candidates:?}"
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

#[test]
fn the_contract_depends_on_no_spike_package() {
    let packages = packages();
    let contract = packages
        .get("spike_contract")
        .expect("spike_contract must exist");
    let spike_dependencies: Vec<&String> = contract
        .iter()
        .filter(|name| name.starts_with("spike_"))
        .collect();
    assert!(
        spike_dependencies.is_empty(),
        "spike_contract must depend on no spike package, got {spike_dependencies:?}"
    );
}

#[test]
fn the_kernel_depends_only_on_the_contract() {
    let packages = packages();
    let kernel = packages.get("spike_plan").expect("spike_plan must exist");
    let spike_dependencies: BTreeSet<&String> = kernel
        .iter()
        .filter(|name| name.starts_with("spike_"))
        .collect();
    let expected: BTreeSet<&String> = spike_dependencies
        .iter()
        .copied()
        .filter(|name| *name == "spike_contract")
        .collect();
    assert_eq!(
        spike_dependencies.len(),
        1,
        "spike_plan must depend on spike_contract and nothing else spike-owned, got \
         {spike_dependencies:?}"
    );
    assert_eq!(
        spike_dependencies, expected,
        "spike_plan's only spike dependency must be the contract"
    );
}

#[test]
fn the_harness_depends_only_on_the_contract_and_the_kernel() {
    let packages = packages();
    let harness = packages
        .get("spike_harness")
        .expect("spike_harness must exist");
    let spike_dependencies: BTreeSet<&String> = harness
        .iter()
        .filter(|name| name.starts_with("spike_"))
        .collect();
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
    let spike_dependencies: BTreeSet<&String> = backends
        .iter()
        .filter(|name| name.starts_with("spike_"))
        .collect();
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

#[test]
fn no_package_names_a_candidate_library() {
    // REQ-ISOLATION: neither candidate may enter any dependency graph before
    // the spike selects one. This is the check the plan's `cargo tree | grep`
    // performs at acceptance time, made cheap and permanent.
    let packages = packages();
    let mut offenders = Vec::new();
    for (name, dependencies) in &packages {
        for dependency in dependencies {
            if dependency.starts_with("ast-grep") || dependency.starts_with("ra_ap_") {
                offenders.push(format!("{name} depends on {dependency}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "no candidate library may appear in this item: {offenders:?}"
    );
}

#[test]
fn the_workspace_members_are_the_crate_glob() {
    let text = std::fs::read_to_string(spike_root().join("Cargo.toml"))
        .expect("the spike manifest must be readable");
    let manifest: Value = toml::from_str(&text).expect("the spike manifest must parse");
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(Value::as_array)
        .expect("the spike manifest must declare members");
    let member_names: Vec<&str> = members.iter().filter_map(Value::as_str).collect();
    assert_eq!(
        member_names,
        ["crates/*"],
        "fixture packages must stay outside the member glob so their own `[workspace]` tables do \
         not conflict with the spike's"
    );
}

#[test]
fn the_root_workspace_does_not_list_the_spike() {
    // REQ-ISOLATION's other half. A root `members` entry would pull the spike
    // into Whitaker's own build and dependency graph.
    let root = repository_root().join("Cargo.toml");
    let text = std::fs::read_to_string(&root)
        .unwrap_or_else(|error| panic!("cannot read `{}`: {error}", root.display()));
    let manifest: Value = toml::from_str(&text).expect("the root manifest must parse");
    let members = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(Value::as_array)
        .expect("the root manifest must declare members");
    let listed: Vec<&str> = members.iter().filter_map(Value::as_str).collect();
    assert!(
        !listed.iter().any(|member| member.contains("spike")),
        "the root workspace must not list the spike, got {listed:?}"
    );
    let exclude = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("exclude"))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<&str>>()
        })
        .unwrap_or_default();
    assert!(
        !exclude.iter().any(|member| member.contains("spike")),
        "the spike is neither a member nor an exclusion of the root workspace"
    );
}
