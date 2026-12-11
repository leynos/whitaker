//! Detection of rstest companion modules in lowered HIR.
//!
//! Real rstest case expansion leaves the user-written function in ordinary HIR
//! and adds a same-named sibling module holding the synthesized harness
//! functions and their `const` descriptors.
//! [`collect_rstest_companion_test_functions`] recognizes that shape so lints
//! that exempt test code can treat the original function as test context.
//!
//! Detection is structural. A module group is scanned for same-named function
//! and module siblings, and a module qualifies on either the explicit
//! `RSTEST_HARNESS_DESCRIPTOR` marker or the harness `fn`/`const` pair backed by
//! macro-expansion provenance. These helpers never walk to an enclosing module
//! or expansion parent: each group is matched from the items already collected
//! for it, and nested modules are handled by recursing into their own item
//! lists. Consumer lints may perform separate upward walks at a call site.

use std::{collections::HashSet, sync::LazyLock};

use rustc_hir as hir;
use rustc_lint::LateContext;

use super::has_test_like_hir_attributes;

static HARNESS_DESCRIPTOR_SYMBOL: LazyLock<rustc_span::Symbol> =
    LazyLock::new(|| rustc_span::Symbol::intern("RSTEST_HARNESS_DESCRIPTOR"));

/// Collects functions whose rstest lowering marks them as harness tests.
///
/// The shared [`super::collect_harness_test_functions`] catches direct
/// const-descriptor siblings. This helper additionally finds functions that
/// still carry test-like HIR attributes after macro expansion, plus functions
/// with a same-named sibling *module* in the shape `rustc` emits for
/// case-driven `#[rstest]` (including a module that exposes
/// `RSTEST_HARNESS_DESCRIPTOR`, or the full in-module harness-descriptor
/// pattern). Companions are matched only within the same module scope.
#[must_use]
pub fn collect_rstest_companion_test_functions(cx: &LateContext<'_>) -> HashSet<hir::HirId> {
    let mut marked = HashSet::new();
    let root_mod = cx.tcx.hir_root_module();
    let root_items: Vec<_> = root_mod
        .item_ids
        .iter()
        .map(|id| cx.tcx.hir_item(*id))
        .collect();
    collect_companion_in_group(cx, &root_items, &mut marked);
    marked
}

/// Marks functions in one module item group whose rstest lowering makes them
/// harness tests.
///
/// A function is marked when it still carries a retained test-like HIR
/// attribute after expansion, or when a same-named sibling module in the same
/// group qualifies under [`module_qualifies_as_rstest_companion_module`].
///
/// Sibling matching is structural: only the items in `items` are compared, so
/// the search never walks out to an enclosing module, the crate root, or an
/// expansion parent. After scanning a group, the helper recurses into every
/// child module's own item list, which is how nested `mod tests` blocks are
/// covered. Consumer lints may perform their own upward walks later, for
/// example when resolving a call site's ancestry, but this helper neither
/// needs nor performs one.
///
/// # Complexity
///
/// For a group of `n` items containing `f` functions that reach sibling
/// matching, the attribute scan and the sibling scan cost `O(n + f·n)`;
/// attribute-path processing contributes `A` across the crate and is analysed
/// separately. Each sibling candidate that reaches the qualifier pays its own
/// marker scan and, when the expansion guard passes, its pair scan (see
/// [`module_qualifies_as_rstest_companion_module`]). Qualification results are
/// not cached, so one candidate can be qualified repeatedly when several
/// same-named functions reach it.
///
/// Recursing into child modules repeats both scans per group. Under a
/// unit-cost model and without a nesting assumption this gives a coarse
/// crate-wide bound of `O(N³ + A)` for `N` items, which is deliberately
/// pessimistic and is not a claim about real crates. No hard module-size cap
/// and no benchmark exist; the cost is paid once per lint analysis of a crate,
/// not at program run time.
///
/// A lookup map or a per-candidate cache could replace the repeated scans.
/// That optimization is deferred until a measurement shows it matters. Any
/// future index must preserve the existential sibling match, the
/// `RSTEST_HARNESS_DESCRIPTOR` marker rule, the expansion-provenance guard and
/// the span/adjacency alternatives that
/// [`module_has_inner_harness_descriptor_pairs`] accepts.
fn collect_companion_in_group<'tcx>(
    cx: &LateContext<'tcx>,
    items: &[&'tcx hir::Item<'tcx>],
    marked: &mut HashSet<hir::HirId>,
) {
    for item in items
        .iter()
        .copied()
        .filter(|item| matches!(item.kind, hir::ItemKind::Fn { .. }))
    {
        if has_test_like_hir_attributes(cx.tcx.hir_attrs(item.hir_id()), &[]) {
            marked.insert(item.hir_id());
            continue;
        }

        let Some(ident) = item.kind.ident() else {
            continue;
        };

        if items
            .iter()
            .copied()
            .any(|sibling| has_companion_test_module(cx, item.hir_id(), ident.name, sibling))
        {
            marked.insert(item.hir_id());
        }
    }

    for item in items {
        let hir::ItemKind::Mod(_, module) = item.kind else {
            continue;
        };

        let module_items: Vec<_> = module
            .item_ids
            .iter()
            .map(|id| cx.tcx.hir_item(*id))
            .collect();
        collect_companion_in_group(cx, &module_items, marked);
    }
}

/// Returns whether `sibling` is a differently identified, same-named module
/// that qualifies as an rstest companion.
fn has_companion_test_module<'tcx>(
    cx: &LateContext<'tcx>,
    function_hir_id: hir::HirId,
    function_name: rustc_span::Symbol,
    sibling: &'tcx hir::Item<'tcx>,
) -> bool {
    sibling.hir_id() != function_hir_id
        && sibling
            .kind
            .ident()
            .is_some_and(|ident| ident.name == function_name)
        && matches!(sibling.kind, hir::ItemKind::Mod(..))
        && module_qualifies_as_rstest_companion_module(cx, sibling)
}

/// Returns `true` when `module_item` is an rstest-style companion module for a
/// same-named sibling function.
///
/// Two independent kinds of evidence qualify a module:
///
/// 1. A direct child `const` named `RSTEST_HARNESS_DESCRIPTOR`. The marker is specific enough that
///    the helper accepts it regardless of the module's expansion provenance, and manual regression
///    fixtures that cannot run the real proc-macro rely on it.
/// 2. The inner `fn`/`const` harness-descriptor pair that `rustc --test` synthesizes for a test
///    function. This pair is not rstest-specific: the `--test` harness emits the same-named,
///    same-span `const` descriptor for every `#[test]` function, so a hand-authored `mod foo {
///    #[test] fn bar() {} }` beside an ordinary `fn foo` has the same HIR shape. The helper
///    therefore trusts the pair only when `module_item.span.from_expansion()` holds, because rstest
///    generates the companion module through its attribute proc-macro.
///
/// Empty modules and same-named modules that contain only unrelated items,
/// including unrelated `const` items, do not qualify. The negative fixtures
/// `fail_unwrap_in_rstest_non_test_module.rs` and
/// `fail_expect_in_rstest_non_test_module.rs` pin that boundary.
///
/// # Limitations
///
/// The checks recognize a shape; they do not prove rstest provenance.
/// `from_expansion()` reports only that some macro produced the module, so
/// another proc-macro emitting the same layout would also qualify. The marker
/// branch is likewise satisfiable by hand: a handwritten module that declares
/// `RSTEST_HARNESS_DESCRIPTOR`, or a manual fixture that copies it, is treated
/// as a companion. Both behaviours are deliberate, but callers should read
/// "qualifies" as "matches the recognized companion shape", not as "is known
/// to have been synthesized by rstest".
///
/// # Complexity
///
/// For `m` direct items, the marker scan is `O(m)` and stops at the first
/// marker. When the expansion guard passes, the pair scan costs `O(m + p·m)`
/// for `p` function candidates. The helper caches nothing and is called once
/// per same-named function and sibling pair, so repeated calls redo both
/// scans.
fn module_qualifies_as_rstest_companion_module<'tcx>(
    cx: &LateContext<'tcx>,
    module_item: &'tcx hir::Item<'tcx>,
) -> bool {
    let hir::ItemKind::Mod(_, module) = module_item.kind else {
        return false;
    };

    let items: Vec<_> = module
        .item_ids
        .iter()
        .map(|item_id| cx.tcx.hir_item(*item_id))
        .collect();

    if items.iter().any(|item| is_harness_descriptor_const(item)) {
        return true;
    }

    // The harness `fn`/`const` pair alone matches handwritten `#[test]` modules,
    // so require macro-expansion provenance on the companion module before
    // trusting it. `from_expansion()` proves only that some macro produced the
    // module; it does not identify rstest.
    module_item.span.from_expansion() && module_has_inner_harness_descriptor_pairs(&items)
}

/// Returns whether `item` is the explicit `RSTEST_HARNESS_DESCRIPTOR` marker
/// const that rstest emits (and manual fixtures replicate) as synthesis
/// evidence.
fn is_harness_descriptor_const(item: &hir::Item<'_>) -> bool {
    matches!(
        item.kind,
        hir::ItemKind::Const(..) | hir::ItemKind::Static(..)
    ) && item
        .kind
        .ident()
        .is_some_and(|ident| ident.name == *HARNESS_DESCRIPTOR_SYMBOL)
}

/// Returns whether `items` contains a `fn` with a matching sibling `const`,
/// the `rustc --test` harness descriptor pattern.
///
/// A match requires a distinct `const` item with the same name as the function
/// and either a source-equal span or, when the module imports the `test` crate,
/// an adjacent position. The adjacency alternative covers split-span
/// descriptors: `extern crate test as t;` still counts because the original
/// crate name is what is matched.
///
/// Callers must first confirm that the enclosing module comes from macro
/// expansion. The pattern is emitted for every `#[test]` function and is not,
/// on its own, evidence that the module was synthesized by rstest.
///
/// # Complexity
///
/// The import scan is `O(m)` and stops at the first `test` import. The
/// function-to-const search then scans all `m` items to filter function
/// candidates and costs `O(p·m)` for the inner matching term of `p` candidates,
/// so that search totals `O(m + p·m)` and the pair scan totals `O(m + p·m)`
/// as well. Both the outer candidate search and the inner const search stop at
/// the first match.
fn module_has_inner_harness_descriptor_pairs<'tcx>(items: &[&'tcx hir::Item<'tcx>]) -> bool {
    let imports_test_crate = module_imports_test_crate(items);

    // From nightly-2026-10-30 the harness nests the test function inside a
    // `static` descriptor, so the function is no longer a module item. A
    // `static` beside `extern crate test` is the harness's descriptor.
    if imports_test_crate
        && items
            .iter()
            .any(|item| matches!(item.kind, hir::ItemKind::Static(..)))
    {
        return true;
    }

    items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.kind, hir::ItemKind::Fn { .. }))
        .any(|(fn_index, fn_item)| {
            let Some((fn_id, fn_name, fn_span)) =
                item_components(fn_item, |k| matches!(k, hir::ItemKind::Fn { .. }))
            else {
                return false;
            };
            items.iter().enumerate().any(|(const_index, sibling)| {
                item_components(sibling, |k| matches!(k, hir::ItemKind::Const(..))).is_some_and(
                    |(s_id, s_name, s_span)| {
                        s_id != fn_id
                            && s_name == fn_name
                            && (s_span.lo_hi() == fn_span.lo_hi()
                                || (imports_test_crate && fn_index.abs_diff(const_index) == 1))
                    },
                )
            })
        })
}

/// Returns whether `items` contains an `extern crate test` declaration.
///
/// The original crate name is matched, so an alias such as
/// `extern crate test as t` still counts. The split-span harness descriptor
/// alternative relies on this import.
fn module_imports_test_crate(items: &[&hir::Item<'_>]) -> bool {
    items.iter().any(|item| match item.kind {
        hir::ItemKind::ExternCrate(original_name, ident) => {
            original_name.unwrap_or(ident.name).as_str() == "test"
        }
        _ => false,
    })
}

/// Extracts `(hir_id, name, span)` from `item` when `kind_matches` returns
/// `true`.
fn item_components<'tcx>(
    item: &hir::Item<'tcx>,
    kind_matches: impl Fn(&hir::ItemKind<'tcx>) -> bool,
) -> Option<(hir::HirId, rustc_span::Symbol, rustc_span::Span)> {
    if !kind_matches(&item.kind) {
        return None;
    }
    let ident = item.kind.ident()?;
    Some((item.hir_id(), ident.name, item.span))
}
