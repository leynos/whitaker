//! Localization loader and helpers for Whitaker diagnostics.
//!
//! The registry embeds Fluent resources under the crate-local `locales/`
//! directory so lint crates can resolve translated strings without touching
//! the filesystem at runtime. Unlike a `fluent-templates` static loader, it
//! classifies each locale attempt, so a missing key is distinguishable from a
//! message whose arguments do not fit it, and a formatting failure names the
//! locale and variable that caused it.
//!
//! Locale resolution is handled by [`resolve_localizer`], which evaluates
//! explicit overrides, environment variables, and configuration settings in
//! priority order before falling back to the bundled locale.
//!
//! See [`resolve_message_set`] for fetching a lint’s primary/note/help trio.

use std::{path::PathBuf, sync::LazyLock};

/// Re-export the Fluent value type for constructing diagnostic arguments.
/// See [`resolve_message_set`] for loading messages that consume these
/// arguments.
pub use fluent_bundle::FluentValue;
use registry::BundleRegistry;
pub(crate) use unic_langid::LanguageIdentifier;
use unic_langid::langid;

const FALLBACK_LITERAL: &str = "en-GB";
/// Directory name used for Fluent locale resources.
pub const LOCALES_DIR_NAME: &str = "locales";
/// Default Fluent bundle filename for diagnostics resources.
pub const LOCALES_FTL_FILE: &str = "common.ftl";

/// Bundles built from the generated locale manifest on first use.
pub(crate) static REGISTRY: LazyLock<BundleRegistry> = LazyLock::new(BundleRegistry::load);

/// Locale tag used when no supported locale is requested (`en-GB`).
pub const FALLBACK_LOCALE: &str = FALLBACK_LITERAL;
pub(crate) const FALLBACK_LANGUAGE: LanguageIdentifier = langid!("en-GB");

/// Return the crate-local Fluent resource root used by packaging and tests.
#[must_use]
pub fn locales_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(LOCALES_DIR_NAME)
}

/// Return the relative path inside the package tarball for a locale bundle.
#[must_use]
pub fn packaged_locale_path(locale: &str, file: &str) -> PathBuf {
    PathBuf::from(format!(
        "{}-{}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION")
    ))
    .join(LOCALES_DIR_NAME)
    .join(locale)
    .join(file)
}

/// Return the default packaged locale path for Whitaker diagnostics.
#[must_use]
pub fn packaged_fallback_locale_path() -> PathBuf {
    packaged_locale_path(FALLBACK_LOCALE, LOCALES_FTL_FILE)
}

mod diagnostics;
mod helpers;
mod loader;
mod locales;
mod lookup;
mod registry;
mod reporting;
mod selection;
pub mod testing;

/// Diagnostic localization helpers.
/// See [`resolve_message_set`] for fetching primary, note, and help strings.
pub use diagnostics::{
    AttrKey,
    BundleLookup,
    DiagnosticMessageSet,
    MessageKey,
    normalize_fluent_output,
    resolve_message_set,
};
pub use helpers::{
    LabelResolution,
    MessageResolution,
    branch_phrase,
    get_localizer_for_lint,
    get_localizer_for_lint_with_environment,
    noop_reporter,
    safe_resolve_label,
    safe_resolve_message_set,
};
pub use loader::{Arguments, I18nError, Localizer};
pub use locales::{available_locales, supports_locale};
pub use selection::{LocaleSelection, LocaleSource, normalize_locale, resolve_localizer};

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod formatting_tests;
#[cfg(test)]
mod safe_helper_tests;
#[cfg(test)]
mod tests;
