//! Unit and behaviour-driven coverage for bumpy road interval detection.
#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]

// When the lint crate is built with `dylint-driver` enabled (for example, under
// `cargo test --all-features`), this test crate must opt into `rustc_private`
// so the transitive `rustc_*` dependencies can link successfully.
#[cfg(feature = "dylint-driver")]
extern crate rustc_driver;

use std::cell::RefCell;

use bumpy_road_function::analysis::{
    DEFAULT_THRESHOLD,
    Settings,
    Weights,
    detect_bumps,
    normalize_settings,
    top_two_bumps,
};
use rstest::{fixture, rstest};
use rstest_bdd_macros::{given, scenario, then, when};

#[rstest]
#[case::even_window(
    Settings {
        window: 2,
        ..Settings::default()
    },
    Settings::default(),
)]
#[case::zero_window(
    Settings {
        window: 0,
        ..Settings::default()
    },
    Settings::default(),
)]
#[case::negative_threshold(
    Settings {
        threshold: -1.0,
        ..Settings::default()
    },
    Settings::default(),
)]
#[case::min_bump_lines_clamped(
    Settings {
        min_bump_lines: 0,
        ..Settings::default()
    },
    Settings {
        min_bump_lines: 1,
        ..Settings::default()
    },
)]
#[case::negative_weights(
    Settings {
        weights: Weights {
            depth: -1.0,
            predicate: 0.5,
            flow: -0.25,
        },
        ..Settings::default()
    },
    Settings::default(),
)]
/// Check that invalid settings values fall back to their defaults.
fn normalize_settings_falls_back_to_defaults(
    #[case] settings: Settings,
    #[case] expected: Settings,
) {
    let normalized = normalize_settings(settings);
    assert_eq!(normalized, expected);
}

#[rstest]
fn detect_bumps_reports_two_intervals() {
    let smoothed = vec![0.0, 3.0, 3.0, 0.0, 3.1, 3.0];
    let bumps = detect_bumps(&smoothed, 3.0, 2);

    let ranges: Vec<(usize, usize)> = bumps
        .iter()
        .map(|bump| (bump.start_index(), bump.end_index()))
        .collect();
    assert_eq!(ranges, vec![(1, 2), (4, 5)]);
}

#[rstest]
fn detect_bumps_ignores_short_spikes() {
    let smoothed = vec![0.0, 4.0, 0.0];
    let bumps = detect_bumps(&smoothed, 3.0, 2);

    assert_eq!(
        bumps,
        [] as [bumpy_road_function::analysis::BumpInterval; 0]
    );
}

#[rstest]
fn top_two_bumps_prefers_area_then_length() {
    let smoothed = vec![0.0, 4.0, 4.0, 0.0, 10.0, 0.0, 4.0, 4.0, 4.0];
    let bumps = detect_bumps(&smoothed, 3.0, 2);
    let top = top_two_bumps(bumps);

    let ranges: Vec<(usize, usize)> = top
        .iter()
        .map(|bump| (bump.start_index(), bump.end_index()))
        .collect();
    assert_eq!(ranges, vec![(6, 8), (1, 2)]);
}

#[derive(Default)]
struct World {
    signal: RefCell<Vec<f64>>,
    threshold: RefCell<f64>,
    min_bump_lines: RefCell<usize>,
    bumps: RefCell<Vec<bumpy_road_function::analysis::BumpInterval>>,
    settings: RefCell<Settings>,
    normalized: RefCell<Option<Settings>>,
}

#[whitaker_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn world() -> World { World::default() }

#[given("a smoothed signal with two bumps")]
fn given_signal_two_bumps(world: &World) {
    world
        .signal
        .replace(vec![0.0, 3.0, 3.2, 0.0, 3.1, 3.0, 0.0]);
}

#[given("a smoothed signal with one bump")]
fn given_signal_one_bump(world: &World) { world.signal.replace(vec![0.0, 3.0, 3.0, 0.0]); }

#[given("a smoothed signal with a short spike")]
fn given_signal_short_spike(world: &World) { world.signal.replace(vec![0.0, 4.0, 0.0]); }

#[given("the threshold is {threshold:f64}")]
fn given_threshold(world: &World, threshold: f64) { world.threshold.replace(threshold); }

#[given("the minimum bump length is {min_lines}")]
fn given_min_bump_lines(world: &World, min_lines: usize) {
    world.min_bump_lines.replace(min_lines);
}

#[when("I detect bumps")]
fn when_detect(world: &World) {
    let signal = world.signal.borrow();
    let threshold = *world.threshold.borrow();
    let min_lines = *world.min_bump_lines.borrow();
    let bumps = detect_bumps(&signal, threshold, min_lines);
    world.bumps.replace(bumps);
}

#[then("{count} bumps are reported")]
fn then_bump_count(world: &World, count: usize) {
    assert_eq!(world.bumps.borrow().len(), count);
}

#[given("default settings")]
fn given_default_settings(world: &World) { world.settings.replace(Settings::default()); }

#[when("the smoothing window is set to {window}")]
fn when_set_window(world: &World, window: usize) { world.settings.borrow_mut().window = window; }

#[when("the threshold is set to {threshold:f64}")]
fn when_set_threshold(world: &World, threshold: f64) {
    world.settings.borrow_mut().threshold = threshold;
}

/// Normalize the configured settings and save the result for assertions.
#[when("I normalize the settings")]
fn when_normalize(world: &World) {
    let settings = *world.settings.borrow();
    let normalized = normalize_settings(settings);
    world.normalized.replace(Some(normalized));
}

#[then("the window becomes {window}")]
fn then_window(world: &World, window: usize) {
    let settings = world
        .normalized
        .borrow()
        .expect("settings should be normalized");
    assert_eq!(settings.window, window);
}

#[then("the threshold becomes {threshold:f64}")]
fn then_threshold(world: &World, threshold: f64) {
    let settings = world
        .normalized
        .borrow()
        .expect("settings should be normalized");
    // Compare bit patterns: the assertion is that the configured value
    // round-tripped through parsing unchanged, which is exact equality of
    // representation rather than numeric proximity.
    assert_eq!(
        settings.threshold.to_bits(),
        threshold.to_bits(),
        "the normalized threshold should match the configured value exactly",
    );
}

#[scenario(path = "tests/features/bumpy_road.feature", index = 0)]
fn scenario_two_bumps(world: World) {
    // `rstest-bdd` binds the fixture through this argument, even though the
    // step functions perform the assertions.
    let _ = world;
}

#[scenario(path = "tests/features/bumpy_road.feature", index = 1)]
fn scenario_one_bump(world: World) {
    // `rstest-bdd` binds the fixture through this argument, even though the
    // step functions perform the assertions.
    let _ = world;
}

#[scenario(path = "tests/features/bumpy_road.feature", index = 2)]
fn scenario_short_spike(world: World) {
    // `rstest-bdd` binds the fixture through this argument, even though the
    // step functions perform the assertions.
    let _ = world;
}

#[scenario(path = "tests/features/bumpy_road.feature", index = 3)]
fn scenario_even_window(world: World) {
    // `rstest-bdd` binds the fixture through this argument, even though the
    // step functions perform the assertions.
    let _ = world;
}

#[scenario(path = "tests/features/bumpy_road.feature", index = 4)]
fn scenario_negative_threshold(world: World) {
    // `rstest-bdd` binds the fixture through this argument, even though the
    // step functions perform the assertions.
    let _ = world;
}

/// Guards against threshold drift between the canonical constant and the UI
/// test configuration. The `ui/dylint.toml` threshold must equal
/// [`DEFAULT_THRESHOLD`] so fixtures exercise the production default.
#[rstest]
fn ui_dylint_toml_threshold_matches_default() {
    let root =
        match whitaker_common::test_support::fixture_fs::open_root(env!("CARGO_MANIFEST_DIR")) {
            Ok(root) => root,
            Err(err) => panic!("failed to open the crate root: {err}"),
        };
    let contents = match root.read_to_string("ui/dylint.toml") {
        Ok(contents) => contents,
        Err(err) => panic!("failed to read ui/dylint.toml: {err}"),
    };
    let table: toml::Value =
        toml::from_str(&contents).expect("ui/dylint.toml should parse as TOML");

    let threshold = table
        .get("bumpy_road_function")
        .and_then(|section| section.get("threshold"))
        .and_then(toml::Value::as_float)
        .expect("ui/dylint.toml should contain [bumpy_road_function].threshold");

    // Bit-pattern comparison: this pins the fixture to the constant exactly,
    // so any drift in either is caught rather than tolerated.
    assert_eq!(
        threshold.to_bits(),
        DEFAULT_THRESHOLD.to_bits(),
        concat!(
            "ui/dylint.toml threshold must equal DEFAULT_THRESHOLD; ",
            "update the config file or the constant to keep them in sync"
        )
    );
}
