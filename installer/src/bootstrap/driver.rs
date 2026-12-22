//! The identity-keyed directory one Dylint driver is built into.
//!
//! A slot is `<bootstrap>/drivers/dylint-<version>/clippy-<commit>/`, which
//! `run` exports as `DYLINT_DRIVER_PATH`. Dylint adds the toolchain directory
//! itself. Changing the Dylint release or the Clippy snapshot therefore selects
//! a different slot rather than reusing a driver built from other inputs.
//!
//! Construction is serialized with a lock file per toolchain. A run that finds
//! a ready driver takes the lock shared, so warm runs proceed in parallel. A
//! cold run takes it exclusively, re-checks, builds, and writes the ready
//! marker only after the driver exists. A driver without a marker, left by an
//! interrupted build or by a tool outside Whitaker, is treated as cold.
//!
//! The marker records the driver's length and SHA-256, not which file it is.
//! A CI cache restore or a copied directory recreates every file with a new
//! inode and creation time, so a marker that named the file would call a
//! restored, verified driver cold and rebuild it on every run. The content
//! survives the move; [`DriverIdentity`] does not, and is used only to notice a
//! replacement within one run.

use std::{fs::File, time::SystemTime};

use camino::{Utf8Path, Utf8PathBuf};
use fs2::FileExt;

use super::{error::BootstrapError, probe::metadata_if_present};
use crate::artefact::{
    packaging::compute_sha256,
    packaging_error::PackagingError,
    sha256_digest::Sha256Digest,
};

/// The driver Dylint persists inside its toolchain directory.
///
/// Extensionless on every platform: Dylint 6.3.0's `driver_builder::get`
/// persists the built binary to `driver_dir.join("dylint-driver")`, Windows
/// included; only the intermediate build output carries `.exe`.
const DRIVER_FILE: &str = "dylint-driver";

/// What distinguishes one persisted driver file from its replacement.
///
/// On Unix the device and inode change with every rename into place. On
/// Windows the creation time, kept to 100 ns, belongs to the new file. The
/// length and modification time are kept as well, as a backstop on
/// filesystems that report no creation time.
///
/// This names a file, not its content, so it is never persisted: a cache
/// restore would change it for a driver that is byte for byte the one
/// verified. It answers one question, whether a run's child persisted a new
/// driver, which only needs to hold for the life of the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverIdentity {
    len: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    #[cfg(unix)]
    file: (u64, u64),
}

impl DriverIdentity {
    /// Capture the identity of the file described by `metadata`.
    fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            #[cfg(unix)]
            file: {
                use std::os::unix::fs::MetadataExt;
                (metadata.dev(), metadata.ino())
            },
        }
    }
}

/// The content of the driver a ready marker vouches for.
///
/// Length and SHA-256, so the record survives anything that preserves the
/// bytes: a cache restore, a copied bootstrap directory, or a downloaded
/// driver. A driver whose bytes differ is a different driver, even if it sits
/// at the same path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverDigest {
    len: u64,
    sha256: Sha256Digest,
}

impl DriverDigest {
    /// Render the digest as the ready marker's single line.
    fn to_record(&self) -> String { format!("len={} sha256={}", self.len, self.sha256.as_str()) }

    /// Parse a ready marker's line, or `None` for any other content, such as
    /// the empty marker or the file-identity record earlier releases wrote.
    fn from_record(record: &str) -> Option<Self> {
        let mut fields = record.trim().split(' ').map(|field| field.split_once('='));
        let len = take_field(&mut fields, "len")?.parse().ok()?;
        let sha256 = Sha256Digest::try_from(take_field(&mut fields, "sha256")?.as_str()).ok()?;
        // Anything after the digest means the record is not one this release wrote.
        fields.next().is_none().then_some(Self { len, sha256 })
    }
}

/// Take the next `key=value` field of a ready marker, if it is named `key`.
fn take_field<'a>(
    fields: &mut impl Iterator<Item = Option<(&'a str, &'a str)>>,
    key: &str,
) -> Option<String> {
    match fields.next()? {
        Some((name, value)) if name == key => Some(value.to_owned()),
        _ => None,
    }
}

/// One toolchain's driver within an identity-keyed slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverSlot {
    dir: Utf8PathBuf,
    toolchain: String,
}

impl DriverSlot {
    /// Describe the driver for `toolchain` inside the slot `dir`.
    #[must_use]
    pub fn new(dir: &Utf8Path, toolchain: &str) -> Self {
        Self {
            dir: dir.to_owned(),
            toolchain: toolchain.to_owned(),
        }
    }

    /// The toolchain channel whose driver this slot holds.
    #[must_use]
    pub fn toolchain(&self) -> &str { &self.toolchain }

    /// The directory exported as `DYLINT_DRIVER_PATH`.
    #[must_use]
    pub fn dir(&self) -> &Utf8Path { &self.dir }

    /// Return whether the driver now present is the one recorded as ready.
    ///
    /// The marker records the content of the driver whose snapshot was
    /// verified, so a driver whose bytes differ, such as a rebuild another run
    /// has not yet verified, is not ready even though a marker exists. A driver
    /// with the recorded bytes is ready wherever it came from, including a
    /// restored cache.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the slot cannot be read for any
    /// reason other than not existing yet.
    pub fn is_ready(&self) -> Result<bool, BootstrapError> {
        // Read the marker first: with none, the driver need not be hashed.
        let Some(recorded) = self.ready_digest()? else {
            return Ok(false);
        };
        Ok(self.driver_digest()? == Some(recorded))
    }

    /// Return the driver content the ready marker records, if it holds a valid one.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when an existing marker cannot be read.
    pub fn ready_digest(&self) -> Result<Option<DriverDigest>, BootstrapError> {
        let marker = self.marker_path();
        match std::fs::read_to_string(&marker) {
            Ok(record) => Ok(DriverDigest::from_record(&record)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(BootstrapError::io(&marker, &error)),
        }
    }

    /// Return whether Dylint has written a driver for this toolchain.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the slot cannot be read for any
    /// reason other than not existing yet.
    pub fn has_driver(&self) -> Result<bool, BootstrapError> {
        Ok(self.driver_metadata()?.is_some())
    }

    /// Identify the driver file now present, if any.
    ///
    /// Dylint persists a driver by renaming a new file into place, so a
    /// rebuild changes the identity even when it writes identical bytes. That
    /// makes the identity an independent signal of an actual build, whichever
    /// path the run took to reach the driver.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the slot cannot be read for any
    /// reason other than not existing yet.
    pub fn driver_identity(&self) -> Result<Option<DriverIdentity>, BootstrapError> {
        Ok(self
            .driver_metadata()?
            .map(|metadata| DriverIdentity::of(&metadata)))
    }

    /// Hash the driver file now present, if any.
    ///
    /// Reads the whole file, a fraction of a second for a real driver, so call
    /// it where the answer is needed and not in a loop.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the slot or the driver cannot be
    /// read for any reason other than not existing yet.
    pub fn driver_digest(&self) -> Result<Option<DriverDigest>, BootstrapError> {
        let Some(metadata) = self.driver_metadata()? else {
            return Ok(None);
        };
        // The driver can vanish between the metadata read and the hash: a cold
        // run removes it under the exclusive lock, and the readiness check that
        // runs before any lock is taken can overlap that. Absence is then the
        // answer, not a failure, so the waiting run takes the lock and looks again.
        Ok(
            hash_if_present(&self.driver_path())?.map(|sha256| DriverDigest {
                len: metadata.len(),
                sha256,
            }),
        )
    }

    /// Return the metadata of this channel's complete driver, if one exists.
    ///
    /// Dylint 6.3.0 keeps the driver at exactly
    /// `DYLINT_DRIVER_PATH/<toolchain>/dylint-driver`, keyed by the toolchain in
    /// the lint libraries' file names (`lib<crate>@<toolchain>`), which is the
    /// channel this slot records. Looking anywhere else could describe a driver
    /// Dylint never selects. Dylint persists with a rename, so a present,
    /// non-empty file is complete; an empty one is not a driver.
    fn driver_metadata(&self) -> Result<Option<std::fs::Metadata>, BootstrapError> {
        let driver = self.driver_path();
        Ok(metadata_if_present(&driver)?.filter(|m| m.is_file() && m.len() > 0))
    }

    /// The driver file Dylint builds and loads for this toolchain.
    fn driver_path(&self) -> Utf8PathBuf { self.dir.join(&self.toolchain).join(DRIVER_FILE) }

    /// Create the slot directory, which Dylint requires to exist.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the directory cannot be created.
    pub fn create(&self) -> Result<(), BootstrapError> {
        std::fs::create_dir_all(&self.dir).map_err(|error| BootstrapError::io(&self.dir, &error))
    }

    /// Block until this process may use a ready driver alongside others.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the lock file cannot be opened or locked.
    pub fn lock_shared(&self) -> Result<File, BootstrapError> {
        let file = self.open_lock()?;
        FileExt::lock_shared(&file)
            .map_err(|error| BootstrapError::io(&self.lock_path(), &error))?;
        Ok(file)
    }

    /// Block until this process alone may build the driver.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the lock file cannot be opened or locked.
    pub fn lock_exclusive(&self) -> Result<File, BootstrapError> {
        let file = self.open_lock()?;
        FileExt::lock_exclusive(&file)
            .map_err(|error| BootstrapError::io(&self.lock_path(), &error))?;
        Ok(file)
    }

    /// Record the driver now present as ready.
    ///
    /// Call under the exclusive lock after a cold build, or under the shared
    /// lock once a warm run has verified the snapshot behind its rebuild. The
    /// marker is replaced atomically, so readers see one record or the other.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the marker cannot be written.
    pub fn mark_ready(&self) -> Result<(), BootstrapError> {
        // Record which driver is ready, so a later replacement is not.
        let digest = self.driver_digest()?;
        self.write_marker(digest.as_ref())
    }

    /// Mark ready the driver `digest` describes, not whichever is present now.
    ///
    /// A warm run that rebuilt the driver captures its digest before it
    /// verifies the snapshot, which takes seconds. Another warm run holding
    /// the shared lock can replace the driver meanwhile, and that replacement
    /// has not been verified, so the marker must not name it.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when the marker cannot be written.
    pub fn mark_ready_as(&self, digest: &DriverDigest) -> Result<(), BootstrapError> {
        self.write_marker(Some(digest))
    }

    /// Replace the marker atomically with the record for `digest`, if any.
    fn write_marker(&self, digest: Option<&DriverDigest>) -> Result<(), BootstrapError> {
        let marker = self.marker_path();
        let record = digest.map(DriverDigest::to_record).unwrap_or_default();
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)
            .map_err(|error| BootstrapError::io(&self.dir, &error))?;
        std::io::Write::write_all(&mut file, record.as_bytes())
            .map_err(|error| BootstrapError::io(&file.path().display(), &error))?;
        file.persist(&marker)
            .map_err(|error| BootstrapError::io(&marker, &error.error))?;
        Ok(())
    }

    /// Forget that the driver is ready, so the next run takes the cold path.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when an existing marker cannot be removed.
    pub fn clear_ready(&self) -> Result<(), BootstrapError> {
        remove_if_present(&self.marker_path())
    }

    /// Remove the driver Dylint built, so the next build starts afresh. Call
    /// only under the exclusive lock.
    ///
    /// # Errors
    ///
    /// Returns [`BootstrapError::Io`] when an existing driver cannot be removed.
    pub fn remove_driver(&self) -> Result<(), BootstrapError> {
        remove_if_present(&self.driver_path())
    }

    /// Open (creating if needed) the lock file without truncating it.
    fn open_lock(&self) -> Result<File, BootstrapError> {
        let path = self.lock_path();
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|error| BootstrapError::io(&path, &error))
    }

    /// The lock file; outside Dylint's toolchain directory so Dylint never sees it.
    fn lock_path(&self) -> Utf8PathBuf { self.dir.join(format!(".{}.lock", self.toolchain)) }

    /// The ready marker beside the lock file.
    fn marker_path(&self) -> Utf8PathBuf { self.dir.join(format!(".{}.ready", self.toolchain)) }
}

/// Hash the file at `path`, or return `None` when nothing exists there.
///
/// # Errors
///
/// Returns [`BootstrapError::Io`] for any failure other than `NotFound`.
fn hash_if_present(path: &Utf8Path) -> Result<Option<Sha256Digest>, BootstrapError> {
    match compute_sha256(path.as_std_path()) {
        Ok(digest) => Ok(Some(digest)),
        Err(PackagingError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(PackagingError::Io(error)) => Err(BootstrapError::io(path, &error)),
        Err(other) => Err(BootstrapError::io(
            path,
            &std::io::Error::other(other.to_string()),
        )),
    }
}

/// Remove the file at `path`, treating its absence as success.
fn remove_if_present(path: &Utf8Path) -> Result<(), BootstrapError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(BootstrapError::io(path, &error)),
    }
}
