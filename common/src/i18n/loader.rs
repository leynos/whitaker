//! Localization message loading and retrieval.
//!
//! This module defines the [`Localizer`] struct for resolving translated
//! messages from Fluent bundles, along with supporting types for arguments
//! and lookup errors. A lookup classifies every locale attempt, so an absent
//! key is distinguishable from a message whose arguments do not fit it.

use std::{borrow::Cow, collections::HashMap, fmt, str::FromStr};

use fluent_bundle::FluentValue;
use thiserror::Error;

use super::{
    FALLBACK_LANGUAGE,
    FALLBACK_LITERAL,
    LanguageIdentifier,
    REGISTRY,
    locales::supports_locale,
    lookup::{
        FormattingFailure,
        LookupContext,
        LookupTarget,
        log_formatting_failure,
        lookup_in_locale,
        lookup_in_registry,
        promote_arguments,
    },
    registry::BundleRegistry,
};

/// `HashMap` wrapper used when passing Fluent arguments to lookups.
pub type Arguments<'a> = HashMap<Cow<'a, str>, FluentValue<'a>>;

/// Error raised when localization data cannot satisfy a caller request.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum I18nError {
    /// Raised when the requested message slug is missing for the resolved locale.
    #[error("message `{key}` missing for locale `{locale}`")]
    MissingMessage {
        /// The Fluent message key (including any attribute suffix) that was requested.
        key: String,
        /// The locale tag the lookup was resolved against.
        locale: String,
    },
    /// Raised when the message exists but Fluent could not format it.
    #[error(
        "formatting failed for message `{key}` in locale `{locale}`: {}",
        .errors.join("; ")
    )]
    Format {
        /// The Fluent message key (including any attribute suffix) that was requested.
        key: String,
        /// The locale whose pattern failed to format.
        locale: String,
        /// Fluent's error text, which names the offending variable.
        errors: Vec<String>,
    },
}

/// Resolve localization messages for a specific locale.
///
/// The loader tries the resolved locale first and then falls back to `en-GB`.
/// A formatting failure in the resolved locale is reported to the lookup
/// observer even when the fallback succeeds.
#[derive(Clone)]
pub struct Localizer {
    language: LanguageIdentifier,
    language_tag: String,
    fallback_used: bool,
    registry: &'static BundleRegistry,
}

impl fmt::Debug for Localizer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Localizer")
            .field("language", &self.language_tag)
            .field("fallback_used", &self.fallback_used)
            .finish_non_exhaustive()
    }
}

impl Localizer {
    /// Create a localizer for `locale`, falling back to [`crate::i18n::FALLBACK_LOCALE`].
    ///
    /// ```
    /// use whitaker_common::i18n::{Localizer, available_locales};
    ///
    /// let locale = Localizer::new(Some("cy"));
    /// assert!(available_locales().contains(&"cy".to_string()));
    /// assert_eq!(locale.locale(), "cy");
    /// assert!(!locale.used_fallback());
    ///
    /// let fallback = Localizer::new(Some("zz"));
    /// assert_eq!(fallback.locale(), "en-GB");
    /// assert!(fallback.used_fallback());
    /// ```
    #[must_use]
    pub fn new(locale: Option<&str>) -> Self { Self::with_registry(locale, &REGISTRY) }

    /// Create a localizer fixed to the configured fallback locale.
    fn fallback(registry: &'static BundleRegistry) -> Self {
        Self {
            language: FALLBACK_LANGUAGE.clone(),
            language_tag: FALLBACK_LITERAL.to_owned(),
            fallback_used: true,
            registry,
        }
    }

    /// Create a localizer over an explicit registry for unit tests.
    #[cfg(test)]
    pub(crate) fn for_fixture(locale: &str, registry: &'static BundleRegistry) -> Self {
        let language = match LanguageIdentifier::from_str(locale) {
            Ok(language) => language,
            Err(error) => panic!("fixture locale `{locale}` is invalid: {error}"),
        };
        Self {
            language_tag: language.to_string(),
            language,
            fallback_used: false,
            registry,
        }
    }

    /// Create a localizer for `locale` over `registry`.
    fn with_registry(locale: Option<&str>, registry: &'static BundleRegistry) -> Self {
        match locale {
            Some(value) if supports_locale(value) => LanguageIdentifier::from_str(value)
                .map_or_else(
                    |_| Self::fallback(registry),
                    |identifier| {
                        let language_tag = identifier.to_string();

                        Self {
                            language: identifier,
                            language_tag,
                            fallback_used: false,
                            registry,
                        }
                    },
                ),
            _ => Self::fallback(registry),
        }
    }

    /// Return the resolved locale identifier.
    #[must_use]
    pub const fn language(&self) -> &LanguageIdentifier { &self.language }

    /// Return the resolved locale as a string slice.
    #[must_use]
    pub fn locale(&self) -> &str { &self.language_tag }

    /// Whether the fallback locale was used.
    #[must_use]
    pub const fn used_fallback(&self) -> bool { self.fallback_used }

    /// Fetch the translated message for `key`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key` is absent from every
    /// attempted locale, or [`I18nError::Format`] when it exists but Fluent
    /// could not format it.
    pub fn message(&self, key: &str) -> Result<String, I18nError> {
        let mut observer = log_formatting_failure;
        self.message_observed(key, &mut observer)
    }

    /// Fetch the translated message with Fluent arguments.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key` is absent from every
    /// attempted locale, or [`I18nError::Format`] when it exists but Fluent
    /// could not format it.
    pub fn message_with_args(&self, key: &str, args: &Arguments<'_>) -> Result<String, I18nError> {
        let mut observer = log_formatting_failure;
        self.message_with_args_observed(key, args, &mut observer)
    }

    /// Fetch a translated attribute, e.g. `function.primary`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key.attribute` is absent
    /// from every attempted locale, or [`I18nError::Format`] when it exists
    /// but Fluent could not format it.
    pub fn attribute(&self, key: &str, attribute: &str) -> Result<String, I18nError> {
        let mut observer = log_formatting_failure;
        self.attribute_observed(key, attribute, &mut observer)
    }

    /// Fetch a translated attribute with Fluent arguments.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key.attribute` is absent
    /// from every attempted locale, or [`I18nError::Format`] when it exists
    /// but Fluent could not format it.
    pub fn attribute_with_args(
        &self,
        key: &str,
        attribute: &str,
        args: &Arguments<'_>,
    ) -> Result<String, I18nError> {
        let mut observer = log_formatting_failure;
        self.attribute_with_args_observed(
            LookupTarget::attribute(key, attribute),
            args,
            &mut observer,
        )
    }

    /// Fetch a message, reporting each formatting failure to `observer`.
    pub(crate) fn message_observed(
        &self,
        key: &str,
        observer: &mut dyn FnMut(&FormattingFailure<'_>),
    ) -> Result<String, I18nError> {
        self.lookup(LookupTarget::message(key), None, observer)
    }

    /// Fetch a message with arguments, reporting formatting failures.
    pub(crate) fn message_with_args_observed(
        &self,
        key: &str,
        args: &Arguments<'_>,
        observer: &mut dyn FnMut(&FormattingFailure<'_>),
    ) -> Result<String, I18nError> {
        self.lookup(LookupTarget::message(key), Some(args), observer)
    }

    /// Fetch an attribute, reporting each formatting failure to `observer`.
    pub(crate) fn attribute_observed(
        &self,
        key: &str,
        attribute: &str,
        observer: &mut dyn FnMut(&FormattingFailure<'_>),
    ) -> Result<String, I18nError> {
        self.lookup(LookupTarget::attribute(key, attribute), None, observer)
    }

    /// Fetch an attribute with arguments, reporting formatting failures.
    pub(crate) fn attribute_with_args_observed(
        &self,
        target: LookupTarget<'_>,
        args: &Arguments<'_>,
        observer: &mut dyn FnMut(&FormattingFailure<'_>),
    ) -> Result<String, I18nError> {
        self.lookup(target, Some(args), observer)
    }

    /// Render a key or `key.attribute` in this localizer's own locale.
    ///
    /// Unlike the public message methods, this helper never falls back to
    /// `en-GB`; it exists for tests that must prove a catalogue entry renders
    /// in the locale that owns it.
    pub(crate) fn render_in_locale(
        &self,
        key: &str,
        args: Option<&Arguments<'_>>,
    ) -> Result<String, I18nError> {
        lookup_in_locale(self.registry, &self.language, key, args)
    }

    /// Resolve a message or attribute with optional arguments.
    fn lookup(
        &self,
        target: LookupTarget<'_>,
        args: Option<&Arguments<'_>>,
        observer: &mut dyn FnMut(&FormattingFailure<'_>),
    ) -> Result<String, I18nError> {
        let promoted = args.map(promote_arguments);
        let context = LookupContext {
            registry: self.registry,
            locale: &self.language,
        };

        lookup_in_registry(context, target, promoted.as_ref(), observer)
    }
}
