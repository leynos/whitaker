//! Shared construction and assertion helpers for the Run 1 pipeline tests.

use std::collections::BTreeMap;

pub(crate) use pipeline::{configs, round_trip_fixtures, run_named_pipeline, run_pipeline};
use whitaker_clones_core::{
    AcceptedPair,
    CandidatePair,
    Fingerprint,
    FragmentId,
    FragmentLocation,
    LshConfig,
    LshIndex,
    MINHASH_SIZE,
    MinHasher,
    NormProfile,
    ShingleSize,
    TokenFragment,
    WinnowWindow,
    hash_shingles,
    normalize,
    winnow,
};
use whitaker_sarif::{AST_HASH_KEY, BaselineState, WHK003_ID};

mod pipeline;

/// A failure in the fixture plumbing, reported to the calling test.
///
/// Test helpers return this instead of panicking so a broken fixture fails the
/// test that owns it with the underlying error, rather than aborting from a
/// helper where the cause is harder to see.
pub(super) type SupportError = Box<dyn std::error::Error + Send + Sync>;

/// Report a fixture failure as a [`SupportError`].
pub(super) fn support_error(message: impl Into<String>) -> SupportError {
    Box::<dyn std::error::Error + Send + Sync>::from(message.into())
}

/// Shingle width used for the pipeline fixtures.
pub(super) const K: usize = 5;

/// Winnow window used for the pipeline fixtures.
pub(super) const WINDOW: usize = 4;

/// LSH bands. A single band would require all 128 sketch lanes to agree, which
/// almost no realistic pair does; 32 bands of 4 rows lets one shared band
/// surface the pair, which is what the real index configuration does.
const BANDS: usize = 32;

/// Rows per LSH band. Must multiply with `BANDS` to the sketch width.
const ROWS: usize = 4;

const _: () = assert!(
    BANDS * ROWS == MINHASH_SIZE,
    "the LSH bands must span the sketch exactly"
);

/// A near-miss pair: the same function with two extra statements.
pub(super) const NEAR_MISS_A: &str = include_str!("../fixtures/run1_pipeline/near_miss_a.rs");

/// The near-miss twin of [`NEAR_MISS_A`].
pub(super) const NEAR_MISS_B: &str = include_str!("../fixtures/run1_pipeline/near_miss_b.rs");

/// A function with the same signature shape but an unrelated body.
pub(super) const UNRELATED: &str = include_str!("../fixtures/run1_pipeline/unrelated.rs");

/// A rename-equivalent twin of [`CARRIED_B`], which the token pass accepts.
pub(super) const CARRIED_A: &str = include_str!("../fixtures/run1_pipeline/carried_a.rs");

/// A rename-equivalent twin of [`CARRIED_A`], which the token pass accepts.
pub(super) const CARRIED_B: &str = include_str!("../fixtures/run1_pipeline/carried_b.rs");

/// One source fixture and the two profile fragments built from it.
pub(super) struct Fixture<'a> {
    name: &'a str,
    text: &'a str,
}

impl<'a> Fixture<'a> {
    /// Build a fixture from a name and its source text.
    pub(super) const fn new(name: &'a str, text: &'a str) -> Self { Self { name, text } }

    /// The fixture's function span, which is its whole text.
    const fn span(&self) -> std::ops::Range<usize> { 0..self.text.len() }

    /// Build the fragment for one normalization profile.
    ///
    /// # Errors
    ///
    /// Returns a [`SupportError`] when the fixture cannot be normalized.
    pub(super) fn fragment(&self, profile: NormProfile) -> Result<TokenFragment, SupportError> {
        let id = FragmentId::from(format!(
            "{}:{}",
            self.name,
            match profile {
                NormProfile::T1 => "T1",
                NormProfile::T2 => "T2",
            }
        ));
        let retained = retained_fingerprints(self.text, profile)?;
        Ok(TokenFragment::new(
            id,
            profile,
            FragmentLocation::new(format!("src/{}.rs", self.name), self.span()),
            self.text,
        )
        .with_retained_fingerprints(retained))
    }
}

/// Normalize, shingle and winnow one source under a profile.
///
/// # Errors
///
/// Returns a [`SupportError`] when the fixture does not normalize or when the
/// shingle or window width is unusable.
fn retained_fingerprints(
    text: &str,
    profile: NormProfile,
) -> Result<Vec<Fingerprint>, SupportError> {
    let tokens = normalize(text, profile).map_err(|error| support_error(error.to_string()))?;
    let shingle = ShingleSize::try_from(K).map_err(|error| support_error(error.to_string()))?;
    let window =
        WinnowWindow::try_from(WINDOW).map_err(|error| support_error(error.to_string()))?;
    let shingles = hash_shingles(&tokens, shingle);
    Ok(winnow(&shingles, window))
}

/// Build the candidate pairs for a fragment set through `MinHash` and LSH.
///
/// There is one index per normalization profile. A single index holding both
/// profiles can pair a `T1` fragment with a `T2` fragment, and
/// `accept_candidate_pairs` rejects such a pair with `MixedProfiles`, which
/// would abort these helpers instead of letting refinement run. Profiles are
/// scored separately everywhere else, so separate indexes also match how the
/// passes are configured.
///
/// # Errors
///
/// Returns a [`SupportError`] when the LSH configuration is invalid or a
/// fragment retains no fingerprints.
pub(super) fn candidates(fragments: &[TokenFragment]) -> Result<Vec<CandidatePair>, SupportError> {
    let hasher = MinHasher::new();
    let config = LshConfig::new(BANDS, ROWS).map_err(|error| support_error(error.to_string()))?;
    let mut pairs = Vec::new();
    for profile in [NormProfile::T1, NormProfile::T2] {
        let mut index = LshIndex::new(config);
        for fragment in fragments.iter().filter(|f| f.profile() == profile) {
            let signature = hasher
                .sketch(fragment.retained_fingerprints())
                .map_err(|error| support_error(error.to_string()))?;
            index.insert(fragment.id(), &signature);
        }
        pairs.extend(index.candidate_pairs());
    }
    Ok(pairs)
}

/// The whole fixture set, with both profiles for each source.
///
/// # Errors
///
/// Returns a [`SupportError`] when a fixture cannot be normalized.
pub(super) fn fragments_from(
    sources: &BTreeMap<&'static str, String>,
) -> Result<Vec<TokenFragment>, SupportError> {
    let mut fragments = Vec::new();
    for (name, text) in sources {
        for profile in [NormProfile::T1, NormProfile::T2] {
            fragments.push(
                Fixture {
                    name,
                    text: text.as_str(),
                }
                .fragment(profile)?,
            );
        }
    }
    Ok(fragments)
}

/// Write the three shipped fixtures to a temporary directory and read them back.
///
/// Reading the sources back through `cap_std` keeps the pipeline honest about
/// where its text comes from; the test never scores a literal it did not first
/// round-trip through the filesystem.
///
/// # Errors
///
/// Returns a [`SupportError`] when the temporary directory cannot be written
/// or read back.
pub(super) fn read_fixtures_back() -> Result<BTreeMap<&'static str, String>, SupportError> {
    round_trip_fixtures(&[
        ("near_miss_a", NEAR_MISS_A),
        ("near_miss_b", NEAR_MISS_B),
        ("unrelated", UNRELATED),
    ])
}

/// Require LSH to have surfaced the named pair as a candidate.
///
/// A pair that Run 0 never sees cannot be reported by either pass, so the
/// pipeline's "added by the AST pass" claim only means something once the
/// index has proposed the pair.
///
/// # Errors
///
/// Returns a [`SupportError`] naming the pair when the index did not propose
/// it.
fn check_pair_is_a_candidate(
    candidates: &[CandidatePair],
    left: &str,
    right: &str,
) -> Result<(), SupportError> {
    let proposed = candidates.iter().any(|pair| {
        let sides = [pair.left().as_str(), pair.right().as_str()];
        sides.iter().any(|side| side.starts_with(left))
            && sides.iter().any(|side| side.starts_with(right))
    });
    if proposed {
        return Ok(());
    }
    Err(support_error(format!(
        "LSH must propose the {left}/{right} pair, got {} candidates",
        candidates.len()
    )))
}

/// Report whether the token pass accepted the near-miss pair.
///
/// Whether it does depends on the fixture text and the Jaccard threshold, so
/// the pipeline asserts the *consequence* rather than fixing the verdict: an
/// accepted pair is reclassified and an unaccepted one is added, and both are
/// `WHK003` results in Run 1.
pub(super) fn near_miss_was_accepted(accepted: &[AcceptedPair]) -> bool {
    accepted.iter().any(|pair| {
        let left = pair.pair().left().as_str();
        let right = pair.pair().right().as_str();
        left.starts_with("near_miss_") && right.starts_with("near_miss_")
    })
}

/// Assert that Run 1 holds exactly one `WHK003` result for the near-miss pair.
///
/// Assertions belong in a unit-returning function here: the lints forbid both
/// `expect` outside a `#[test]` and asserting inside a `Result`, so a missing
/// property is reported with an explicit `panic!` naming it.
pub(super) fn assert_single_near_miss(run1: &whitaker_sarif::Run, was_accepted: bool) {
    let type3 = run1
        .results
        .iter()
        .filter(|result| result.rule_id == WHK003_ID)
        .collect::<Vec<_>>();
    let [near_miss] = type3.as_slice() else {
        panic!("Run 1 must hold exactly one WHK003 result, got {type3:?}");
    };

    let expected_state = if was_accepted {
        BaselineState::Updated
    } else {
        BaselineState::New
    };
    assert_eq!(
        near_miss.baseline_state,
        Some(expected_state),
        "the near-miss must be {} in Run 1",
        if was_accepted {
            "reclassified (the token pass accepted it)"
        } else {
            "added (the token pass missed it)"
        }
    );
    assert!(
        near_miss.partial_fingerprints.contains_key(AST_HASH_KEY),
        "a WHK003 result records its astHash"
    );
    let Some(properties) = near_miss.properties.as_ref() else {
        panic!("every result carries Whitaker properties");
    };
    let Ok(extracted) = whitaker_sarif::WhitakerProperties::try_from(properties) else {
        panic!("the result's Whitaker properties must extract");
    };
    let Some(cosine) = extracted.cosine else {
        panic!("conclusive evidence records a cosine");
    };
    assert!(
        cosine >= 0.85,
        "the near-miss must reach the threshold, got {cosine}"
    );
    assert!(
        extracted.refinement.is_some(),
        "a WHK003 result records how it reached Run 1"
    );
}

/// Assert that no result mentions the unrelated fixture.
pub(super) fn assert_unrelated_is_not_reported(run1: &whitaker_sarif::Run) {
    for result in &run1.results {
        let mentions_unrelated = result.message.text.contains("unrelated")
            || result.locations.iter().any(|location| {
                location
                    .physical_location
                    .artefact_location
                    .uri
                    .contains("unrelated")
            })
            || result.related_locations.iter().any(|related| {
                related
                    .physical_location
                    .artefact_location
                    .uri
                    .contains("unrelated")
            });
        assert!(
            !mentions_unrelated,
            "the unrelated fixture must not be reported, got {}",
            result.message.text
        );
    }
}
