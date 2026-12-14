//! Unit tests for `MinHash` and LSH candidate generation.

use rstest::{fixture, rstest};
use whitaker_test_macros::allow_fixture_expansion_lints;

use super::{
    CandidatePair,
    FragmentId,
    IndexError,
    LshConfig,
    LshIndex,
    MINHASH_SIZE,
    MinHashSignature,
    MinHasher,
    minhash::unique_hashes,
};
use crate::token::Fingerprint;

fn fingerprints(values: &[u64]) -> Vec<Fingerprint> {
    values
        .iter()
        .enumerate()
        .map(|(index, hash)| Fingerprint::new(*hash, index..index.saturating_add(1)))
        .collect()
}

fn sketch(values: &[u64]) -> Result<MinHashSignature, IndexError> {
    MinHasher::new().sketch(&fingerprints(values))
}

/// Create a deterministic signature shared by fixtures using `[1, 2, 3, 4]`.
#[allow_fixture_expansion_lints]
#[fixture]
fn single_band_config() -> Result<LshConfig, IndexError> { LshConfig::new(1, MINHASH_SIZE) }

/// Create a signature distinct from the shared fixture.
#[allow_fixture_expansion_lints]
#[fixture]
fn multi_band_config() -> Result<LshConfig, IndexError> { LshConfig::new(32, 4) }

/// Create the repeated signature used to test identical fragments.
#[allow_fixture_expansion_lints]
#[fixture]
fn shared_signature() -> Result<MinHashSignature, IndexError> { sketch(&[1, 2, 3, 4]) }

#[allow_fixture_expansion_lints]
#[fixture]
fn distinct_signature() -> Result<MinHashSignature, IndexError> { sketch(&[8, 9, 10, 11]) }

#[allow_fixture_expansion_lints]
#[fixture]
fn identical_signature() -> Result<MinHashSignature, IndexError> { sketch(&[5, 7, 11, 13]) }

struct FragmentIds {
    alpha: FragmentId,
    beta: FragmentId,
    gamma: FragmentId,
    delta: FragmentId,
}

#[fixture]
fn fragment_ids() -> FragmentIds {
    FragmentIds {
        alpha: FragmentId::from("alpha"),
        beta: FragmentId::from("beta"),
        gamma: FragmentId::from("gamma"),
        delta: FragmentId::from("delta"),
    }
}

fn pair_members(pair: &CandidatePair) -> (&str, &str) {
    (pair.left().as_str(), pair.right().as_str())
}

#[rstest]
#[case(("alpha", "beta", ("alpha", "beta")))]
#[case(("beta", "alpha", ("alpha", "beta")))]
#[case(("fragment-2", "fragment-10", ("fragment-10", "fragment-2")))]
fn candidate_pair_orders_distinct_inputs(#[case] case: (&str, &str, (&str, &str))) {
    let (left, right, expected) = case;

    let pair = CandidatePair::new(FragmentId::from(left), FragmentId::from(right))
        .expect("distinct fragment IDs should form a canonical pair");

    assert_eq!(pair_members(&pair), expected);
}

#[test]
fn candidate_pair_suppresses_self_pairs() {
    assert_eq!(
        CandidatePair::new(FragmentId::from("alpha"), FragmentId::from("alpha")),
        None
    );
}

#[rstest]
#[case(((0, 4), IndexError::ZeroBands))]
#[case(((4, 0), IndexError::ZeroRows))]
#[case(((8, 8), IndexError::invalid_band_row_product(8, 8)))]
#[case(((3, 42), IndexError::invalid_band_row_product(3, 42)))]
#[case(((usize::MAX, 2), IndexError::invalid_band_row_product(usize::MAX, 2)))]
fn config_rejects_invalid_inputs(#[case] case: ((usize, usize), IndexError)) {
    let ((bands, rows), expected) = case;

    assert_eq!(LshConfig::new(bands, rows), Err(expected));
}

#[rstest]
#[case((1, MINHASH_SIZE))]
#[case((2, MINHASH_SIZE.div_euclid(2)))]
#[case((4, MINHASH_SIZE.div_euclid(4)))]
#[case((32, 4))]
fn config_accepts_valid_inputs(#[case] case: (usize, usize)) {
    let (bands, rows) = case;

    let config =
        LshConfig::new(bands, rows).expect("valid (bands, rows) combinations should be accepted");

    assert_eq!(
        config.bands(),
        bands,
        "config should keep the requested number of bands"
    );
    assert_eq!(
        config.rows(),
        rows,
        "config should keep the requested number of rows"
    );
}

#[test]
fn sketch_rejects_empty_fingerprints() {
    let hasher = MinHasher::new();

    assert_eq!(hasher.sketch(&[]), Err(IndexError::EmptyFingerprintSet));
}

#[rstest]
#[case(&[3, 5, 8, 13])]
#[case(&[13, 8, 5, 3])]
#[case(&[0])]
#[case(&[u64::MAX])]
#[case(&[0, 42, u64::MAX])]
fn min_hasher_is_deterministic_across_instances(#[case] hashes: &[u64]) {
    let fingerprints = fingerprints(hashes);
    let left = MinHasher::new()
        .sketch(&fingerprints)
        .expect("left instance should sketch");
    let right = MinHasher::new()
        .sketch(&fingerprints)
        .expect("right instance should sketch");

    assert_eq!(left, right);
}

#[rstest]
#[case(&[11, 22, 33], &[11, 22, 33, 22, 11])]
#[case(&[5], &[5, 5, 5])]
#[case(&[0, u64::MAX], &[u64::MAX, 0, u64::MAX, 0])]
#[case(&[0, 1, u64::MAX], &[1, 0, u64::MAX, 1, 0])]
fn duplicate_hashes_do_not_change_the_sketch(
    #[case] expected_hashes: &[u64],
    #[case] duplicated_hashes: &[u64],
) {
    assert_eq!(
        unique_hashes(&fingerprints(duplicated_hashes)).expect("duplicate hashes should normalize"),
        expected_hashes
    );

    let hasher = MinHasher::new();
    let unique = hasher
        .sketch(&fingerprints(expected_hashes))
        .expect("unique hashes should sketch");
    let duplicated = hasher
        .sketch(&fingerprints(duplicated_hashes))
        .expect("duplicate hashes should sketch");

    assert_eq!(unique, duplicated);
}

#[rstest]
#[case(&[3, 5, 8, 13], &[13, 8, 5, 3], &[3, 5, 8, 13])]
#[case(&[1, 2, 2, 3], &[3, 2, 1], &[1, 2, 3])]
#[case(&[0, u64::MAX], &[u64::MAX, 0, 0], &[0, u64::MAX])]
#[case(&[0, 1, u64::MAX], &[u64::MAX, 1, 0], &[0, 1, u64::MAX])]
fn identical_sets_yield_identical_signatures(
    #[case] left_hashes: &[u64],
    #[case] right_hashes: &[u64],
    #[case] expected_hashes: &[u64],
) {
    assert_eq!(
        unique_hashes(&fingerprints(left_hashes)).expect("left hashes should normalize"),
        expected_hashes
    );
    assert_eq!(
        unique_hashes(&fingerprints(right_hashes)).expect("right hashes should normalize"),
        expected_hashes
    );

    let hasher = MinHasher::new();
    let left = hasher
        .sketch(&fingerprints(left_hashes))
        .expect("left sketch should succeed");
    let right = hasher
        .sketch(&fingerprints(right_hashes))
        .expect("right sketch should succeed");

    assert_eq!(left, right);
}

#[rstest]
fn insertion_order_does_not_change_candidate_output(
    single_band_config: Result<LshConfig, IndexError>,
    fragment_ids: FragmentIds,
    shared_signature: Result<MinHashSignature, IndexError>,
    distinct_signature: Result<MinHashSignature, IndexError>,
) {
    let config = single_band_config.expect("single-band config should validate");
    let shared = shared_signature.expect("shared signature should sketch");
    let distinct = distinct_signature.expect("distinct signature should sketch");

    let mut forward = LshIndex::new(config);
    forward.insert(&fragment_ids.alpha, &shared);
    forward.insert(&fragment_ids.beta, &shared);
    forward.insert(&fragment_ids.gamma, &distinct);

    let mut reverse = LshIndex::new(config);
    reverse.insert(&fragment_ids.gamma, &distinct);
    reverse.insert(&fragment_ids.beta, &shared);
    reverse.insert(&fragment_ids.alpha, &shared);

    let expected = CandidatePair::new(fragment_ids.alpha, fragment_ids.beta)
        .expect("distinct ids should form a pair");
    assert_eq!(forward.candidate_pairs(), vec![expected.clone()]);
    assert_eq!(reverse.candidate_pairs(), vec![expected]);
}

/// Check that inserting multiple pairs and bands preserves canonical ordering.
#[rstest]
fn canonical_ordering_across_multiple_pairs_and_bands(
    fragment_ids: FragmentIds,
    shared_signature: Result<MinHashSignature, IndexError>,
    distinct_signature: Result<MinHashSignature, IndexError>,
) {
    let config = LshConfig::new(4, MINHASH_SIZE.div_euclid(4)).expect("LSH config should validate");
    let shared = shared_signature.expect("shared signature should sketch");
    let distinct = distinct_signature.expect("distinct signature should sketch");

    let mut forward = LshIndex::new(config);
    forward.insert(&fragment_ids.alpha, &shared);
    forward.insert(&fragment_ids.beta, &shared);
    forward.insert(&fragment_ids.gamma, &shared);
    forward.insert(&fragment_ids.delta, &distinct);

    let mut reverse = LshIndex::new(config);
    reverse.insert(&fragment_ids.delta, &distinct);
    reverse.insert(&fragment_ids.gamma, &shared);
    reverse.insert(&fragment_ids.beta, &shared);
    reverse.insert(&fragment_ids.alpha, &shared);

    let expected = vec![
        CandidatePair::new(fragment_ids.alpha.clone(), fragment_ids.beta.clone())
            .expect("distinct ids should form a pair"),
        CandidatePair::new(fragment_ids.alpha.clone(), fragment_ids.gamma.clone())
            .expect("distinct ids should form a pair"),
        CandidatePair::new(fragment_ids.beta.clone(), fragment_ids.gamma.clone())
            .expect("distinct ids should form a pair"),
    ];

    assert_eq!(forward.candidate_pairs(), expected);
    assert_eq!(reverse.candidate_pairs(), expected);
}

#[rstest]
fn duplicate_band_collisions_emit_one_pair(
    multi_band_config: Result<LshConfig, IndexError>,
    fragment_ids: FragmentIds,
    identical_signature: Result<MinHashSignature, IndexError>,
) {
    let config = multi_band_config.expect("multi-band config should validate");
    let identical = identical_signature.expect("identical signature should sketch");
    let mut index = LshIndex::new(config);

    index.insert(&fragment_ids.beta, &identical);
    index.insert(&fragment_ids.alpha, &identical);

    assert_eq!(
        index.candidate_pairs(),
        vec![
            CandidatePair::new(fragment_ids.alpha, fragment_ids.beta)
                .expect("distinct ids should form a pair")
        ]
    );
}

#[rstest]
fn self_pairs_are_not_emitted(
    single_band_config: Result<LshConfig, IndexError>,
    fragment_ids: FragmentIds,
) {
    let config = single_band_config.expect("single-band config should validate");
    let signature = sketch(&[2, 4, 6, 8]).expect("signature should sketch");
    let mut index = LshIndex::new(config);

    index.insert(&fragment_ids.alpha, &signature);
    index.insert(&fragment_ids.alpha, &signature);

    assert_eq!(index.candidate_pairs(), [] as [CandidatePair; 0]);
}
