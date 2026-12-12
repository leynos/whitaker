//! Resolve localized diagnostic strings and normalize rendered Fluent output.
//!
//! # Examples
//!
//! ```
//! # use whitaker_common::i18n::{
//! #     Arguments, Localizer, MessageKey, resolve_message_set,
//! # };
//! # fn demo(localizer: &Localizer) -> Result<(), whitaker_common::i18n::I18nError> {
//! #     let args = Arguments::default();
//! let messages = resolve_message_set(localizer, MessageKey::new("my-lint.message"), &args)?;
//! #     assert!(!messages.primary().is_empty());
//! #     Ok(())
//! # }
//! ```

use std::fmt;

use super::{Arguments, I18nError, Localizer};

/// Identifier for a Fluent message within a localization bundle.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct MessageKey<'a>(&'a str);

impl<'a> MessageKey<'a> {
    /// Construct a new message key wrapper.
    #[must_use]
    pub const fn new(value: &'a str) -> Self { Self(value) }
}

impl AsRef<str> for MessageKey<'_> {
    fn as_ref(&self) -> &str { self.0 }
}

impl fmt::Display for MessageKey<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.0) }
}

/// Identifier for a Fluent attribute attached to a message.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AttrKey<'a>(&'a str);

impl<'a> AttrKey<'a> {
    /// Construct a new attribute key wrapper.
    #[must_use]
    pub const fn new(value: &'a str) -> Self { Self(value) }
}

impl AsRef<str> for AttrKey<'_> {
    fn as_ref(&self) -> &str { self.0 }
}

impl fmt::Display for AttrKey<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.0) }
}

/// Lookup trait used by lint crates to resolve translated diagnostic strings.
pub trait BundleLookup {
    /// Resolve the primary message for `key` using `args`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key` is not defined for the
    /// resolved locale, or [`I18nError::Format`] when it exists but Fluent
    /// cannot format it.
    fn message(&self, key: MessageKey<'_>, args: &Arguments<'_>) -> Result<String, I18nError>;

    /// Resolve an attribute message for `key.attribute` using `args`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::MissingMessage`] when `key.attribute` is not
    /// defined for the resolved locale, or [`I18nError::Format`] when it
    /// exists but Fluent cannot format it.
    fn attribute(
        &self,
        key: MessageKey<'_>,
        attribute: AttrKey<'_>,
        args: &Arguments<'_>,
    ) -> Result<String, I18nError>;
}

impl BundleLookup for Localizer {
    fn message(&self, key: MessageKey<'_>, args: &Arguments<'_>) -> Result<String, I18nError> {
        self.message_with_args(key.as_ref(), args)
    }

    fn attribute(
        &self,
        key: MessageKey<'_>,
        attribute: AttrKey<'_>,
        args: &Arguments<'_>,
    ) -> Result<String, I18nError> {
        self.attribute_with_args(key.as_ref(), attribute.as_ref(), args)
    }
}

/// Remove Fluent's Unicode isolation marks from rendered diagnostic text.
///
/// Fluent uses U+2068 and U+2069 to isolate interpolated values in
/// bidirectional text. U+FFFD is retained because Fluent uses it to mark an
/// unresolved placeable.
///
/// # Examples
///
/// ```
/// use whitaker_common::i18n::normalize_fluent_output;
///
/// let rendered = String::from("before\u{2068}value\u{2069}\u{FFFD}after");
/// assert_eq!(
///     normalize_fluent_output(rendered),
///     "beforevalue\u{FFFD}after"
/// );
/// ```
#[must_use]
pub fn normalize_fluent_output(mut text: String) -> String {
    const ISOLATING_MARKS: [char; 2] = ['\u{2068}', '\u{2069}'];
    text.retain(|ch| !ISOLATING_MARKS.contains(&ch));
    text
}

/// Container holding the standard trio of lint diagnostic messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticMessageSet {
    primary: String,
    note: String,
    help: String,
}

impl DiagnosticMessageSet {
    /// Construct a new set of lint diagnostic strings.
    ///
    /// # Examples
    ///
    /// ```
    /// # use whitaker_common::i18n::DiagnosticMessageSet;
    /// let messages = DiagnosticMessageSet::new("primary".into(), "note".into(), "help".into());
    /// assert_eq!(messages.primary(), "primary");
    /// ```
    #[must_use]
    pub const fn new(primary: String, note: String, help: String) -> Self {
        Self {
            primary,
            note,
            help,
        }
    }

    /// Access the primary lint diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// # use whitaker_common::i18n::DiagnosticMessageSet;
    /// # let messages = DiagnosticMessageSet::new(
    /// #     "primary".into(),
    /// #     "note".into(),
    /// #     "help".into(),
    /// # );
    /// assert_eq!(messages.primary(), "primary");
    /// ```
    #[must_use]
    pub fn primary(&self) -> &str { &self.primary }

    /// Access the note attached to the diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// # use whitaker_common::i18n::DiagnosticMessageSet;
    /// # let messages = DiagnosticMessageSet::new(
    /// #     "primary".into(),
    /// #     "note".into(),
    /// #     "help".into(),
    /// # );
    /// assert_eq!(messages.note(), "note");
    /// ```
    #[must_use]
    pub fn note(&self) -> &str { &self.note }

    /// Access the help text attached to the diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// # use whitaker_common::i18n::DiagnosticMessageSet;
    /// # let messages = DiagnosticMessageSet::new(
    /// #     "primary".into(),
    /// #     "note".into(),
    /// #     "help".into(),
    /// # );
    /// assert_eq!(messages.help(), "help");
    /// ```
    #[must_use]
    pub fn help(&self) -> &str { &self.help }

    /// Remove Unicode isolating marks inserted by Fluent placeholders.
    pub(crate) fn strip_isolating_marks(self) -> Self {
        Self {
            primary: normalize_fluent_output(self.primary),
            note: normalize_fluent_output(self.note),
            help: normalize_fluent_output(self.help),
        }
    }
}

const NOTE_ATTR: AttrKey<'static> = AttrKey::new("note");

const HELP_ATTR: AttrKey<'static> = AttrKey::new("help");

/// Resolve the primary, note, and help messages for a lint diagnostic.
///
/// # Errors
///
/// Returns [`I18nError::MissingMessage`] when the primary message, its `note`
/// attribute, or its `help` attribute is not defined for the resolved locale,
/// or [`I18nError::Format`] when one exists but Fluent cannot format it.
#[must_use = "Use the resolved localization messages when emitting diagnostics"]
pub fn resolve_message_set(
    lookup: &impl BundleLookup,
    key: MessageKey<'_>,
    args: &Arguments<'_>,
) -> Result<DiagnosticMessageSet, I18nError> {
    let primary = lookup.message(key, args)?;
    let note = lookup.attribute(key, NOTE_ATTR, args)?;
    let help = lookup.attribute(key, HELP_ATTR, args)?;

    Ok(DiagnosticMessageSet::new(primary, note, help))
}
