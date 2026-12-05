//! Test doubles and utilities for localization tests.
//!
//! This module provides test doubles such as [`FailingLookup`] and
//! [`RecordingEmitter`] for exercising error paths and verifying diagnostic
//! output during localization tests. It also exposes
//! [`render_without_fallback`] for catalogue tests that must render a pattern
//! in its own locale.

use std::{borrow::Cow, cell::RefCell};

pub use super::helpers::{MessageResolution, safe_resolve_message_set};
use super::{Arguments, AttrKey, BundleLookup, I18nError, Localizer, MessageKey};

/// Render `key` or `key.attribute` in the localizer's own locale.
///
/// Unlike [`Localizer::message_with_args`], this helper never falls back to
/// `en-GB`: a key the selected locale has not translated becomes
/// [`I18nError::MissingMessage`], and a pattern Fluent cannot format becomes
/// [`I18nError::Format`]. Use it in catalogue tests that must prove each
/// locale renders its own resources.
///
/// # Errors
///
/// Returns [`I18nError::MissingMessage`] when the selected locale does not
/// define the key, or [`I18nError::Format`] when Fluent reports a formatting
/// error.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), whitaker_common::i18n::I18nError> {
/// use whitaker_common::i18n::{Localizer, testing::render_without_fallback};
///
/// let localizer = Localizer::new(Some("en-GB"));
/// let rendered = render_without_fallback(&localizer, "common-attribute-fallback", None)?;
/// assert!(!rendered.is_empty(), "the fallback attribute should render");
/// # Ok(())
/// # }
/// ```
pub fn render_without_fallback(
    localizer: &Localizer,
    key: &str,
    args: Option<&Arguments<'_>>,
) -> Result<String, I18nError> {
    localizer.render_in_locale(key, args)
}

/// Test double that always returns `MissingMessage` errors for message lookups.
///
/// Shared across localization tests to exercise error-handling paths when Fluent
/// bundles do not contain the requested messages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FailingLookup {
    message_key: Cow<'static, str>,
    locale: Cow<'static, str>,
}

impl FailingLookup {
    /// Construct a failing lookup for `message_key` using the default test locale.
    #[must_use]
    pub fn new(message_key: impl Into<Cow<'static, str>>) -> Self {
        Self::with_locale(message_key, Cow::Borrowed("test"))
    }

    /// Construct a failing lookup for `message_key` and `locale`.
    #[must_use]
    pub fn with_locale(
        message_key: impl Into<Cow<'static, str>>,
        locale: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            message_key: message_key.into(),
            locale: locale.into(),
        }
    }

    /// Build the missing-message error this lookup returns.
    fn missing_message(&self) -> I18nError {
        I18nError::MissingMessage {
            key: self.message_key.clone().into_owned(),
            locale: self.locale.clone().into_owned(),
        }
    }
}

impl BundleLookup for FailingLookup {
    fn message(&self, _key: MessageKey<'_>, _args: &Arguments<'_>) -> Result<String, I18nError> {
        Err(self.missing_message())
    }

    fn attribute(
        &self,
        _key: MessageKey<'_>,
        _attribute: AttrKey<'_>,
        _args: &Arguments<'_>,
    ) -> Result<String, I18nError> {
        Err(self.missing_message())
    }
}

/// Test emitter recording delayed bug invocations for assertions.
#[derive(Debug, Default)]
pub struct RecordingEmitter {
    messages: RefCell<Vec<String>>,
}

impl RecordingEmitter {
    /// Access the recorded messages emitted during localization failures.
    #[must_use]
    pub fn recorded_messages(&self) -> Vec<String> { self.messages.borrow().clone() }

    /// Record a delayed bug message for later assertions.
    pub fn record(&self, message: String) { self.messages.borrow_mut().push(message); }
}
