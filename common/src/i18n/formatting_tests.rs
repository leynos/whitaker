//! Formatting-failure regression tests for the real catalogues.
//!
//! These tests prove that an omitted argument produces `I18nError::Format`
//! rather than `MissingMessage` in every shipped locale, and that complete
//! arguments still render.

use std::borrow::Cow;

use super::{Arguments, FluentValue, I18nError, Localizer, available_locales};

/// Arguments that satisfy the English `function_attrs_follow_docs` message.
fn doc_arguments() -> Arguments<'static> {
    let mut args: Arguments<'static> = Arguments::default();
    args.insert(Cow::Borrowed("subject"), FluentValue::from("functions"));
    args.insert(Cow::Borrowed("attribute"), FluentValue::from("#[inline]"));
    args
}

#[test]
fn every_locale_reports_a_missing_subject_as_a_format_error() {
    let mut args = doc_arguments();
    args.remove("subject");

    for locale in available_locales() {
        let localizer = Localizer::new(Some(locale.as_str()));
        let error = localizer
            .message_with_args("function_attrs_follow_docs", &args)
            .expect_err("the message requires `$subject`");

        match error {
            I18nError::Format {
                key,
                locale: failed,
                errors,
            } => {
                assert_eq!(
                    key, "function_attrs_follow_docs",
                    "{locale}: the error should name the message"
                );
                assert_eq!(
                    &failed, locale,
                    "{locale}: the error should name the requested locale"
                );
                assert!(
                    errors
                        .iter()
                        .any(|message| message.contains("Unknown variable: $subject")),
                    "{locale}: the error should name `$subject`, found {errors:?}"
                );
            }
            other @ I18nError::MissingMessage { .. } => {
                panic!("{locale}: expected a formatting error, found {other:?}")
            }
        }
    }
}

#[test]
fn every_locale_reports_a_missing_attribute_as_a_format_error() {
    let mut args = doc_arguments();
    args.remove("attribute");

    for locale in available_locales() {
        let localizer = Localizer::new(Some(locale.as_str()));
        let error = localizer
            .attribute_with_args("function_attrs_follow_docs", "note", &args)
            .expect_err("the note requires `$attribute`");

        match error {
            I18nError::Format {
                key,
                locale: failed,
                errors,
            } => {
                assert_eq!(
                    key, "function_attrs_follow_docs.note",
                    "{locale}: the error should name the attribute"
                );
                assert_eq!(
                    &failed, locale,
                    "{locale}: the error should name the requested locale"
                );
                assert!(
                    errors
                        .iter()
                        .any(|message| message.contains("Unknown variable: $attribute")),
                    "{locale}: the error should name `$attribute`, found {errors:?}"
                );
            }
            other @ I18nError::MissingMessage { .. } => {
                panic!("{locale}: expected a formatting error, found {other:?}")
            }
        }
    }
}

#[test]
fn complete_arguments_still_render_in_every_locale() {
    let args = doc_arguments();

    for locale in available_locales() {
        let localizer = Localizer::new(Some(locale.as_str()));
        let message = localizer
            .message_with_args("function_attrs_follow_docs", &args)
            .expect("the message should render");
        let note = localizer
            .attribute_with_args("function_attrs_follow_docs", "note", &args)
            .expect("the note should render");

        assert!(
            !message.trim().is_empty(),
            "{locale}: the primary message should not be empty"
        );
        assert!(
            !note.trim().is_empty(),
            "{locale}: the note should not be empty"
        );
    }
}
