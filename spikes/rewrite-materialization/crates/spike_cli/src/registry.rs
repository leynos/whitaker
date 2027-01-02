//! The backend registry: names to implementations.
//!
//! Every test double is registered unconditionally. The spike binary is never
//! shipped, so a feature gate would buy nothing and would make `compare`
//! silently vacuous when the feature was off — the worst outcome for a harness
//! whose whole job is to fail loudly.
//!
//! 14.1.2 adds one line per real backend here, and nothing else changes: the
//! backend package depends on `spike_contract` only, and the harness never
//! learns its name.

use spike_contract::SpikeBackend;
use spike_test_backends::ReplayPlan;

/// Return every registered backend, in name order.
pub fn backends() -> Vec<Box<dyn SpikeBackend>> { spike_test_backends::all() }

/// Return the backend named `name`, if one is registered.
pub fn backend(name: &str) -> Option<Box<dyn SpikeBackend>> {
    spike_test_backends::with_replay_named(name, &ReplayPlan::default())
}

/// Return the backend named `name`, configured with `replay`.
///
/// The registry hands each backend the one piece of state a double needs: the
/// manifest's correct answer. It stays here rather than in `spike_contract` so
/// the production contract never learns that a test double exists.
pub fn backend_with_replay(name: &str, replay: &ReplayPlan) -> Option<Box<dyn SpikeBackend>> {
    spike_test_backends::with_replay_named(name, replay)
}

/// Return every registered backend's name, in name order.
pub fn names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = backends().iter().map(|backend| backend.name()).collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The doubles `EP-M4a` requires. Naming them here rather than trusting
    /// the registry makes a dropped double a test failure rather than a
    /// silently smaller conformance suite.
    const REQUIRED_DOUBLES: &[&str] = &[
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
    fn every_required_double_is_registered() {
        let registered = names();
        let missing: Vec<&&str> = REQUIRED_DOUBLES
            .iter()
            .filter(|required| !registered.contains(required))
            .collect();
        assert!(
            missing.is_empty(),
            "every double must be registered, missing {missing:?}"
        );
    }

    #[test]
    fn every_registered_name_starts_with_the_double_prefix() {
        // In this item the registry holds only doubles. When 14.1.2 adds a
        // real backend this test becomes the place to record its name.
        for name in names() {
            assert!(
                spike_contract::is_test_double(name),
                "`{name}` must be a recognized test double in this item"
            );
        }
    }

    #[test]
    fn names_are_unique_and_sorted() {
        let registered = names();
        let mut sorted = registered.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted, registered,
            "registry names must be unique and sorted"
        );
    }

    #[test]
    fn an_unknown_backend_does_not_resolve() {
        assert!(
            backend("double-missing").is_none(),
            "an unregistered name must not resolve"
        );
        assert!(
            backend("double-replay").is_some(),
            "a registered name must resolve"
        );
    }

    #[test]
    fn every_double_reports_the_name_it_is_registered_under() {
        for name in names() {
            let backend = backend(name).expect("a registered name must resolve");
            assert_eq!(
                backend.name(),
                name,
                "a backend must report the name it is registered under"
            );
        }
    }
}
