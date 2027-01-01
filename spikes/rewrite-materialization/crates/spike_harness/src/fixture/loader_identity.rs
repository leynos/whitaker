//! Filesystem identity comparisons for fixture entries and roots.
//!
//! The loader compares entries by the platform's filesystem identity rather
//! than by name, length, or kind: Unix compares device and inode, and Windows
//! compares volume serial number and file index. Metadata that carries no
//! platform identity is stored as an unavailable identity, which matches no
//! metadata, so absent identity metadata is always refused.

use camino::Utf8Path;
use cap_std::fs::Metadata;

use crate::spike_error::HarnessError;

/// The platform-specific identity fields of one filesystem entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlatformIdentity {
    /// A Unix entry identified by device and inode.
    #[cfg(unix)]
    Unix {
        /// The identifier of the filesystem holding the entry.
        dev: u64,
        /// The inode number within that filesystem.
        ino: u64,
    },
    /// A Windows entry identified by volume serial number and file index.
    #[cfg(windows)]
    Windows {
        /// The serial number of the volume holding the entry.
        volume_serial_number: u32,
        /// The file index within that volume.
        file_index: u64,
    },
}

/// The identity of one filesystem entry on a supported platform.
///
/// A `None` payload means the platform or the metadata source carried no
/// identity; such an identity never matches any metadata, including another
/// unavailable identity, so the comparisons below always fail closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EntryIdentity(Option<PlatformIdentity>);

impl EntryIdentity {
    /// Capture the identity from metadata read through a capability.
    pub(super) fn of_cap(metadata: &Metadata) -> Self {
        #[cfg(unix)]
        {
            use cap_std::fs::MetadataExt as _;
            Self(Some(PlatformIdentity::Unix {
                dev: metadata.dev(),
                ino: metadata.ino(),
            }))
        }
        #[cfg(windows)]
        {
            use cap_std::fs::MetadataExt as _;
            match (metadata.volume_serial_number(), metadata.file_index()) {
                (Some(volume_serial_number), Some(file_index)) => {
                    Self(Some(PlatformIdentity::Windows {
                        volume_serial_number,
                        file_index,
                    }))
                }
                _ => Self(None),
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = metadata;
            Self(None)
        }
    }

    /// Capture the identity from standard-library metadata.
    fn of_std(metadata: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            Self(Some(PlatformIdentity::Unix {
                dev: metadata.dev(),
                ino: metadata.ino(),
            }))
        }
        #[cfg(windows)]
        {
            Self::of_cap(&Metadata::from_just_metadata(metadata.clone()))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = metadata;
            Self(None)
        }
    }

    /// Return whether this identity came from available platform metadata.
    pub(super) const fn is_available(self) -> bool { self.0.is_some() }

    /// Return whether `metadata` describes this identity.
    pub(super) fn matches_cap(self, metadata: &Metadata) -> bool {
        let current = Self::of_cap(metadata);
        self.is_available() && self == current
    }

    /// Return whether `metadata` describes this identity.
    pub(super) fn matches_std(self, metadata: &std::fs::Metadata) -> bool {
        let current = Self::of_std(metadata);
        self.is_available() && self == current
    }

    /// Return whether `first` and `second` describe the same entry.
    pub(super) fn same_cap(first: &Metadata, second: &Metadata) -> bool {
        let first_identity = Self::of_cap(first);
        let second_identity = Self::of_cap(second);
        first_identity.is_available() && first_identity == second_identity
    }

    /// Format the macOS volfs alias for this identity, if it has Unix fields.
    #[cfg(target_os = "macos")]
    pub(super) fn volfs_alias(self) -> Option<String> {
        match self.0 {
            Some(PlatformIdentity::Unix { dev, ino }) => Some(format!("/.vol/{dev}/{ino}")),
            _ => None,
        }
    }
}

/// Build the error reported when a supported identity cannot be captured.
pub(super) fn identity_unavailable(path: &Utf8Path) -> HarnessError {
    HarnessError::read(
        path,
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "fixture loading requires a platform file identity (Linux, macOS, or Windows)",
        ),
    )
}

#[cfg(test)]
#[path = "loader_identity_tests.rs"]
mod tests;
