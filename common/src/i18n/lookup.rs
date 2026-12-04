//! Error-aware lookup over the embedded Fluent registry.
//!
//! Every attempt is classified as absent, clean, or a formatting failure, so
//! an absent key is distinguishable from a message whose arguments do not fit
//! it. The candidate chain tries the requested locale and then `en-GB`, and
//! each formatting failure is passed to the caller's observer even when a
//! later locale masks it.

use std::borrow::Cow;

use fluent_bundle::{FluentArgs, FluentValue};
use log::warn;

use super::{
    Arguments,
    FALLBACK_LANGUAGE,
    I18nError,
    LanguageIdentifier,
    registry::BundleRegistry,
};

/// One locale's formatting failure, passed to a lookup observer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FormattingFailure<'a> {
    /// The full lookup key, including any attribute suffix.
    pub(crate) key: &'a str,
    /// The canonical locale that failed.
    pub(crate) locale: &'a str,
    /// Fluent's error text, which names the offending variable.
    pub(crate) errors: &'a [String],
}

/// A message or attribute key to resolve.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LookupTarget<'a> {
    key: &'a str,
    attribute: Option<&'a str>,
}

impl<'a> LookupTarget<'a> {
    /// Resolve the bare message value for `key`.
    pub(crate) const fn message(key: &'a str) -> Self {
        Self {
            key,
            attribute: None,
        }
    }

    /// Resolve `key.attribute`.
    pub(crate) const fn attribute(key: &'a str, attribute: &'a str) -> Self {
        Self {
            key,
            attribute: Some(attribute),
        }
    }

    /// Return the full lookup key, including any attribute suffix.
    fn full_key(self) -> Cow<'a, str> {
        self.attribute.map_or(Cow::Borrowed(self.key), |attribute| {
            Cow::Owned(format!("{}.{attribute}", self.key))
        })
    }
}

/// Registry and locale for one lookup.
#[derive(Clone, Copy)]
pub(crate) struct LookupContext<'a> {
    /// The embedded bundle registry.
    pub(crate) registry: &'a BundleRegistry,
    /// The requested locale.
    pub(crate) locale: &'a LanguageIdentifier,
}

/// One locale's lookup classification.
enum Attempt {
    /// The message, value, or attribute is not defined in this locale.
    Absent,
    /// The pattern formatted without errors.
    Clean(String),
    /// The pattern exists but Fluent reported errors.
    Formatting(Vec<String>),
}

/// Resolve `key` in `registry`, trying the requested locale then `en-GB`.
///
/// Every formatting failure is passed to `observer`, including one that a
/// later locale masks. The first clean result wins. When no attempt is clean,
/// the first formatting failure is returned in preference to absence.
pub(crate) fn lookup_in_registry(
    context: LookupContext<'_>,
    target: LookupTarget<'_>,
    args: Option<&FluentArgs<'_>>,
    observer: &mut dyn FnMut(&FormattingFailure<'_>),
) -> Result<String, I18nError> {
    let key = target.full_key();
    let fallback = FALLBACK_LANGUAGE.clone();
    let mut first_failure: Option<(String, Vec<String>)> = None;

    for locale in candidate_locales(context.registry, context.locale, &fallback) {
        match lookup_single(context.registry, locale, key.as_ref(), args) {
            Attempt::Clean(value) => return Ok(value),
            Attempt::Absent => {}
            Attempt::Formatting(errors) => {
                let locale_tag = locale.to_string();
                observer(&FormattingFailure {
                    key: key.as_ref(),
                    locale: &locale_tag,
                    errors: &errors,
                });
                if first_failure.is_none() {
                    first_failure = Some((locale_tag, errors));
                }
            }
        }
    }

    Err(match first_failure {
        None => I18nError::MissingMessage {
            key: key.into_owned(),
            locale: context.locale.to_string(),
        },
        Some((locale, errors)) => I18nError::Format {
            key: key.into_owned(),
            locale,
            errors,
        },
    })
}

/// Resolve `key` in exactly `locale`, without falling back to `en-GB`.
pub(crate) fn lookup_in_locale(
    registry: &BundleRegistry,
    locale: &LanguageIdentifier,
    key: &str,
    args: Option<&Arguments<'_>>,
) -> Result<String, I18nError> {
    let promoted = args.map(promote_arguments);

    match lookup_single(registry, locale, key, promoted.as_ref()) {
        Attempt::Clean(value) => Ok(value),
        Attempt::Absent => Err(I18nError::MissingMessage {
            key: key.to_owned(),
            locale: locale.to_string(),
        }),
        Attempt::Formatting(errors) => Err(I18nError::Format {
            key: key.to_owned(),
            locale: locale.to_string(),
            errors,
        }),
    }
}

/// Emit one warning naming the key, locale, and Fluent error text.
pub(crate) fn log_formatting_failure(failure: &FormattingFailure<'_>) {
    warn!(
        target: "i18n::loader",
        "Fluent formatting failed for `{}` in locale `{}`: {}",
        failure.key,
        failure.locale,
        failure.errors.join("; "),
    );
}

/// Own the keys and values required by a Fluent bundle lookup.
pub(crate) fn promote_arguments(arguments: &Arguments<'_>) -> FluentArgs<'static> {
    let mut promoted = FluentArgs::with_capacity(arguments.len());
    for (key, value) in arguments {
        promoted.set(Cow::Owned(key.as_ref().to_owned()), promote_value(value));
    }
    promoted
}

/// Return the locale and then `fallback`, without duplicates.
fn candidate_locales<'a>(
    registry: &BundleRegistry,
    requested: &'a LanguageIdentifier,
    fallback: &'a LanguageIdentifier,
) -> impl Iterator<Item = &'a LanguageIdentifier> {
    let fallback_candidate =
        (requested != fallback && registry.contains(fallback)).then_some(fallback);

    std::iter::once(requested).chain(fallback_candidate)
}

/// Resolve `key` in exactly one locale.
fn lookup_single(
    registry: &BundleRegistry,
    locale: &LanguageIdentifier,
    key: &str,
    args: Option<&FluentArgs<'_>>,
) -> Attempt {
    let Some(bundle) = registry.bundle(locale) else {
        return Attempt::Absent;
    };
    let (message_id, attribute) = key
        .split_once('.')
        .map_or((key, None), |(message_id, attribute)| {
            (message_id, Some(attribute))
        });
    let Some(message) = bundle.get_message(message_id) else {
        return Attempt::Absent;
    };
    let pattern = match attribute {
        Some(name) => match message
            .attributes()
            .find(|candidate| candidate.id() == name)
        {
            Some(found) => found.value(),
            None => return Attempt::Absent,
        },
        None => match message.value() {
            Some(value) => value,
            None => return Attempt::Absent,
        },
    };

    let mut errors = Vec::new();
    let rendered = bundle.format_pattern(pattern, args, &mut errors);

    if errors.is_empty() {
        Attempt::Clean(rendered.into_owned())
    } else {
        Attempt::Formatting(errors.into_iter().map(|error| error.to_string()).collect())
    }
}

/// Promote a Fluent value to owned data with a static lifetime.
fn promote_value(value: &FluentValue<'_>) -> FluentValue<'static> {
    match value {
        FluentValue::String(text) => FluentValue::String(Cow::Owned(text.as_ref().to_owned())),
        FluentValue::Number(number) => FluentValue::Number(number.clone()),
        FluentValue::Custom(custom) => FluentValue::Custom(custom.duplicate()),
        FluentValue::None => FluentValue::None,
        FluentValue::Error => FluentValue::Error,
    }
}
