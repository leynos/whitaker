//! Locale enumeration and validation.
//!
//! This module exposes the set of available locales embedded in the Fluent
//! registry and provides utilities for checking whether a given locale tag is
//! supported. Selection matches whole tags: a bare language or an unlisted
//! region is unsupported even when a sibling variant ships.

use unic_langid::LanguageIdentifier;

use super::REGISTRY;

/// Return a sorted slice of the available locales.
#[must_use]
pub fn available_locales() -> &'static [String] { REGISTRY.locales() }

/// Check whether a locale tag is supported by the embedded bundles.
#[must_use]
pub fn supports_locale(locale: &str) -> bool {
    locale
        .parse::<LanguageIdentifier>()
        .is_ok_and(|identifier| {
            let canonical = identifier.to_string();
            REGISTRY
                .locales()
                .binary_search_by(|candidate| candidate.as_str().cmp(canonical.as_str()))
                .is_ok()
        })
}
