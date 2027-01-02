//! Unit tests for bounded outcome reading.
//!
//! These cover symlink, FIFO and path-swap refusals through the authoritative
//! no-follow open, the retained handle under a later replacement, and the
//! racing reader.

#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
use super::*;

#[cfg(unix)]
fn symlink_file(target: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).expect("the test symlink must be creatable");
}

#[cfg(unix)]
#[test]
fn opening_a_symlink_outcome_is_refused_without_following_it() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let target = directory.path().join("target.json");
    std::fs::write(&target, b"sentinel").expect("the target must be writable");
    let link = directory.path().join("outcome.json");
    symlink_file(&target, &link);
    let outcome = Utf8Path::from_path(&link).expect("the test path must be UTF-8");
    let violation = read_outcome_file(outcome).expect_err("a symlink must be refused");
    assert!(
        matches!(violation, OutcomeFailure::NotRegular),
        "opening a symlink must be a non-regular refusal, not `{violation:?}`"
    );
}

#[cfg(unix)]
#[test]
fn opening_a_fifo_outcome_does_not_block() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let fifo = directory.path().join("outcome.json");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo must run");
    assert!(status.success(), "mkfifo must create the FIFO");
    let outcome = Utf8Path::from_path(&fifo).expect("the test path must be UTF-8");
    let started = Instant::now();
    let violation = read_outcome_file(outcome).expect_err("a FIFO must be refused");
    assert!(
        matches!(violation, OutcomeFailure::NotRegular),
        "opening a FIFO must be a non-regular refusal, not `{violation:?}`"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the non-blocking open must return immediately"
    );
}

#[cfg(unix)]
#[test]
fn a_relative_symlink_after_inspection_is_refused_as_non_regular() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = directory.path().join("outcome.json");
    let target = directory.path().join("target.json");
    let swap = directory.path().join("swap.json");
    std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
    std::fs::write(&target, b"sentinel").expect("the target must be writable");
    let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
        .expect("the parent directory must open");
    symlink_file(std::path::Path::new("target.json"), &swap);
    std::fs::rename(&swap, &outcome).expect("the symlink swap must land");
    let violation =
        open_inspected(&parent, "outcome.json").expect_err("a swapped symlink is refused");
    assert!(
        matches!(violation, OutcomeFailure::NotRegular),
        "a swapped relative symlink must be a non-regular refusal, not `{violation:?}`"
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_after_inspection_is_refused_without_blocking() {
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = directory.path().join("outcome.json");
    let fifo = directory.path().join("swap.fifo");
    std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo must run");
    assert!(status.success(), "mkfifo must create the FIFO");
    let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
        .expect("the parent directory must open");
    std::fs::rename(&fifo, &outcome).expect("the FIFO swap must land");
    let started = Instant::now();
    let violation = open_inspected(&parent, "outcome.json").expect_err("a swapped FIFO is refused");
    assert!(
        matches!(violation, OutcomeFailure::NotRegular),
        "a swapped FIFO must be a non-regular refusal, not `{violation:?}`"
    );
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the non-blocking open must not wait on the swapped FIFO"
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_to_the_renamed_inspected_file_is_refused() {
    // The no-follow open is authoritative: a swap that renames the inspected
    // file and links the old name to it is refused at the open, not followed
    // to the same inode.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = directory.path().join("outcome.json");
    let renamed = directory.path().join("renamed.json");
    std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
    let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
        .expect("the parent directory must open");
    std::fs::rename(&outcome, &renamed).expect("the inspected file must be renamed");
    symlink_file(std::path::Path::new("renamed.json"), &outcome);
    let violation = open_inspected(&parent, "outcome.json")
        .expect_err("a symlink to the renamed inspected file is refused");
    assert!(
        matches!(violation, OutcomeFailure::NotRegular),
        "a same-inode symlink swap must be a non-regular refusal, not `{violation:?}`"
    );
}

#[cfg(unix)]
#[test]
fn the_opened_handle_keeps_the_inspected_file_under_a_replacement() {
    use std::io::Read as _;
    // Once the no-follow open returns, the retained handle names the inspected
    // file object. Replacing the name afterwards, even with a same-sized file
    // that reuses the inode, cannot redirect a read from that handle.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = directory.path().join("outcome.json");
    std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
    let parent = Dir::open_ambient_dir(directory.path(), ambient_authority())
        .expect("the parent directory must open");
    let mut opened = open_inspected(&parent, "outcome.json")
        .expect("the regular outcome must open")
        .expect("the outcome must be present");
    std::fs::remove_file(&outcome).expect("the outcome must be removable");
    std::fs::write(&outcome, b"forged").expect("the replacement must be writable");
    let mut bytes = Vec::new();
    opened
        .read_to_end(&mut bytes)
        .expect("the retained handle must read");
    assert_eq!(
        bytes.as_slice(),
        b"agreed",
        "the retained handle must read the inspected file, not the replacement"
    );
}

#[cfg(unix)]
#[test]
fn a_path_swapped_to_a_symlink_is_never_followed() {
    // Race a reader against a path replacement that alternates between a
    // regular file and a symlink to another regular file. Every read must
    // return the regular bytes or refuse the symlink, never the target's.
    let directory = tempfile::tempdir().expect("a temporary directory must be creatable");
    let outcome = directory.path().join("outcome.json");
    let target = directory.path().join("target.json");
    std::fs::write(&outcome, b"agreed").expect("the outcome must be writable");
    std::fs::write(&target, b"sentinel").expect("the target must be writable");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let thread_stop = std::sync::Arc::clone(&stop);
    let thread_outcome = outcome.clone();
    let thread_target = target.clone();
    let directory_path = directory.path().to_path_buf();
    let swapper = std::thread::spawn(move || {
        let link = directory_path.join("swap-link.json");
        let regular = directory_path.join("swap-regular.json");
        while !thread_stop.load(std::sync::atomic::Ordering::Relaxed) {
            symlink_file(&thread_target, &link);
            std::fs::rename(&link, &thread_outcome).expect("the symlink swap must land");
            std::fs::write(&regular, b"agreed").expect("the replacement must be writable");
            std::fs::rename(&regular, &thread_outcome).expect("the regular swap must land");
        }
    });
    let outcome_path = Utf8Path::from_path(&outcome).expect("the test path must be UTF-8");
    for _ in 0..100 {
        let started = Instant::now();
        let result = read_outcome(
            BackendName::new("double-racing"),
            outcome_path,
            started,
            Duration::from_secs(2),
        );
        match result {
            Ok(Some(bytes)) => assert_eq!(
                bytes.as_slice(),
                b"agreed",
                "the reader must never follow the symlink to its target"
            ),
            Ok(None) => {}
            Err(error) => assert_eq!(
                error.diagnostic_key(),
                "spike.harness.outcome.malformed",
                "a raced symlink must be refused as non-regular, got {error}"
            ),
        }
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    swapper.join().expect("the swapping thread must finish");
}
