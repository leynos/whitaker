//! A run after a cache restore, and a driver replaced during a run.
//!
//! The restore tests are the behaviour consumers pay for: a verified driver
//! put back by `actions/cache` must take the warm path. The replacement test
//! keeps the other half honest: a driver Dylint rebuilds during a run is still
//! noticed, even when its bytes are the ones already verified.

use metrics_util::debugging::{DebugValue, DebuggingRecorder};

use super::{fixture::Installed, *};
use crate::bootstrap::{
    driver_run::execute,
    telemetry::{DRIVER_BUILD_TOTAL, RUN_TOTAL},
};

/// Recreate `path` with its own bytes, as a cache restore does.
///
/// A new file renamed into place has a new inode and creation time.
fn restore_in_place(path: &camino::Utf8Path) -> std::io::Result<()> {
    let bytes = std::fs::read(path)?;
    let partial = path.with_extension("restored");
    std::fs::write(&partial, &bytes)?;
    std::fs::rename(&partial, path)
}

/// Return whether `counts` counted a run on the `driver` path.
fn has_run_path(counts: &[super::Recorded], driver: &str) -> bool {
    counts.iter().any(|(key, _, _, value)| {
        key.key().name() == RUN_TOTAL
            && key
                .key()
                .labels()
                .any(|label| label.key() == "driver" && label.value() == driver)
            && matches!(value, DebugValue::Counter(count) if *count > 0)
    })
}

/// Run twice with the driver and marker recreated between the runs.
///
/// The second run must take the warm path and build nothing.
#[test]
fn a_run_after_a_cache_restore_is_warm_and_builds_nothing() {
    let installed = Installed::new().expect("build the installation");
    let cargo = installed.cargo(true).expect("write stub cargo");
    let prepared =
        prepare(&installed.layout, cargo.as_os_str(), RunOptions::default()).expect("prepare");
    execute(&prepared, cargo.as_os_str(), &[]).expect("the first run builds the driver");
    let toolchain_dir = prepared.slot.dir().join(prepared.slot.toolchain());
    let identity = prepared.slot.driver_identity().expect("inspect the slot");
    restore_in_place(&toolchain_dir.join("dylint-driver")).expect("restore the driver");
    let marker = prepared
        .slot
        .dir()
        .join(format!(".{}.ready", prepared.slot.toolchain()));
    restore_in_place(&marker).expect("restore the marker");
    assert_ne!(
        prepared.slot.driver_identity().expect("inspect again"),
        identity,
        "the restored driver is a different file"
    );
    let recorder = DebuggingRecorder::new();
    let snapshotter = recorder.snapshotter();

    let finished =
        metrics::with_local_recorder(&recorder, || execute(&prepared, cargo.as_os_str(), &[]))
            .expect("the run after the restore");

    let counts = snapshotter.snapshot().into_vec();
    assert!(
        has_run_path(&counts, "warm"),
        "the run after a restore must take the warm path: {counts:#?}"
    );
    assert!(!finished.built_driver, "a restored driver is not rebuilt");
    assert!(
        !counts
            .iter()
            .any(|(key, ..)| key.key().name() == DRIVER_BUILD_TOTAL),
        "a warm run builds nothing"
    );
}

/// Write a stub `cargo` that, when it runs, replaces the driver with a new file
/// holding `contents`, as Dylint does when it re-probes and rebuilds.
fn replacing_cargo(installed: &Installed, contents: &str) -> std::io::Result<camino::Utf8PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = installed.layout.data_root().join("cargo-replaces");
    let script = format!(
        r#"#!/usr/bin/env bash
if [[ "$1" == dylint && "$2" == --version ]]; then
    echo "cargo-dylint 6.3.0"
    exit 0
fi
driver="$DYLINT_DRIVER_PATH/{toolchain}/dylint-driver"
if [[ -s "$driver" ]]; then
    printf '{contents}' >"$driver.partial"
    mv "$driver.partial" "$driver"
else
    mkdir -p "$(dirname "$driver")"
    printf 'driver' >"$driver"
fi
"#,
        toolchain = crate::test_utils::FIXTURE_TOOLCHAIN,
    );
    std::fs::write(&path, script)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    Ok(path)
}

/// Report a build when a warm run's child persists a new driver.
///
/// It holds whether the bytes differ or not: the persisted marker compares
/// content, but the run still has to notice that Dylint rebuilt.
#[rstest::rstest]
#[case::other_bytes("rebuilt")]
#[case::identical_bytes("driver")]
fn a_driver_replaced_during_a_warm_run_is_reported(#[case] contents: &str) {
    let installed = Installed::new().expect("build the installation");
    let cargo = replacing_cargo(&installed, contents).expect("write the stub");
    let prepared =
        prepare(&installed.layout, cargo.as_os_str(), RunOptions::default()).expect("prepare");
    execute(&prepared, cargo.as_os_str(), &[]).expect("the first run builds the driver");

    let finished = execute(&prepared, cargo.as_os_str(), &[]).expect("the warm run");

    assert!(
        finished.built_driver,
        "the child replaced the driver, so the run built one"
    );
    assert!(
        prepared.slot.is_ready().expect("inspect the slot"),
        "the verified replacement is marked ready"
    );
}
