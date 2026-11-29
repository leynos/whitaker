//! Pipeline runners: fixtures to emitted runs, with failures returned.
//!
//! Split from the support module so each file stays inside the module budget.
//! Every function here returns a `Result`; the test boundary decides how to
//! report a fixture failure.

use std::collections::BTreeMap;

use cap_std::{ambient_authority, fs_utf8::Dir};
use whitaker_clones_core::{
    AcceptedPair,
    AstPassConfig,
    RefinementInput,
    TokenPassConfig,
    accept_candidate_pairs,
    emit_run0,
    emit_run1,
    refine_candidate_pairs,
};

use super::{
    K,
    SupportError,
    UNRELATED,
    WINDOW,
    candidates,
    check_pair_is_a_candidate,
    fragments_from,
    read_fixtures_back,
    support_error,
};
use crate::run1_pipeline_support::{NEAR_MISS_A, NEAR_MISS_B};

/// Token-pass and AST-pass configurations for the pipeline.
pub(crate) fn configs() -> (TokenPassConfig, AstPassConfig) {
    (
        TokenPassConfig::new("whitaker_clones_cli@token", "0.3.0")
            .with_shingle_size(K)
            .with_winnow_window(WINDOW),
        AstPassConfig::new("0.3.0"),
    )
}

/// Run the full pipeline and return both runs plus the accepted pairs.
///
/// This fixes the shipped fixtures and default configs; `run_named_pipeline`
/// is the general form. Keeping the fixture round-trip assertions here means
/// every test that calls this one also proves its text came from a file.
///
/// # Errors
///
/// Returns a [`SupportError`] propagated from the fixture round-trip or the
/// token pass.
pub(crate) fn run_pipeline()
-> Result<(whitaker_sarif::Run, whitaker_sarif::Run, Vec<AcceptedPair>), SupportError> {
    let sources = read_fixtures_back()?;
    for (name, text) in &sources {
        let expected = match *name {
            "near_miss_a" => NEAR_MISS_A,
            "near_miss_b" => NEAR_MISS_B,
            _ => UNRELATED,
        };
        if text != expected {
            return Err(support_error(format!(
                "fixture `{name}` must round-trip unchanged"
            )));
        }
    }

    let fragments = fragments_from(&sources)?;
    let candidates = candidates(&fragments)?;
    check_pair_is_a_candidate(&candidates, "near_miss_a", "near_miss_b")?;
    let (token_config, ast_config) = configs();
    let (run0, run1) = run_named_pipeline(&sources, &token_config, &ast_config)?;
    let accepted = accept_candidate_pairs(&fragments, &candidates, &token_config)
        .map_err(|error| support_error(error.to_string()))?;
    Ok((run0, run1, accepted))
}

/// Run both passes over a caller-supplied fixture set and configuration.
///
/// `run_pipeline` fixes the three shipped fixtures and the default thresholds.
/// This variant exists so the Run 0 preservation test can use fixtures the
/// token pass actually accepts: with the shipped fixtures Run 0 is empty, so a
/// coverage loop over its results would check nothing.
///
/// # Errors
///
/// Returns a [`SupportError`] propagated from fragment construction, candidate
/// generation, the token pass or either emitter.
pub(crate) fn run_named_pipeline(
    sources: &BTreeMap<&'static str, String>,
    token_config: &TokenPassConfig,
    ast_config: &AstPassConfig,
) -> Result<(whitaker_sarif::Run, whitaker_sarif::Run), SupportError> {
    let fragments = fragments_from(sources)?;
    let candidates = candidates(&fragments)?;
    let accepted = accept_candidate_pairs(&fragments, &candidates, token_config)
        .map_err(|error| support_error(error.to_string()))?;
    let run0 = emit_run0(&fragments, &accepted, token_config)
        .map_err(|error| support_error(error.to_string()))?;
    let input = RefinementInput::new(&fragments, &candidates, &accepted, token_config);
    let refined = refine_candidate_pairs(&input, ast_config)
        .map_err(|error| support_error(error.to_string()))?;
    let run1 = emit_run1(&input, refined.pairs(), ast_config)
        .map_err(|error| support_error(error.to_string()))?;
    Ok((run0, run1))
}

/// Write the given fixtures to a temporary directory and read them back.
///
/// # Errors
///
/// Returns a [`SupportError`] when the temporary directory cannot be created,
/// opened, written or read back.
pub(crate) fn round_trip_fixtures(
    fixtures: &[(&'static str, &str)],
) -> Result<BTreeMap<&'static str, String>, SupportError> {
    let temp = tempfile::tempdir().map_err(|error| support_error(error.to_string()))?;
    let root = camino::Utf8Path::from_path(temp.path())
        .ok_or_else(|| support_error("the temporary path must be valid UTF-8"))?;
    let dir = Dir::open_ambient_dir(root, ambient_authority())
        .map_err(|error| support_error(error.to_string()))?;
    for (name, text) in fixtures {
        dir.write(format!("{name}.rs"), text)
            .map_err(|error| support_error(error.to_string()))?;
    }
    let mut read_back = BTreeMap::new();
    for (name, _) in fixtures {
        let text = dir
            .read_to_string(format!("{name}.rs"))
            .map_err(|error| support_error(error.to_string()))?;
        read_back.insert(*name, text);
    }
    Ok(read_back)
}
