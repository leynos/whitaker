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
    FALLBACK_LOCALE,
    I18nError,
    Localizer,
    available_locales,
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
    findings.extend(differential_disagreement(
        lookup,
        &render,
        &reference_render,
    ));
}

/// Report every sample whose registry and reference renderings differ.
///
/// The renderers return raw output, so a difference in Unicode isolation
/// marks fails the gate rather than being normalized away.
fn differential_disagreement(
    lookup: Lookup<'_>,
    registry: &super::Renderer<'_>,
    reference: &super::Renderer<'_>,
) -> Vec<String> {
    let Lookup { tag, key } = lookup;

    super::sample_inputs()
        .filter_map(|input| {
            let registry_text = registry(lookup, input);
            let reference_text = reference(lookup, input);
            (registry_text != reference_text).then(|| {
                format!(
                    "{tag}: `{key}` differs for {input:?}: registry {registry_text:?}, reference \
                     {reference_text:?}"
                )
            })
        })
        .collect()
}

#[test]
fn every_pattern_matches_the_reference_loader() {
    super::assert_no_findings(differential_findings(), "the differential rendering gate");
}

#[test]
fn differential_gate_reports_a_disagreement() {
    let lookup = Lookup {
        tag: LocaleTag::new("cy"),
        key: "greeting",
    };
    let left = |_: Lookup<'_>, _: SampleInput| Ok(String::from("left"));
    let right = |_: Lookup<'_>, _: SampleInput| Ok(String::from("right"));

    let findings = differential_disagreement(lookup, &left, &right);
    assert_eq!(
        findings.len(),
        super::sample_inputs().count(),
        "every sample should report the mismatch"
    );
    assert!(
        findings
            .first()
            .is_some_and(|finding| finding.contains("differs")),
        "the gate should describe the disagreement: {findings:?}"
    );

    // The comparison is raw, so a difference in isolation marks fails too.
    let isolated = |_: Lookup<'_>, _: SampleInput| Ok(String::from("\u{2068}x\u{2069}"));
    let bare = |_: Lookup<'_>, _: SampleInput| Ok(String::from("x"));
    assert!(
        !differential_disagreement(lookup, &isolated, &bare).is_empty(),
        "a difference in isolation marks must not be normalized away"
    );
    let same = |_: Lookup<'_>, _: SampleInput| Ok(String::from("same"));
    assert!(
        differential_disagreement(lookup, &same, &same).is_empty(),
        "identical renderings must produce no finding"
    );
}

/// Return whether `range` could be negotiated for `request`.
///
/// `matches(..., true, false)` is directional, so both orders of every pair
/// must be checked. `en-GB` is the configured fallback and the plan allows it
/// to range-match another tag.
fn range_conflict(range: &LanguageIdentifier, request: &LanguageIdentifier) -> bool {
    *range != FALLBACK_LOCALE && range.matches(request, true, false)
}

/// Return every ordered pair whose range tag could be negotiated for its peer.
///
/// This is the whole guard: both orders of every pair, with the `en-GB`
/// fallback exempt. The caller only decides what to do with the conflicts, so
/// a defective catalogue and the shipped one run the same scan.
fn range_conflicts(locales: &[LanguageIdentifier]) -> Vec<(String, String)> {
    locales
        .iter()
        .enumerate()
        .flat_map(|(index, left)| {
            locales
                .iter()
                .skip(index + 1)
                .map(move |right| (left, right))
        })
        .flat_map(|(left, right)| [(left, right), (right, left)])
        .filter(|&(range, request)| range_conflict(range, request))
        .map(|(range, request)| (range.to_string(), request.to_string()))
        .collect()
}

/// Parse tag strings into locale identifiers.
fn parse_tag<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<LanguageIdentifier> {
    tags.into_iter()
        .map(|tag| match tag.parse() {
            Ok(locale) => locale,
            Err(error) => panic!("tag `{tag}` should be a valid locale: {error}"),
        })
        .collect()
}

#[test]
fn shipped_locales_do_not_range_match_each_other() {
    let locales = parse_tag(available_locales().iter().map(String::as_str));
    let conflicts = range_conflicts(&locales);

    assert!(
        conflicts.is_empty(),
        "locale negotiation could select the wrong catalogue for {conflicts:?}"
    );
}

#[test]
fn range_guard_reports_a_reverse_order_conflict() {
    // `en-US` range-matches `en-Latn-US` but not the reverse. A guard that
    // checked only one direction would miss the pair, so this exercises the
    // whole scan rather than the single-pair predicate.
    let locales = parse_tag(["en-GB", "en-US", "en-Latn-US"]);
    let conflicts = range_conflicts(&locales);

    assert_eq!(
        conflicts,
        vec![(String::from("en-US"), String::from("en-Latn-US"))],
        "the scan must catch the `en-US` range over `en-Latn-US`"
    );

    // The reverse input order must report the same conflict. A scan that only
    // tested each pair in its input order would pass the case above but miss
    // this one, which is exactly the defect this test guards against.
    let reversed = parse_tag(["en-Latn-US", "en-US", "en-GB"]);
    assert_eq!(
        range_conflicts(&reversed),
        vec![(String::from("en-US"), String::from("en-Latn-US"))],
        "the conflict must be found regardless of input order"
    );

    let clean = parse_tag(["en-GB", "en-US", "cy"]);
    assert!(
        range_conflicts(&clean).is_empty(),
        "non-overlapping tags must produce no conflict"
    );
}

/// Render one key in its own locale, without the `en-GB` fallback.
fn no_fallback_finding(tag: &str, key: &str, input: SampleInput) -> Option<String> {
    let localizer = Localizer::new(Some(tag));
    let args = sample_arguments(LocaleTag::new(tag), input);
    let rendered = render_without_fallback(&localizer, key, Some(&args));

    no_fallback_result_finding(tag, key, rendered)
}

/// Report a no-fallback rendering that failed, whatever the cause.
fn no_fallback_result_finding(
    tag: &str,
    key: &str,
    rendered: Result<String, I18nError>,
) -> Option<String> {
    match rendered {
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

#[test]
fn no_fallback_gate_reports_every_failure_kind() {
    let format = I18nError::Format {
        key: String::from("probe"),
        locale: String::from("cy"),
        errors: vec![String::from("Resolver error: Unknown variable: $callsite")],
    };
    let finding = no_fallback_result_finding("cy", "probe", Err(format))
        .expect("a formatting failure must produce a finding");
    assert!(
        finding.contains("failed to format"),
        "the finding should name the formatting failure: {finding}"
    );

    let missing = I18nError::MissingMessage {
        key: String::from("probe"),
        locale: String::from("gd"),
    };
    let missing_finding = no_fallback_result_finding("gd", "probe", Err(missing))
        .expect("a missing message must produce a finding");
    assert!(
        missing_finding.contains("is missing"),
        "the finding should name the missing message: {missing_finding}"
    );

    assert!(
        no_fallback_result_finding("en-GB", "probe", Ok(String::from("text"))).is_none(),
        "a successful rendering must produce no finding"
    );
}
