//! Differential parity against a test-only `fluent-templates` static loader.
//!
//! The project-owned registry replaced `fluent-templates`' loader. This module
//! keeps the replaced loader as an independent oracle: every shipped locale
//! must render every message and attribute exactly as the reference loader
//! renders it, for the same sample inputs the rendering gate uses. It also
//! guards the shipped tag list against range matches that could make locale
//! negotiation select the wrong catalogue, and renders every non-exception key
//! without the `en-GB` fallback.

use fluent_templates::{Loader, static_loader};
use unic_langid::LanguageIdentifier;
use whitaker_common::i18n::{
    I18nError,
    Localizer,
    available_locales,
    normalize_fluent_output,
    testing::render_without_fallback,
};

use super::{
    inputs::{LocaleTag, Lookup, SampleInput, sample_arguments},
    render,
    rules::KNOWN_MISSING_KEYS,
    tree::{locale_tags, open_locales, read_source},
};

static_loader! {
    static REFERENCE = {
        locales: "locales",
        fallback_language: "en-GB",
    };
}

/// Render one lookup through the replaced static loader.
fn reference_render(lookup: Lookup<'_>, input: SampleInput) -> Result<String, String> {
    let Lookup { tag, key } = lookup;
    let language: LanguageIdentifier = tag
        .as_str()
        .parse()
        .map_err(|error| format!("{tag}: invalid locale tag: {error}"))?;
    let args = sample_arguments(tag, input);

    REFERENCE
        .try_lookup_with_args(&language, key, &args)
        .ok_or_else(|| format!("{tag}: the reference loader did not render `{key}`"))
        .map(normalize_fluent_output)
}

/// Compare every shipped pattern with the reference loader for every sample.
fn differential_findings() -> Result<Vec<String>, String> {
    let root = open_locales()?;
    let mut findings = Vec::new();
    let source = read_source(&root, &mut findings)?;
    let keys: Vec<&String> = source
        .catalogue
        .keys()
        .filter(|key| !key.starts_with('-'))
        .collect();

    for tag in locale_tags(&root)? {
        for key in &keys {
            let lookup = Lookup {
                tag: LocaleTag::new(&tag),
                key,
            };
            compare_lookup(lookup, &mut findings);
        }
    }

    Ok(findings)
}

/// Compare one lookup with the reference loader for every sample input.
fn compare_lookup(lookup: Lookup<'_>, findings: &mut Vec<String>) {
    let Lookup { tag, key } = lookup;

    for input in super::sample_inputs() {
        let registry = render(lookup, input);
        let reference = reference_render(lookup, input);
        if registry != reference {
            findings.push(format!(
                "{tag}: `{key}` differs for {input:?}: registry {registry:?}, reference \
                 {reference:?}"
            ));
        }
    }
}

#[test]
fn every_pattern_matches_the_reference_loader() {
    super::assert_no_findings(differential_findings(), "the differential rendering gate");
}

#[test]
fn shipped_locales_do_not_range_match_each_other() {
    let locales: Vec<LanguageIdentifier> = available_locales()
        .iter()
        .map(|tag| {
            tag.parse()
                .unwrap_or_else(|error| panic!("shipped tag `{tag}` should parse: {error}"))
        })
        .collect();

    for (index, available) in locales.iter().enumerate() {
        for request in locales.iter().skip(index + 1) {
            assert!(
                !available.matches(request, true, false),
                "`{available}` range-matches `{request}`; locale negotiation could select the \
                 wrong catalogue"
            );
        }
    }
}

/// Render one key in its own locale, without the `en-GB` fallback.
fn no_fallback_finding(tag: &str, key: &str, input: SampleInput) -> Option<String> {
    let localizer = Localizer::new(Some(tag));
    let args = sample_arguments(LocaleTag::new(tag), input);

    match render_without_fallback(&localizer, key, Some(&args)) {
        Ok(_) => None,
        Err(error @ I18nError::Format { .. }) => Some(format!(
            "{tag}: `{key}` failed to format in its own locale: {error}"
        )),
        Err(error @ I18nError::MissingMessage { .. }) => Some(format!(
            "{tag}: `{key}` is missing from its own locale: {error}"
        )),
    }
}

/// Render every non-exception key in its own locale for every sample input.
fn no_fallback_findings() -> Result<Vec<String>, String> {
    let root = open_locales()?;
    let mut findings = Vec::new();
    let source = read_source(&root, &mut findings)?;
    let keys: Vec<&String> = source
        .catalogue
        .keys()
        .filter(|key| !key.starts_with('-'))
        .collect();

    for tag in locale_tags(&root)? {
        for key in &keys {
            if KNOWN_MISSING_KEYS.contains(&(tag.as_str(), key.as_str())) {
                continue;
            }
            findings.extend(
                super::sample_inputs().filter_map(|input| no_fallback_finding(&tag, key, input)),
            );
        }
    }

    Ok(findings)
}

#[test]
fn every_non_exception_pattern_renders_without_the_fallback() {
    super::assert_no_findings(no_fallback_findings(), "the no-fallback rendering gate");
}
