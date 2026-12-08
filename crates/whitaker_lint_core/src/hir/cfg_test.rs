//! Detection of `cfg(test)`-gated HIR attributes.
//!
//! Several lints must treat code compiled only under `cfg(test)` differently
//! from production code. rustc resolves `#[cfg(..)]` before the late lint
//! passes run, so an item that exists only because `cfg(test)` holds carries a
//! parsed `cfg_trace` marker naming the predicate that fired rather than an
//! unexpanded `cfg(test)` attribute. Both forms are recognized here.

use rustc_ast::{
    ast::{MetaItem, MetaItemInner},
    attr::data_structures::CfgEntry,
};
use rustc_hir as hir;
use rustc_hir::attrs::AttributeKind as HirAttributeKind;
use rustc_span::sym;

/// Returns whether a HIR attribute enables `cfg(test)` semantics.
///
/// Recognizes both direct `cfg(test)` attributes and `cfg_attr(.., cfg(test))`
/// forms, so callers can treat such nodes as test-only. The evaluated
/// `cfg_trace` marker rustc leaves behind is also recognized: an item that was
/// compiled in only because `cfg(test)` is active carries that marker rather
/// than `cfg(test)` itself.
///
/// # Examples
///
/// ```ignore
/// if attrs.iter().any(is_cfg_test_attribute) {
///     // The enclosing item participates in test-only compilation.
/// }
/// ```
#[must_use]
pub fn is_cfg_test_attribute(attr: &hir::Attribute) -> bool {
    // rustc replaces an evaluated `#[cfg(..)]` with a parsed `cfg_trace` marker
    // that records the predicate that held, so an item that was compiled in
    // only because `cfg(test)` is active carries it rather than `cfg(test)`.
    if let hir::Attribute::Parsed(HirAttributeKind::CfgTrace(entries)) = attr {
        return entries
            .iter()
            .any(|(entry, _)| cfg_entry_requires_test(entry));
    }

    // Other parsed attributes (like #[must_use]) are not cfg-related; skip them
    // to avoid panics when calling path() on arbitrary parsed attributes.
    let hir::Attribute::Unparsed(_) = attr else {
        return false;
    };

    let path = attr.path();
    let [name] = path.as_slice() else {
        return false;
    };

    if *name == sym::cfg {
        return attr
            .meta_item_list()
            .is_some_and(|items| items.iter().cloned().any(meta_item_inner_contains_test));
    }

    if *name != sym::cfg_attr {
        return false;
    }

    attr.meta_item_list().is_some_and(check_cfg_attr_for_test)
}

/// Report whether an evaluated `cfg` predicate can hold only under `cfg(test)`.
///
/// `All` requires one test-only operand, `Any` requires every alternative to be
/// test-only, and `Not` is never treated as test-only so `cfg(not(test))`
/// production code keeps linting.
fn cfg_entry_requires_test(entry: &CfgEntry) -> bool {
    match entry {
        CfgEntry::NameValue {
            name, value: None, ..
        } => *name == sym::test || *name == sym::doctest,
        CfgEntry::All(entries, _) => entries.iter().any(cfg_entry_requires_test),
        CfgEntry::Any(entries, _) => {
            !entries.is_empty() && entries.iter().all(cfg_entry_requires_test)
        }
        CfgEntry::Not(..)
        | CfgEntry::Bool(..)
        | CfgEntry::NameValue { .. }
        | CfgEntry::Version(..) => false,
    }
}

/// Check whether a `cfg_attr` has a test condition and contains nested cfg(test).
fn check_cfg_attr_for_test<I>(items: I) -> bool
where
    I: IntoIterator<Item = MetaItemInner>,
{
    let mut iter = items.into_iter();
    let Some(condition) = iter.next() else {
        return false;
    };

    if !meta_item_inner_contains_test(condition) {
        return false;
    }

    iter.any(|item| match item {
        MetaItemInner::MetaItem(inner) => meta_contains_test_cfg(&inner),
        MetaItemInner::Lit(_) => false,
    })
}

/// Report whether a meta item names the built-in test configuration.
fn meta_item_inner_contains_test(item: MetaItemInner) -> bool {
    meta_item_inner_contains_test_with_polarity(item, true)
}

fn meta_item_inner_contains_test_with_polarity(item: MetaItemInner, is_positive: bool) -> bool {
    match item {
        MetaItemInner::MetaItem(meta) => meta_contains_test_with_polarity(&meta, is_positive),
        MetaItemInner::Lit(_) => false,
    }
}

/// Check whether a meta item expresses a positive or negated test condition.
fn meta_contains_test_with_polarity(meta: &MetaItem, is_positive: bool) -> bool {
    if path_is_ident(&meta.path, sym::test) || path_is_ident(&meta.path, sym::doctest) {
        return is_positive;
    }

    if path_is_ident(&meta.path, sym::not) {
        return meta.meta_item_list().is_some_and(|items| {
            items
                .iter()
                .cloned()
                .any(|item| meta_item_inner_contains_test_with_polarity(item, !is_positive))
        });
    }

    meta.meta_item_list().is_some_and(|items| {
        items
            .iter()
            .cloned()
            .any(|item| meta_item_inner_contains_test_with_polarity(item, is_positive))
    })
}

/// Check whether a meta item names the built-in test configuration.
fn meta_contains_test_cfg(meta: &MetaItem) -> bool {
    if path_is_ident(&meta.path, sym::cfg) {
        return meta
            .meta_item_list()
            .is_some_and(|items| items.iter().cloned().any(meta_item_inner_contains_test));
    }

    if !path_is_ident(&meta.path, sym::cfg_attr) {
        return false;
    }

    meta.meta_item_list()
        .is_some_and(|items| check_cfg_attr_for_test(items.iter().cloned()))
}

/// Check whether a one-segment AST path names the supplied identifier.
fn path_is_ident(path: &rustc_ast::Path, symbol: rustc_span::Symbol) -> bool {
    matches!(&*path.segments, [segment] if segment.ident.name == symbol)
}

#[cfg(test)]
#[path = "cfg_test/tests.rs"]
mod tests;
