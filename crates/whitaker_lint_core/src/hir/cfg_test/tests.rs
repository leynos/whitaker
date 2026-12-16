//! Tests for `cfg(test)` recognition over both the unexpanded attribute forms
//! and the evaluated `cfg_trace` marker rustc leaves behind.

use rstest::rstest;
use rustc_ast::{
    ast::{MetaItem, MetaItemInner, MetaItemKind, Path, PathSegment, Safety},
    attr::data_structures::CfgEntry,
};
use rustc_hir as hir;
use rustc_hir::attrs::AttributeKind as HirAttributeKind;
use rustc_span::{DUMMY_SP, create_default_session_globals_then, symbol::Ident};
use thin_vec::ThinVec;

use super::{is_cfg_test_attribute, meta_contains_test_cfg};

/// Type-safe wrapper for AST path segments.
#[derive(Debug, Clone, Copy)]
struct PathSegments(&'static [&'static str]);

impl PathSegments {
    const fn new(segments: &'static [&'static str]) -> Self { Self(segments) }
}

const PATH_CFG: PathSegments = PathSegments::new(&["cfg"]);
const PATH_TEST: PathSegments = PathSegments::new(&["test"]);
const PATH_ANY: PathSegments = PathSegments::new(&["any"]);
const PATH_ALL: PathSegments = PathSegments::new(&["all"]);
const PATH_NOT: PathSegments = PathSegments::new(&["not"]);
const PATH_CFG_ATTR: PathSegments = PathSegments::new(&["cfg_attr"]);
const PATH_ALLOW: PathSegments = PathSegments::new(&["allow"]);
const PATH_DOCTEST: PathSegments = PathSegments::new(&["doctest"]);
const PATH_UNIX: PathSegments = PathSegments::new(&["unix"]);
const PATH_DEAD_CODE: PathSegments = PathSegments::new(&["dead_code"]);

/// Build an AST path from one-segment-per-entry text.
///
/// Must be called within `create_default_session_globals_then`.
fn path_from_segments(segments: PathSegments) -> Path {
    let path_segments = segments
        .0
        .iter()
        .map(|segment| PathSegment::from_ident(Ident::from_str(segment)))
        .collect::<Vec<_>>()
        .into();

    Path {
        span: DUMMY_SP,
        segments: path_segments,
        tokens: None,
    }
}

/// Build a bare meta word such as `test`.
///
/// Must be called within `create_default_session_globals_then`.
fn meta_word(segments: PathSegments) -> MetaItem {
    MetaItem {
        path: path_from_segments(segments),
        kind: MetaItemKind::Word,
        span: DUMMY_SP,
        unsafety: Safety::Default,
    }
}

/// Build a parenthesized meta list such as `cfg(...)`.
///
/// Must be called within `create_default_session_globals_then`.
fn meta_list(segments: PathSegments, children: Vec<MetaItemInner>) -> MetaItem {
    MetaItem {
        path: path_from_segments(segments),
        kind: MetaItemKind::List(children.into()),
        span: DUMMY_SP,
        unsafety: Safety::Default,
    }
}

/// Wrap a meta item in its nested form.
fn meta_inner(meta: MetaItem) -> MetaItemInner { MetaItemInner::MetaItem(meta) }

/// Build `cfg(any(...))`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_any(items: Vec<MetaItem>) -> MetaItem {
    meta_list(
        PATH_CFG,
        vec![meta_inner(meta_list(
            PATH_ANY,
            items.into_iter().map(meta_inner).collect(),
        ))],
    )
}

/// Build `cfg(all(...))`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_all(items: Vec<MetaItem>) -> MetaItem {
    meta_list(
        PATH_CFG,
        vec![meta_inner(meta_list(
            PATH_ALL,
            items.into_iter().map(meta_inner).collect(),
        ))],
    )
}

/// Build `cfg(not(...))`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_not(item: MetaItem) -> MetaItem {
    meta_list(
        PATH_CFG,
        vec![meta_inner(meta_list(PATH_NOT, vec![meta_inner(item)]))],
    )
}

/// Build `cfg_attr(condition, attribute)`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_attr(condition: MetaItem, attribute: MetaItem) -> MetaItem {
    meta_list(
        PATH_CFG_ATTR,
        vec![meta_inner(condition), meta_inner(attribute)],
    )
}

/// Build simple `cfg(path)` style attributes.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_simple(segments: PathSegments) -> MetaItem {
    meta_list(PATH_CFG, vec![meta_inner(meta_word(segments))])
}

/// Build a bare `cfg` name predicate such as `test`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_name(name: &str) -> CfgEntry {
    CfgEntry::NameValue {
        name: rustc_span::Symbol::intern(name),
        value: None,
        span: DUMMY_SP,
    }
}

/// Build the parsed `cfg_trace` attribute rustc leaves for an evaluated `cfg`.
///
/// Must be called within `create_default_session_globals_then`.
fn cfg_trace_attribute(entry: CfgEntry) -> hir::Attribute {
    let mut entries = ThinVec::new();
    entries.push((entry, DUMMY_SP));
    hir::Attribute::Parsed(HirAttributeKind::CfgTrace(entries))
}

/// Collect predicates into the list an `all` or `any` combinator holds.
fn cfg_list(entries: &[CfgEntry]) -> ThinVec<CfgEntry> { entries.iter().cloned().collect() }

/// Assert `meta_contains_test_cfg` reports the expected verdict.
///
/// Must be called within `create_default_session_globals_then`.
fn assert_meta_test_cfg(meta: &MetaItem, expected: bool) {
    assert_eq!(
        meta_contains_test_cfg(meta),
        expected,
        "meta item should report test-cfg detection as {expected}"
    );
}

#[test]
fn parsed_non_cfg_attribute_is_not_test_only() {
    let parsed_attr = hir::Attribute::Parsed(HirAttributeKind::MustUse {
        span: DUMMY_SP,
        reason: None,
    });

    assert!(
        !is_cfg_test_attribute(&parsed_attr),
        "a parsed `#[must_use]` is not cfg-related"
    );
}

#[rstest]
#[case::test("test", true)]
#[case::doctest("doctest", true)]
#[case::feature_gate("unix", false)]
#[case::not_test_name("tests", false)]
fn cfg_trace_of_a_single_name_is_test_only_for_test(#[case] name: &str, #[case] expected: bool) {
    create_default_session_globals_then(|| {
        assert_eq!(
            is_cfg_test_attribute(&cfg_trace_attribute(cfg_name(name))),
            expected,
            "cfg_trace for {name:?} should be test-only={expected}"
        );
    });
}

#[test]
fn cfg_trace_combinators_follow_their_polarity() {
    create_default_session_globals_then(|| {
        let test = cfg_name("test");
        let unix = cfg_name("unix");
        let all = |entries: &[CfgEntry]| CfgEntry::All(cfg_list(entries), DUMMY_SP);
        let any = |entries: &[CfgEntry]| CfgEntry::Any(cfg_list(entries), DUMMY_SP);
        let not = |entry: CfgEntry| CfgEntry::Not(Box::new(entry), DUMMY_SP);
        let marks = |entry: CfgEntry| is_cfg_test_attribute(&cfg_trace_attribute(entry));

        assert!(marks(all(&[test.clone(), unix.clone()])), "all(test, ..)");
        assert!(!marks(all(std::slice::from_ref(&unix))), "all(unix)");
        assert!(marks(any(&[test.clone(), test.clone()])), "any(test, test)");
        assert!(
            !marks(any(&[test.clone(), unix.clone()])),
            "any(test, unix)"
        );
        assert!(!marks(any(&[])), "any()");
        assert!(!marks(not(test.clone())), "not(test) is production code");
        assert!(!marks(CfgEntry::Bool(true, DUMMY_SP)), "cfg(true)");
    });
}

#[test]
fn cfg_any_test_doctest_is_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(
            &cfg_any(vec![meta_word(PATH_TEST), meta_word(PATH_DOCTEST)]),
            true,
        );
    });
}

#[test]
fn cfg_all_test_unix_is_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(
            &cfg_all(vec![meta_word(PATH_TEST), meta_word(PATH_UNIX)]),
            true,
        );
    });
}

#[test]
fn cfg_not_test_is_production_code() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(&cfg_not(meta_word(PATH_TEST)), false);
    });
}

#[test]
fn cfg_attr_test_cfg_test_is_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(&cfg_attr(meta_word(PATH_TEST), cfg_simple(PATH_TEST)), true);
    });
}

#[test]
fn cfg_attr_test_allow_is_not_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(
            &cfg_attr(
                meta_word(PATH_TEST),
                meta_list(PATH_ALLOW, vec![meta_inner(meta_word(PATH_DEAD_CODE))]),
            ),
            false,
        );
    });
}

#[test]
fn plain_cfg_test_word_is_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(&cfg_simple(PATH_TEST), true);
    });
}

#[test]
fn cfg_of_an_unrelated_gate_is_not_test_only() {
    create_default_session_globals_then(|| {
        assert_meta_test_cfg(&cfg_simple(PATH_UNIX), false);
    });
}
