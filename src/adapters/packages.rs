//! `cargo metadata` as the source of the `check` coverage listing.
//!
//! Cargo already knows which packages a default invocation selects, and the
//! answer depends on the directory the invocation runs in. Asking Cargo keeps
//! the listing honest: `workspace_default_members` is exactly the set Cargo
//! would check, so Whitaker never reimplements the default and never drifts
//! from it.
//!
//! The query is advisory. Its failures are translated into a typed error the
//! command layer logs and skips; the lint run itself is unaffected, and Cargo
//! reports any real manifest problem through that run.

use std::collections::BTreeMap;

use camino::Utf8PathBuf;
use cargo_metadata::{CargoOpt, Metadata, MetadataCommand};

use crate::ports::{
    PackageFacts,
    PackageQueryError,
    TargetFacts,
    WorkspaceFacts,
    WorkspaceQuery,
    WorkspaceQueryRequest,
};

/// Read workspace facts by running `cargo metadata`.
#[derive(Debug, Clone)]
pub struct CargoMetadataQuery {
    /// The Cargo program to run.
    ///
    /// Production names the `cargo` on `PATH`. A test names a stub so the
    /// translation can be exercised against a fixed document, and so a slow or
    /// unavailable real Cargo cannot make a unit test flaky.
    pub cargo: Utf8PathBuf,
}

impl CargoMetadataQuery {
    /// Use the `cargo` on `PATH`.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker::adapters::packages::CargoMetadataQuery;
    ///
    /// let query = CargoMetadataQuery::new();
    /// assert_eq!(query.cargo, "cargo");
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self {
            cargo: Utf8PathBuf::from("cargo"),
        }
    }

    /// Run the query in `request`'s directory and read its answer.
    ///
    /// The query resolves the dependency graph, because Cargo reports each
    /// package's resolved features on a resolve node only then, and those
    /// features are what the coverage listing uses for target eligibility.
    /// `--offline` is forwarded when the caller asked for it.
    ///
    /// # Errors
    ///
    /// Returns [`PackageQueryError`] when Cargo cannot start, rejects the
    /// workspace, or answers in a form this build cannot read.
    pub fn run(
        &self,
        request: &WorkspaceQueryRequest<'_>,
    ) -> Result<WorkspaceFacts, PackageQueryError> {
        let metadata = self.metadata(request)?;
        Ok(translate(&metadata))
    }

    /// Execute `cargo metadata` for `request`.
    fn metadata(&self, request: &WorkspaceQueryRequest<'_>) -> Result<Metadata, PackageQueryError> {
        let mut command = MetadataCommand::new();
        command.cargo_path(self.cargo.as_std_path());
        command.current_dir(request.current_dir.as_std_path());
        apply_feature_selection(&mut command, request);
        let modes = mode_flags(request);
        if !modes.is_empty() {
            command.other_options(modes);
        }
        if let Some(manifest) = request.manifest_path {
            command.manifest_path(manifest.as_std_path());
        }
        command.exec().map_err(classify)
    }
}

/// Apply the invocation's feature selection to the metadata query.
///
/// Cargo resolves the graph with these flags, so the resolve nodes report the
/// features the real run will enable rather than the manifest's defaults.
fn apply_feature_selection(command: &mut MetadataCommand, request: &WorkspaceQueryRequest<'_>) {
    if request.all_features {
        command.features(CargoOpt::AllFeatures);
    }
    if request.no_default_features {
        command.features(CargoOpt::NoDefaultFeatures);
    }
    for features in request.features {
        command.features(CargoOpt::SomeFeatures(vec![features.clone()]));
    }
}

/// Render the lockfile and network modes as Cargo options.
///
/// The query resolves the dependency graph, so it must respect the run's
/// instruction not to write a lockfile or reach the network.
fn mode_flags(request: &WorkspaceQueryRequest<'_>) -> Vec<String> {
    [
        ("--offline", request.offline),
        ("--locked", request.locked),
        ("--frozen", request.frozen),
    ]
    .into_iter()
    .filter(|(_, is_present)| *is_present)
    .map(|(flag, _)| flag.to_owned())
    .collect()
}

impl Default for CargoMetadataQuery {
    /// Use the `cargo` on `PATH`, as [`CargoMetadataQuery::new`] does.
    fn default() -> Self { Self::new() }
}

impl WorkspaceQuery for CargoMetadataQuery {
    /// Read the workspace facts through `cargo metadata`.
    fn workspace_facts(
        &self,
        request: &WorkspaceQueryRequest<'_>,
    ) -> Result<WorkspaceFacts, PackageQueryError> {
        self.run(request)
    }
}

/// Translate Cargo's metadata into the facts the command layer uses.
///
/// `workspace_default_members` is available from Cargo 1.71 onwards. It is
/// absent from an older Cargo, and the fallback then records no defaults, so
/// the listing shows nothing rather than showing a guess; the lint run is
/// unaffected either way.
fn translate(metadata: &Metadata) -> WorkspaceFacts {
    let resolution = Resolution::read(metadata);
    let by_id: BTreeMap<&str, PackageFacts> = metadata
        .packages
        .iter()
        .map(|package| {
            let id = package.id.repr.as_str();
            (
                id,
                package_facts(
                    package,
                    resolution.features.get(id).map(Vec::as_slice),
                    resolution.dependencies.get(id),
                ),
            )
        })
        .collect();
    // Resolve both id lists in the order Cargo reports them. The helper that
    // filters the `packages` array would reorder the default members, and the
    // listing should follow the answer Cargo gave rather than its own order.
    let members = resolve(&metadata.workspace_members, &by_id);
    let default_members = if metadata.workspace_default_members.is_available() {
        resolve(&metadata.workspace_default_members, &by_id)
    } else {
        Vec::new()
    };
    WorkspaceFacts {
        workspace_root: metadata.workspace_root.clone(),
        members,
        default_members,
    }
}

/// Cargo's resolved features for every package, and each package's activated
/// dependencies.
///
/// A metadata answer without a resolve section (an older Cargo, or a failed
/// resolution) resolves nothing, leaving every package unresolved rather than
/// assuming a feature set or a dependency graph.
struct Resolution<'a> {
    /// The features Cargo enabled per package id.
    features: BTreeMap<&'a str, Vec<String>>,
    /// Each package id's activated dependencies, by the manifest's name.
    dependencies: BTreeMap<&'a str, BTreeMap<String, Vec<String>>>,
}

impl<'a> Resolution<'a> {
    /// Read the resolve section into per-package lookups.
    fn read(metadata: &'a Metadata) -> Self {
        let by_id: BTreeMap<&str, &cargo_metadata::Package> = metadata
            .packages
            .iter()
            .map(|package| (package.id.repr.as_str(), package))
            .collect();
        let Some(resolve) = metadata.resolve.as_ref() else {
            return Self {
                features: BTreeMap::new(),
                dependencies: BTreeMap::new(),
            };
        };
        let features: BTreeMap<&str, Vec<String>> = resolve
            .nodes
            .iter()
            .map(|node| {
                (
                    node.id.repr.as_str(),
                    node.features.iter().map(ToString::to_string).collect(),
                )
            })
            .collect();
        let dependencies = resolve
            .nodes
            .iter()
            .map(|node| {
                let owner = by_id.get(node.id.repr.as_str()).copied();
                let dependencies = owner.map_or_else(BTreeMap::new, |package| {
                    dependency_features(node, &features, &by_id, package)
                });
                (node.id.repr.as_str(), dependencies)
            })
            .collect();
        Self {
            features,
            dependencies,
        }
    }
}

/// Collect one package's activated dependency features, keyed by the manifest
/// name a `required-features` qualifier uses.
///
/// Cargo lists only the dependencies it activated, so an optional dependency
/// that nothing enabled is absent — exactly what the eligibility check needs.
/// The key must be the name in the owning manifest, because that is what
/// Cargo matches: a rename appears as written, including its hyphens, while a
/// dependency's library target may be spelled quite differently (`my-dep`'s
/// default library is `my_dep`). The owning package's declarations supply
/// that name; the node's own `deps[].name` is only a fallback for an edge no
/// declaration names.
fn dependency_features(
    node: &cargo_metadata::Node,
    features: &BTreeMap<&str, Vec<String>>,
    by_id: &BTreeMap<&str, &cargo_metadata::Package>,
    owner: &cargo_metadata::Package,
) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for dependency in &node.deps {
        let Some(enabled) = features.get(dependency.pkg.repr.as_str()) else {
            continue;
        };
        let target_name = by_id
            .get(dependency.pkg.repr.as_str())
            .map(|package| package.name.as_str());
        let mut recorded = false;
        for declaration in &owner.dependencies {
            if Some(declaration.name.as_str()) != target_name {
                continue;
            }
            let key = declaration.rename.as_deref().unwrap_or(&declaration.name);
            map.insert(key.to_owned(), enabled.clone());
            recorded = true;
        }
        if !recorded {
            map.insert(dependency.name.clone(), enabled.clone());
        }
    }
    map
}

/// Look up every package id in the order the id list gives.
fn resolve(
    ids: &[cargo_metadata::PackageId],
    by_id: &BTreeMap<&str, PackageFacts>,
) -> Vec<PackageFacts> {
    ids.iter()
        .filter_map(|id| by_id.get(id.repr.as_str()).cloned())
        .collect()
}

/// Describe one package the way the listing needs it.
fn package_facts(
    package: &cargo_metadata::Package,
    resolved_features: Option<&[String]>,
    dependency_features: Option<&BTreeMap<String, Vec<String>>>,
) -> PackageFacts {
    PackageFacts {
        name: package.name.to_string(),
        version: package.version.to_string(),
        manifest_path: package.manifest_path.clone(),
        targets: package
            .targets
            .iter()
            .map(|target| TargetFacts {
                name: target.name.clone(),
                kinds: target.kind.iter().map(ToString::to_string).collect(),
                required_features: target.required_features.clone(),
                has_test_harness: target.test,
            })
            .collect(),
        resolved_features: resolved_features.map(<[String]>::to_vec),
        dependency_features: dependency_features.cloned(),
    }
}

/// Classify a `cargo metadata` failure into the port's vocabulary.
///
/// Cargo's own diagnostic is kept for the metadata case because it names the
/// manifest defect the user must fix, and it belongs to the workspace the user
/// pointed at rather than to any path Whitaker chose. A start failure is a host
/// fact, and an unreadable answer is a decode failure.
fn classify(error: cargo_metadata::Error) -> PackageQueryError {
    match error {
        cargo_metadata::Error::Io(source) => PackageQueryError::Spawn { source },
        cargo_metadata::Error::CargoMetadata { stderr } => PackageQueryError::Metadata {
            message: stderr.trim().to_owned(),
        },
        other => PackageQueryError::Decode {
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
#[path = "packages_tests.rs"]
mod tests;
