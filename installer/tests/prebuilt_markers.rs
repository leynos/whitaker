//! Shared output markers for prebuilt-install behaviour tests.
//!
//! TARGET: installer integration test; nextest class: nextest-fast (default profile runs it)

/// Output marker emitted when a prebuilt install succeeds.
pub const PREBUILT_INSTALL_MARKER: &str = "Prebuilt libraries installed successfully.";
