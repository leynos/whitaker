//! Unit coverage for token-pass acceptance and Run 0 emission.

use whitaker_sarif::{Region, WHK001_ID, WHK002_ID};

use super::{
    AcceptedPair,
    Run0Error,
    SimilarityThreshold,
    TokenPassConfig,
    accept_candidate_pairs,
    emit_run0,
    score::SimilarityRatio,
};
use crate::{
    CandidatePair,
    NormProfile,
    pair_result::region_for_range,
    test_support::{FragmentInput, config, fragment, pair},
};

/// Build two fragments and accept their candidate pair under `cfg`.
///
/// # Errors
///
/// Return the typed acceptance error when the candidate pair is invalid.
fn build_pair_and_accept(
    left: &FragmentInput<'_>,
    right: &FragmentInput<'_>,
    cfg: &TokenPassConfig,
) -> Result<Vec<AcceptedPair>, Run0Error> {
    let fragments = vec![fragment(left), fragment(right)];
    let candidates: Vec<CandidatePair> = pair("alpha", "beta").into_iter().collect();
    accept_candidate_pairs(&fragments, &candidates, cfg)
}

/// Assert that exactly one accepted pair has the expected profile and score.
fn assert_single_accepted(
    accepted: &[AcceptedPair],
    expected_profile: NormProfile,
    expected_score: SimilarityRatio,
) {
    let [only] = accepted else {
        panic!("exactly one accepted pair should be present");
    };
    assert_eq!(only.profile(), expected_profile);
    assert_eq!(only.score(), expected_score);
}

/// Resolve the region for `range`, panicking with context on failure.
///
/// This helper keeps range failures visible in tests that expect valid fixture
/// spans; invalid ranges and UTF-8 boundaries are covered through the typed
/// error-returning API instead.
fn assert_region(id: &str, source: &str, range: std::ops::Range<usize>, expected: &Region) {
    match region_for_range(id, source, range) {
        Ok(region) => assert_eq!(&region, expected),
        Err(error) => panic!("unexpected region error for fragment '{id}': {error}"),
    }
}

#[test]
fn boundary_threshold_accepts_type1_pair() {
    let accepted = build_pair_and_accept(
        &FragmentInput {
            id: "alpha",
            profile: NormProfile::T1,
            file_uri: "src/a.rs",
            source_text: "fn a() {}\n",
            hashes: &[(1, 0..8), (2, 0..8)],
        },
        &FragmentInput {
            id: "beta",
            profile: NormProfile::T1,
            file_uri: "src/b.rs",
            source_text: "fn b() {}\n",
            hashes: &[(1, 0..8), (2, 0..8)],
        },
        &config(),
    )
    .expect("candidate acceptance should succeed");

    assert_single_accepted(&accepted, NormProfile::T1, SimilarityRatio::new(2, 2));
}

#[test]
fn boundary_threshold_accepts_type2_pair() {
    let config = config().with_type2_threshold(
        SimilarityThreshold::new("type2", 1, 3).expect("type2 threshold should validate"),
    );
    let accepted = build_pair_and_accept(
        &FragmentInput {
            id: "alpha",
            profile: NormProfile::T2,
            file_uri: "src/a.rs",
            source_text: "fn a(x: i32) {}\n",
            hashes: &[(1, 0..15), (2, 0..15)],
        },
        &FragmentInput {
            id: "beta",
            profile: NormProfile::T2,
            file_uri: "src/b.rs",
            source_text: "fn b(y: i32) {}\n",
            hashes: &[(1, 0..15), (3, 0..15)],
        },
        &config,
    )
    .expect("candidate acceptance should succeed");

    assert_single_accepted(&accepted, NormProfile::T2, SimilarityRatio::new(1, 3));
}

#[test]
fn just_below_threshold_is_rejected() {
    let accepted = build_pair_and_accept(
        &FragmentInput {
            id: "alpha",
            profile: NormProfile::T2,
            file_uri: "src/a.rs",
            source_text: "fn a(x: i32) {}\n",
            hashes: &[(1, 0..15), (2, 0..15)],
        },
        &FragmentInput {
            id: "beta",
            profile: NormProfile::T2,
            file_uri: "src/b.rs",
            source_text: "fn b(y: i32) {}\n",
            hashes: &[(1, 0..15), (3, 0..15)],
        },
        &config(),
    )
    .expect("candidate acceptance should succeed");

    assert_eq!(accepted, [] as [AcceptedPair; 0]);
}

#[test]
fn single_line_region_uses_one_based_columns() {
    // SARIF's `endColumn` is exclusive, so an eight-byte region starting at
    // column one ends at column nine.
    assert_region(
        "alpha",
        "fn a() {}\n",
        0..8,
        &Region {
            start_line: 1,
            start_column: Some(1),
            end_line: Some(1),
            end_column: Some(9),
            byte_offset: Some(0),
            byte_length: Some(8),
        },
    );
}

#[test]
fn multi_line_region_tracks_trailing_newline() {
    // The region covers `    value();` and the newline after it, so the
    // exclusive end lands one UTF-16 unit into line three.
    assert_region(
        "alpha",
        "fn alpha() {\n    value();\n}\n",
        13..27,
        &Region {
            start_line: 2,
            start_column: Some(1),
            end_line: Some(3),
            end_column: Some(2),
            byte_offset: Some(13),
            byte_length: Some(14),
        },
    );
}

/// Verify that run0 emits primary and related SARIF locations.
#[test]
fn emit_run0_uses_primary_and_related_locations() {
    let fragments = vec![
        fragment(&FragmentInput {
            id: "alpha",
            profile: NormProfile::T1,
            file_uri: "src/a.rs",
            source_text: "fn a() {}\n",
            hashes: &[(11, 0..8)],
        }),
        fragment(&FragmentInput {
            id: "beta",
            profile: NormProfile::T1,
            file_uri: "src/b.rs",
            source_text: "fn b() {}\n",
            hashes: &[(11, 0..8)],
        }),
    ];
    let accepted = vec![AcceptedPair::new(
        pair("alpha", "beta").expect("alpha and beta are distinct"),
        NormProfile::T1,
        SimilarityRatio::new(1, 1),
    )];

    let run = emit_run0(&fragments, &accepted, &config()).expect("Run 0 emission should succeed");

    let [result] = run.results.as_slice() else {
        panic!("expected exactly one result");
    };
    assert_eq!(result.rule_id, WHK001_ID);
    assert_eq!(result.locations.len(), 1);
    assert_eq!(result.related_locations.len(), 1);
    let location = result
        .locations
        .first()
        .expect("primary location should be present");
    assert_eq!(location.physical_location.artefact_location.uri, "src/a.rs");
    let related = result
        .related_locations
        .first()
        .expect("related location should be present");
    assert_eq!(related.physical_location.artefact_location.uri, "src/b.rs");
}

/// Check that emitted results are sorted and duplicate results are removed.
#[test]
fn emit_run0_sorts_and_deduplicates_results() {
    let fragments = vec![
        fragment(&FragmentInput {
            id: "alpha",
            profile: NormProfile::T1,
            file_uri: "src/a.rs",
            source_text: "fn a() {}\n",
            hashes: &[(11, 0..8)],
        }),
        fragment(&FragmentInput {
            id: "beta",
            profile: NormProfile::T1,
            file_uri: "src/b.rs",
            source_text: "fn b() {}\n",
            hashes: &[(11, 0..8)],
        }),
        fragment(&FragmentInput {
            id: "gamma",
            profile: NormProfile::T2,
            file_uri: "src/c.rs",
            source_text: "fn c(x: i32) {}\n",
            hashes: &[(1, 0..15), (2, 0..15)],
        }),
        fragment(&FragmentInput {
            id: "delta",
            profile: NormProfile::T2,
            file_uri: "src/d.rs",
            source_text: "fn d(y: i32) {}\n",
            hashes: &[(1, 0..15), (2, 0..15)],
        }),
    ];
    let accepted = vec![
        AcceptedPair::new(
            pair("gamma", "delta").expect("gamma and delta are distinct"),
            NormProfile::T2,
            SimilarityRatio::new(2, 2),
        ),
        AcceptedPair::new(
            pair("beta", "alpha").expect("beta and alpha are distinct"),
            NormProfile::T1,
            SimilarityRatio::new(1, 1),
        ),
        AcceptedPair::new(
            pair("alpha", "beta").expect("alpha and beta are distinct"),
            NormProfile::T1,
            SimilarityRatio::new(1, 1),
        ),
    ];

    let run = emit_run0(&fragments, &accepted, &config()).expect("Run 0 emission should succeed");

    assert_eq!(run.results.len(), 2);
    let [first, second] = run.results.as_slice() else {
        panic!("expected exactly two results");
    };
    assert_eq!(first.rule_id, WHK001_ID);
    assert_eq!(second.rule_id, WHK002_ID);
}

#[test]
fn invalid_range_produces_typed_error() {
    let error =
        region_for_range("alpha", "fn a() {}\n", 9..12).expect_err("invalid range must error");

    match error {
        Run0Error::InvalidFingerprintRange {
            fragment_id,
            start,
            end,
            source_len,
        } => {
            assert_eq!(fragment_id, "alpha");
            assert_eq!(start, 9);
            assert_eq!(end, 12);
            assert_eq!(source_len, 10);
        }
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn invalid_utf8_boundary_produces_typed_error() {
    // "á" = 2 bytes in UTF-8; index 2 is in the middle of that code point
    let source = "aáb";
    let mid = 2; // inside "á" byte sequence
    let error =
        region_for_range("alpha", source, 0..mid).expect_err("invalid utf-8 boundary must error");

    match error {
        Run0Error::InvalidUtf8Boundary { fragment_id } => {
            assert_eq!(fragment_id, "alpha");
        }
        other => panic!("unexpected error: {other}"),
    }
}

/// Check that emission reports a typed error when a fragment is missing.
#[test]
fn missing_fragment_produces_typed_error() {
    let fragments = vec![fragment(&FragmentInput {
        id: "alpha",
        profile: NormProfile::T1,
        file_uri: "src/a.rs",
        source_text: "fn a() {}\n",
        hashes: &[(1, 0..8), (2, 0..8)],
    })];
    let candidates = vec![pair("alpha", "beta").expect("alpha and beta are distinct")];

    let error = accept_candidate_pairs(&fragments, &candidates, &config())
        .expect_err("missing fragment must error");

    match error {
        Run0Error::MissingFragment { fragment_id } => {
            assert_eq!(fragment_id, "beta");
        }
        other => panic!("unexpected error: {other}"),
    }
}

/// Check that emission reports a typed error for mixed normalization profiles.
#[test]
fn mixed_profiles_produces_typed_error() {
    let fragments = vec![
        fragment(&FragmentInput {
            id: "alpha",
            profile: NormProfile::T1,
            file_uri: "src/a.rs",
            source_text: "fn a() {}\n",
            hashes: &[(1, 0..8), (2, 0..8)],
        }),
        fragment(&FragmentInput {
            id: "beta",
            profile: NormProfile::T2,
            file_uri: "src/b.rs",
            source_text: "fn b() {}\n",
            hashes: &[(1, 0..8), (2, 0..8)],
        }),
    ];
    let candidates = vec![pair("alpha", "beta").expect("alpha and beta are distinct")];

    let error = accept_candidate_pairs(&fragments, &candidates, &config())
        .expect_err("mixed profiles must error");

    match error {
        Run0Error::MixedProfiles {
            left_fragment,
            right_fragment,
        } => {
            assert_eq!(left_fragment, "alpha");
            assert_eq!(right_fragment, "beta");
        }
        other => panic!("unexpected error: {other}"),
    }
}
