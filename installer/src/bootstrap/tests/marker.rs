//! What the ready marker vouches for: a driver's content, not its file.
//!
//! A cache restore, a copied bootstrap directory and a downloaded driver all
//! recreate the file, so each of them gives it a new inode and creation time.
//! The marker must call such a driver ready exactly when its bytes are the ones
//! that were verified, and cold when they are not.

use camino::Utf8Path;

use super::{temp_root, write_driver};
use crate::bootstrap::DriverSlot;

const TOOLCHAIN: &str = "nightly-2026-05-28";

/// Rename a new file holding `contents` over the driver, as Dylint and a cache
/// restore both do, so the driver gets a new inode and creation time.
fn replace_driver(root: &Utf8Path, contents: &[u8]) {
    let dir = root.join(TOOLCHAIN);
    let driver = dir.join("dylint-driver");
    // Keep the original alive so the replacement cannot reuse its inode.
    std::fs::hard_link(&driver, dir.join("dylint-driver.original")).expect("keep the original");
    // Creation times have 100 ns resolution on Windows; make the gap certain.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let partial = dir.join("dylint-driver.partial");
    std::fs::write(&partial, contents).expect("write the replacement");
    std::fs::rename(&partial, &driver).expect("persist the replacement");
}

/// A slot holding a driver with `contents`, marked ready.
fn ready_slot(root: &Utf8Path, contents: &[u8]) -> DriverSlot {
    let slot = DriverSlot::new(root, TOOLCHAIN);
    write_driver(root, TOOLCHAIN, contents);
    slot.mark_ready().expect("mark ready");
    assert!(slot.is_ready().expect("inspect the slot"));
    slot
}

/// Regression: the marker once named the driver file, so a cache restore, which
/// recreates the file with the same bytes, made a verified driver cold and
/// every consumer rebuilt it on every run.
#[test]
fn a_restored_driver_with_the_same_bytes_is_ready() {
    let (_dir, root) = temp_root();
    let slot = ready_slot(&root, b"driver");
    let identity = slot.driver_identity().expect("inspect the slot");

    replace_driver(&root, b"driver");

    assert_ne!(
        slot.driver_identity().expect("inspect again"),
        identity,
        "the replacement is a different file, as a restore would leave it"
    );
    assert!(
        slot.is_ready().expect("inspect the slot"),
        "the bytes are the verified ones"
    );
}

#[test]
fn a_copied_slot_is_ready_where_it_lands() {
    let (_dir, root) = temp_root();
    ready_slot(&root.join("first"), b"driver");
    let copy = root.join("second");
    std::fs::create_dir_all(copy.join(TOOLCHAIN)).expect("create the copy");
    for name in [
        format!(".{TOOLCHAIN}.ready"),
        format!("{TOOLCHAIN}/dylint-driver"),
    ] {
        std::fs::copy(root.join("first").join(&name), copy.join(&name)).expect("copy");
    }

    let restored = DriverSlot::new(&copy, TOOLCHAIN);

    assert!(restored.is_ready().expect("inspect the copy"));
}

#[test]
fn a_driver_with_other_bytes_is_not_ready_until_marked_again() {
    let (_dir, root) = temp_root();
    let slot = ready_slot(&root, b"driver");

    replace_driver(&root, b"rebuilt");

    assert!(!slot.is_ready().expect("inspect the slot"));
    slot.mark_ready().expect("mark the replacement ready");
    assert!(slot.is_ready().expect("inspect the slot"));
}

/// A change that keeps the length is the case a length-only check would miss.
#[test]
fn a_driver_changed_without_changing_its_length_is_not_ready() {
    let (_dir, root) = temp_root();
    let slot = ready_slot(&root, b"driver");

    replace_driver(&root, b"drivex");

    assert!(!slot.is_ready().expect("inspect the slot"));
}

#[test]
fn a_marker_without_a_driver_is_not_ready() {
    let (_dir, root) = temp_root();
    let slot = ready_slot(&root, b"driver");
    slot.remove_driver().expect("remove the driver");

    assert!(!slot.is_ready().expect("absence is not an error"));
}

/// An earlier release recorded which file the driver was. Its marker cannot
/// vouch for any content, so the slot is cold once and the next marker is the
/// current kind.
#[test]
fn a_file_identity_marker_from_an_earlier_release_is_cold() {
    let (_dir, root) = temp_root();
    let slot = DriverSlot::new(&root, TOOLCHAIN);
    write_driver(&root, TOOLCHAIN, b"driver");
    std::fs::write(
        root.join(format!(".{TOOLCHAIN}.ready")),
        "len=6 modified=1795000000000000000 created=- file=64768:131",
    )
    .expect("write the old marker");

    assert!(!slot.is_ready().expect("inspect the slot"));
    assert_eq!(slot.ready_digest().expect("read the marker"), None);

    slot.mark_ready().expect("record the current marker");
    assert!(slot.is_ready().expect("inspect the slot"));
}

#[test]
fn a_marker_with_trailing_fields_is_not_ready() {
    let (_dir, root) = temp_root();
    let slot = ready_slot(&root, b"driver");
    let marker = root.join(format!(".{TOOLCHAIN}.ready"));
    let record = std::fs::read_to_string(&marker).expect("read the marker");
    std::fs::write(&marker, format!("{record} file=1:2")).expect("extend the marker");

    assert!(!slot.is_ready().expect("inspect the slot"));
}
