//! `rewrite-spike materialize`: run one backend once and write its outcome.
//!
//! This subcommand is what a backend *process* is. The harness spawns this
//! binary with a backend name and a fixture, and reads the outcome file it
//! writes. Keeping the process boundary here rather than in the harness means
//! the harness never links a backend, so a panic in one cannot take the
//! harness with it and the determinism gate really does compare fresh
//! processes.
//!
//! The process writes only to `--outcome`. Standard output is left to whatever
//! a stray print produces, which is exactly why the outcome does not go there.

use std::{collections::BTreeMap, io::Write, process::ExitCode};

use camino::{Utf8Path, Utf8PathBuf};
use spike_contract::{
    MaterializeOutcome,
    OUTCOME_SCHEMA_VERSION,
    SourceMap,
    WorkspaceRelativePath,
};

use crate::{registry, reporter::Reporter};

/// Run the subcommand with `arguments` and return the process exit code.
pub fn run<Out: Write, Err: Write>(
    arguments: &[String],
    reporter: &mut Reporter<Out, Err>,
) -> ExitCode {
    match materialize(arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            reporter.error(&format!("rewrite-spike materialize: {failure}"));
            ExitCode::from(2)
        }
    }
}

/// Execute one materialization.
fn materialize(arguments: &[String]) -> Result<(), String> {
    let options = Options::parse(arguments)?;
    let loaded = spike_harness::fixture::load_fixture(&options.fixture_root, &options.fixture)
        .map_err(|error| error.to_string())?;
    // The doubles need the *correct* answer so the faithful ones can return it
    // and the faulty ones can perturb it in one specific way. It arrives as
    // backend-specific configuration the harness supplies, which is the
    // ExecPlan's `D14` choice: it adds nothing to the production contract and
    // a double cannot reach the manifest itself.
    let replay = replay_for(&loaded.fixture.manifest);
    let backend = registry::backend_with_replay(&options.backend, &replay)
        .ok_or_else(|| format!("no backend named {} is registered", options.backend))?;
    let sources = restrict_to_declared(&loaded.before, &loaded.fixture.intent);
    let outcome = match backend.materialize(&sources, &loaded.fixture.intent) {
        Ok(plan) => MaterializeOutcome::Planned {
            outcome_schema_version: OUTCOME_SCHEMA_VERSION,
            raw_plan: plan,
        },
        Err(error) => {
            let diagnostic = error.stable_diagnostic();
            MaterializeOutcome::Rejected {
                outcome_schema_version: OUTCOME_SCHEMA_VERSION,
                error,
                diagnostic,
            }
        }
    };
    write_outcome(&options.outcome, &outcome)?;
    if spike_test_backends::exits_after_write(&options.backend) {
        std::process::exit(1);
    }
    Ok(())
}

/// Build the expected plan a fixture's manifest declares.
///
/// A rejection fixture declares no edits, which is correct: its doubles must
/// produce the rejection the manifest names, not a plan.
fn replay_for(manifest: &spike_harness::fixture::Manifest) -> spike_test_backends::ReplayPlan {
    use spike_contract::ByteRange;
    use spike_harness::fixture::Expectation;

    let Expectation::Success { edits, .. } = &manifest.expect else {
        return spike_test_backends::ReplayPlan::default();
    };
    let mut files: Vec<(WorkspaceRelativePath, Vec<(ByteRange, String)>)> = Vec::new();
    for edit in edits {
        let Ok(path) = WorkspaceRelativePath::new(&edit.path) else {
            continue;
        };
        let range = ByteRange::new(edit.range[0], edit.range[1]);
        if let Some((_, declared)) = files.iter_mut().find(|(candidate, _)| *candidate == path) {
            declared.push((range, edit.replacement.clone()));
        } else {
            files.push((path, vec![(range, edit.replacement.clone())]));
        }
    }
    spike_test_backends::ReplayPlan { files }
}

/// Restrict `sources` to the files the intent declares.
///
/// ADR 0007 requires the harness to pass a backend only the declared files: a
/// backend that can read an undeclared file can edit one, and the pipeline's
/// undeclared-file gate would then be catching a fault it caused.
fn restrict_to_declared(sources: &SourceMap, intent: &spike_contract::SpikeIntent) -> SourceMap {
    let declared: std::collections::BTreeSet<WorkspaceRelativePath> = intent.declared_paths();
    sources
        .iter()
        .filter(|(path, _)| declared.contains(*path))
        .map(|(path, text)| (path.clone(), text.clone()))
        .collect()
}

/// Write the outcome to `path` as stable JSON.
fn write_outcome(path: &Utf8Path, outcome: &MaterializeOutcome) -> Result<(), String> {
    let wire = outcome.to_wire();
    let text = serde_json::to_string_pretty(&wire)
        .map_err(|error| format!("cannot serialize the outcome: {error}"))?;
    if let Some(parent) = path.parent()
        && !parent.as_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create `{parent}`: {error}"))?;
    }
    std::fs::write(path, text).map_err(|error| format!("cannot write `{path}`: {error}"))
}

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    backend: String,
    fixture: String,
    fixture_root: Utf8PathBuf,
    outcome: Utf8PathBuf,
}

impl Options {
    /// Parse `--backend`, `--fixture-root`, `--fixture`, and `--outcome`.
    fn parse(arguments: &[String]) -> Result<Self, String> {
        let mut values: BTreeMap<&str, String> = BTreeMap::new();
        let mut iterator = arguments.iter();
        while let Some(flag) = iterator.next() {
            let key = flag.trim_start_matches("--");
            let Some(value) = iterator.next() else {
                return Err(format!("`{flag}` needs a value"));
            };
            values.insert(key, value.clone());
        }
        let take = |name: &str| {
            values
                .get(name)
                .cloned()
                .ok_or_else(|| format!("`--{name}` is required"))
        };
        Ok(Self {
            backend: take("backend")?,
            fixture: take("fixture")?,
            fixture_root: Utf8PathBuf::from(take("fixture-root")?),
            outcome: Utf8PathBuf::from(take("outcome")?),
        })
    }
}
