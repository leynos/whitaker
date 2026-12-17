//! The registry-completeness guard.
//!
//! An unregistered double is a silently smaller conformance suite: the
//! pipeline would run whatever the registry holds and report a green run that
//! never exercised the fault the missing double represented. This test names
//! every required double explicitly so that dropping one is a failure rather
//! than a smaller run.

use spike_contract::is_test_double;

/// The doubles `EP-M4a` specifies, in name order.
const REQUIRED: &[&str] = &[
    "double-exit-failure",
    "double-flaky-rejection",
    "double-flooding",
    "double-hanging",
    "double-hash-order",
    "double-overlapping",
    "double-panicking",
    "double-replay",
    "double-source-auditor",
    "double-stale-blind",
    "double-widening",
    "double-wrong-kind",
];

#[test]
fn the_test_backend_package_exposes_every_required_double() {
    let mut registered: Vec<&str> = spike_test_backends::all()
        .iter()
        .map(|backend| backend.name())
        .collect();
    registered.sort_unstable();
    let mut expected = REQUIRED.to_vec();
    expected.sort_unstable();
    assert_eq!(
        registered, expected,
        "the test-backend package must expose exactly the doubles the plan specifies"
    );
}

#[test]
fn every_double_is_named_as_a_double() {
    for backend in spike_test_backends::all() {
        assert!(
            is_test_double(backend.name()),
            "`{}` must carry the `double-` prefix so a report can tell it from a real backend",
            backend.name()
        );
    }
}
