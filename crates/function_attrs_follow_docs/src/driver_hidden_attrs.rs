//! Recovery of attribute-macro attributes that rustc consumes before HIR.
//!
//! From `nightly-2026-10-30` an attribute macro such as `#[fixture]` or
//! `#[rstest]` is consumed by its expansion, and the attribute no longer
//! appears in the HIR attribute list of the item it decorated. A late lint
//! therefore cannot see that such an attribute precedes a doc comment. This
//! module reads the source text before each doc comment and reports the
//! `#[...]` attributes that sit directly above it and that no HIR attribute
//! accounts for.

use std::ops::Range;

use rustc_lint::{LateContext, LintContext};
use rustc_span::{BytePos, Span};

use super::attr_info::AttrInfo;

/// Recover the outer attributes that precede a doc comment but are absent from
/// HIR.
///
/// Only the attributes directly above a doc comment are considered, and only
/// where every attribute between them is accounted for, so a doc comment never
/// borrows an attribute that belongs to an earlier item. The result holds one
/// non-documentation outer attribute per recovered span, ready to join the
/// attributes HIR does report.
pub(super) fn recover_hidden_attributes(cx: &LateContext<'_>, infos: &[AttrInfo]) -> Vec<AttrInfo> {
    let source_map = cx.sess().source_map();
    let mut recovered: Vec<AttrInfo> = Vec::new();

    for doc in infos.iter().filter(|info| info.is_doc && info.is_outer) {
        let doc_start = doc.span.shrink_to_lo();
        let Ok(prefix) = source_map.span_to_prev_source(doc_start) else {
            continue;
        };
        let known: Vec<Range<usize>> = infos
            .iter()
            .chain(recovered.iter())
            .filter_map(|info| offsets_in_prefix(info.span, doc_start, prefix.len()))
            .collect();

        for range in hidden_attribute_ranges(&prefix, &known) {
            let span = span_from_offsets(doc_start, prefix.len(), &range);
            if !recovered.iter().any(|info| info.span == span) {
                recovered.push(AttrInfo::hidden(span));
            }
        }
    }

    recovered
}

/// Where `span` lies in the source prefix that ends at `doc_start`, when it
/// lies wholly inside it.
fn offsets_in_prefix(span: Span, doc_start: Span, prefix_len: usize) -> Option<Range<usize>> {
    let end = doc_start.lo().0.checked_sub(span.hi().0)? as usize;
    let start = doc_start.lo().0.checked_sub(span.lo().0)? as usize;
    Some(prefix_len.checked_sub(start)?..prefix_len.checked_sub(end)?)
}

/// The span of the prefix offsets `range`, for a prefix ending at `doc_start`.
fn span_from_offsets(doc_start: Span, prefix_len: usize, range: &Range<usize>) -> Span {
    let back = |offset: usize| {
        let distance = u32::try_from(prefix_len - offset).unwrap_or(u32::MAX);
        BytePos(doc_start.lo().0.saturating_sub(distance))
    };
    doc_start
        .with_lo(back(range.start))
        .with_hi(back(range.end))
}

/// The byte ranges of the `#[...]` attributes that end directly above the end
/// of `prefix`, nearest first, and that no `known` range accounts for.
///
/// The walk steps backwards from the end of `prefix`. Whitespace is skipped. A
/// known range is stepped over whole, because HIR already reports it. A `]`
/// closes an unreported attribute when its matching `[` follows a `#`. Anything
/// else ends the walk: that is the previous item, a comment, or an inner
/// attribute, none of which belongs to the item being documented.
///
/// The bracket match counts `[` and `]` only, so a `]` inside a string literal
/// in the attribute's arguments can end the match early. An attribute that
/// defeats the match is missed rather than misreported, because the byte
/// before the matched `[` must still be `#`.
pub(super) fn hidden_attribute_ranges(prefix: &str, known: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut end = prefix.len();

    loop {
        end = prefix.get(..end).map_or(0, |head| head.trim_end().len());
        if let Some(range) = known.iter().find(|range| range.end == end) {
            end = range.start;
            continue;
        }
        let Some(start) = attribute_start(prefix, end) else {
            return found;
        };
        if !is_builtin_consumed_attribute(prefix.get(start..end).unwrap_or_default()) {
            found.push(start..end);
        }
        end = start;
    }
}

/// Whether `attribute`, the text of one outer attribute, is one that rustc
/// itself consumes: `#[cfg(..)]`, `#[cfg_attr(..)]`, `#[test]` or `#[bench]`.
///
/// Rustc evaluates configuration attributes during expansion and the test
/// harness removes `#[test]` and `#[bench]` from the function it registers, so
/// none of them has ever been reported in HIR and a lint that ranks attributes
/// against doc comments has never seen them. Recovering them would flag every
/// conditionally compiled item, and every test, whose doc comment follows the
/// attribute, which the lint did not do before attribute macros started to
/// disappear. They are stepped over rather than recovered. Attribute macros
/// from other crates, such as `#[rstest]` or `#[tokio::test]`, are recovered.
fn is_builtin_consumed_attribute(attribute: &str) -> bool {
    let Some(body) = attribute.strip_prefix("#[").map(str::trim_start) else {
        return false;
    };
    let name = body
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .unwrap_or_default();
    let path_qualified = body
        .strip_prefix(name)
        .is_some_and(|rest| rest.starts_with("::"));
    matches!(name, "cfg" | "cfg_attr" | "test" | "bench") && !path_qualified
}

/// The offset of the `#` that opens the attribute ending at `end`, if the text
/// before `end` is an outer attribute.
fn attribute_start(prefix: &str, end: usize) -> Option<usize> {
    let head = prefix.get(..end)?;
    if !head.ends_with(']') {
        return None;
    }
    let mut depth = 0_usize;
    for (offset, byte) in head.bytes().enumerate().rev() {
        match byte {
            b']' => depth += 1,
            b'[' => {
                depth -= 1;
                if depth == 0 {
                    return offset
                        .checked_sub(1)
                        .filter(|hash| head.as_bytes().get(*hash) == Some(&b'#'));
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    //! Unit tests for the source-text attribute recovery.

    use super::*;

    /// A bare attribute above the doc comment is recovered.
    #[test]
    fn an_attribute_directly_above_is_recovered() {
        let prefix = "#[fixture]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![0..10]);
    }

    /// Stacked attributes are recovered nearest first.
    #[test]
    fn stacked_attributes_are_recovered_nearest_first() {
        let prefix = "#[rstest]\n#[case(1)]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![10..20, 0..9]);
    }

    /// Nested brackets inside the arguments stay inside one attribute.
    #[test]
    fn nested_brackets_stay_inside_one_attribute() {
        let prefix = "#[case([1, 2])]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![0..15]);
    }

    /// An attribute HIR already reports is stepped over, not recovered.
    #[test]
    fn a_known_attribute_is_stepped_over() {
        let prefix = "#[fixture]\n#[inline]\n";

        let known: Vec<Range<usize>> = std::iter::once(11..20).collect();

        assert_eq!(hidden_attribute_ranges(prefix, &known), vec![0..10]);
    }

    /// Attributes rustc consumes itself are stepped over, so an attribute macro
    /// above them is still recovered.
    #[test]
    fn builtin_consumed_attributes_are_stepped_over() {
        let prefix = "#[fixture]\n#[cfg(test)]\n#[cfg_attr(unix, inline)]\n#[test]\n#[bench]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![0..10]);
    }

    /// A path-qualified `test` belongs to another crate and is recovered.
    #[test]
    fn a_path_qualified_test_attribute_is_recovered() {
        let prefix = "#[tokio::test]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![0..14]);
    }

    /// An attribute whose name merely starts with `cfg` is recovered.
    #[test]
    fn an_attribute_named_like_cfg_is_recovered() {
        let prefix = "#[cfg_thing]\n";

        assert_eq!(hidden_attribute_ranges(prefix, &[]), vec![0..12]);
    }

    /// The previous item ends the walk, so its attribute is never borrowed.
    #[test]
    fn the_previous_item_ends_the_walk() {
        let prefix = "#[derive(Debug)]\nstruct Earlier;\n";

        assert_eq!(
            hidden_attribute_ranges(prefix, &[]),
            Vec::<Range<usize>>::new()
        );
    }

    /// An inner attribute and a macro call with brackets are not outer
    /// attributes.
    #[rstest::rstest]
    #[case::inner_attribute("#![allow(dead_code)]\n")]
    #[case::bracketed_macro_call("thread_local![static A: u8 = 0]\n")]
    #[case::bracketed_link_in_a_comment("// see [the guide]\n")]
    fn text_that_is_not_an_outer_attribute_is_ignored(#[case] prefix: &str) {
        assert_eq!(
            hidden_attribute_ranges(prefix, &[]),
            Vec::<Range<usize>>::new()
        );
    }

    /// A prefix with nothing above the doc comment yields nothing.
    #[test]
    fn an_empty_prefix_yields_nothing() {
        assert_eq!(hidden_attribute_ranges("", &[]), Vec::<Range<usize>>::new());
    }
}
