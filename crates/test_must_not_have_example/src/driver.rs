//! Lint crate enforcing example-free documentation for test functions.

use std::borrow::Cow;

use log::debug;
use rustc_attr_ir::Attribute as HirAttribute;
use rustc_hir as hir;
use rustc_hir::Node;
use rustc_lint::{LateContext, LateLintPass, LintContext};
use rustc_span::{Ident, Span, Symbol};
use serde::Deserialize;
use whitaker_common::{
    AttributePath,
    i18n::{
        Arguments,
        DiagnosticMessageSet,
        FluentValue,
        Localizer,
        MessageKey,
        MessageResolution,
        get_localizer_for_lint,
        safe_resolve_message_set,
    },
};
use whitaker_lint_core::{
    SharedConfig,
    hir::{attribute_doc_str, has_test_like_hir_attributes},
    report_internal_warning,
};

use crate::heuristics::{DocExampleViolation, detect_example_violation};

const LINT_NAME: &str = "test_must_not_have_example";
const MESSAGE_KEY: MessageKey<'static> = MessageKey::new("test_must_not_have_example");

#[derive(Default, Deserialize)]
struct Config {
    #[serde(default)]
    additional_test_attributes: Vec<String>,
}

mod declaration {
    //! Dylint lint declaration and registration glue.
    //!
    //! `impl_late_lint!` expands to the Dylint ABI entry point and the
    //! `impl_lint_pass!` accessor, neither of which has a source location that
    //! could carry documentation. Isolating the invocation keeps the expectation
    //! scoped to exactly those generated items.

    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no documentable source location"
    )]

    use super::TestMustNotHaveExample;

    dylint_linting::impl_late_lint! {
        /// Warns when a test function's documentation contains an example.
        pub TEST_MUST_NOT_HAVE_EXAMPLE,
        Warn,
        "test functions should not include examples or fenced code in documentation",
        TestMustNotHaveExample::default()
    }
}

pub use declaration::TEST_MUST_NOT_HAVE_EXAMPLE;

/// Lint pass that checks test documentation for example sections.
pub struct TestMustNotHaveExample {
    /// Additional attribute paths configured as test-like markers.
    additional_test_attributes: Vec<AttributePath>,
    /// Localized message resolver used for emitted diagnostics.
    localizer: Localizer,
}

struct FunctionSite<'a> {
    name: &'a str,
    span: Span,
}

enum ItemKindInfo<'a> {
    Item {
        ident: Ident,
        attrs: &'a [HirAttribute],
    },
    ImplItem {
        ident: &'a Ident,
        attrs: &'a [HirAttribute],
    },
    TraitItem {
        ident: &'a Ident,
        attrs: &'a [HirAttribute],
    },
}

impl<'a> ItemKindInfo<'a> {
    /// Return the identifier shared by each function-like item variant.
    const fn ident(&self) -> &Ident {
        match self {
            ItemKindInfo::Item { ident, .. } => ident,
            ItemKindInfo::ImplItem { ident, .. } | ItemKindInfo::TraitItem { ident, .. } => ident,
        }
    }

    /// Return the attributes shared by each function-like item variant.
    const fn attrs(&self) -> &'a [HirAttribute] {
        match self {
            ItemKindInfo::Item { attrs, .. }
            | ItemKindInfo::ImplItem { attrs, .. }
            | ItemKindInfo::TraitItem { attrs, .. } => attrs,
        }
    }
}

/// Macro to implement check methods for function-bearing HIR items.
macro_rules! impl_check_method {
    ($method_name:ident, $item_type:ty, $kind_pattern:pat, $variant:ident) => {
        fn $method_name(&mut self, cx: &LateContext<'tcx>, item: &'tcx $item_type) {
            if let $kind_pattern = item.kind {
                let attrs = cx.tcx.hir_attrs(item.hir_id());
                self.check_function_item(
                    cx,
                    &ItemKindInfo::$variant {
                        ident: &item.ident,
                        attrs,
                    },
                    None,
                );
            }
        }
    };
}

impl Default for TestMustNotHaveExample {
    fn default() -> Self {
        Self {
            additional_test_attributes: Vec::new(),
            localizer: Localizer::new(None),
        }
    }
}

impl<'tcx> LateLintPass<'tcx> for TestMustNotHaveExample {
    fn check_crate(&mut self, _cx: &LateContext<'tcx>) {
        let config = match dylint_linting::config::<Config>(LINT_NAME) {
            Ok(Some(config)) => config,
            Ok(None) => Config::default(),
            Err(error) => {
                debug!(
                    target: LINT_NAME,
                    "failed to parse `{LINT_NAME}` configuration: {error}; using defaults"
                );
                Config::default()
            }
        };

        self.additional_test_attributes = config
            .additional_test_attributes
            .iter()
            .map(|path| AttributePath::from(path.as_str()))
            .collect();

        let shared_config = SharedConfig::load();
        self.localizer = get_localizer_for_lint(LINT_NAME, shared_config.locale());
    }

    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        if let hir::ItemKind::Fn { .. } = item.kind {
            let Some(ident) = item.kind.ident() else {
                return;
            };
            let attrs = cx.tcx.hir_attrs(item.hir_id());
            self.check_function_item(cx, &ItemKindInfo::Item { ident, attrs }, Some(item));
        }
    }

    impl_check_method!(
        check_impl_item,
        hir::ImplItem<'tcx>,
        hir::ImplItemKind::Fn(..),
        ImplItem
    );
    impl_check_method!(
        check_trait_item,
        hir::TraitItem<'tcx>,
        hir::TraitItemKind::Fn(..),
        TraitItem
    );
}

impl TestMustNotHaveExample {
    /// Find a forbidden documentation example on a test function.
    fn detect_violation(attrs: &[HirAttribute], is_test: bool) -> Option<DocExampleViolation> {
        if !is_test {
            return None;
        }

        let doc_text = collect_doc_text(attrs);
        if doc_text.is_empty() {
            return None;
        }

        detect_example_violation(&doc_text)
    }

    /// Emit the localized diagnostic for a forbidden test documentation example.
    fn emit_violation(
        &self,
        cx: &LateContext<'_>,
        function: &FunctionSite<'_>,
        violation: DocExampleViolation,
    ) {
        let messages = localized_messages(&self.localizer, function.name, violation, |message| {
            report_internal_warning(cx, &message);
        });
        let primary = messages.primary().to_owned();
        let note = messages.note().to_owned();
        let help = messages.help().to_owned();

        cx.emit_span_lint(
            TEST_MUST_NOT_HAVE_EXAMPLE,
            function.span,
            rustc_lint::errors::DiagDecorator(move |lint| {
                lint.primary_message(primary);
                lint.note(note);
                lint.help(help);
            }),
        );
    }

    /// Check a function-like item and report any forbidden documentation example.
    fn check_function_item<'tcx>(
        &mut self,
        cx: &LateContext<'tcx>,
        item_info: &ItemKindInfo<'_>,
        item: Option<&'tcx hir::Item<'tcx>>,
    ) {
        let attrs = item_info.attrs();
        let is_test = item.map_or_else(
            || has_test_like_hir_attributes(attrs, self.additional_test_attributes.as_slice()),
            |test_item| {
                is_test_function_item(
                    cx,
                    test_item,
                    attrs,
                    self.additional_test_attributes.as_slice(),
                )
            },
        );

        if let Some(violation) = Self::detect_violation(attrs, is_test) {
            self.emit_violation(
                cx,
                &FunctionSite {
                    name: item_info.ident().name.as_str(),
                    span: item_info.ident().span,
                },
                violation,
            );
        }
    }
}

fn is_test_function_item<'tcx>(
    cx: &LateContext<'tcx>,
    item: &'tcx hir::Item<'tcx>,
    attrs: &[HirAttribute],
    additional_test_attributes: &[AttributePath],
) -> bool {
    has_test_like_hir_attributes(attrs, additional_test_attributes)
        || is_harness_marked_test_function(cx, item)
}

fn is_harness_marked_test_function<'tcx>(
    cx: &LateContext<'tcx>,
    item: &'tcx hir::Item<'tcx>,
) -> bool {
    if !cx.tcx.sess.opts.test {
        return false;
    }

    let Some(function_ident) = item.kind.ident() else {
        return false;
    };

    let function_hir_id = item.hir_id();
    let function_name = function_ident.name;
    let function_span = item.span;
    let mut parents = cx.tcx.hir_parent_iter(item.hir_id());
    let Some((_, parent_node)) = parents.next() else {
        return false;
    };

    match parent_node {
        Node::Item(parent_item) => {
            let hir::ItemKind::Mod(_, module) = parent_item.kind else {
                return false;
            };
            module
                .item_ids
                .iter()
                .map(|id| cx.tcx.hir_item(*id))
                .any(|sibling| {
                    is_matching_harness_test_descriptor(
                        function_hir_id,
                        function_name,
                        function_span,
                        sibling,
                    )
                })
        }
        Node::Crate(_crate_node) => cx
            .tcx
            .hir_crate_items(())
            .free_items()
            .map(|id| cx.tcx.hir_item(id))
            .any(|sibling| {
                is_matching_harness_test_descriptor(
                    function_hir_id,
                    function_name,
                    function_span,
                    sibling,
                )
            }),
        _ => false,
    }
}

fn is_matching_harness_test_descriptor(
    function_hir_id: hir::HirId,
    function_name: Symbol,
    function_span: Span,
    sibling: &hir::Item<'_>,
) -> bool {
    // The `rustc --test` harness may synthesize a const descriptor that shares
    // the test function's name and span; matching this pair lets us recover
    // test context when the original marker attribute is unavailable.
    sibling.hir_id() != function_hir_id
        && matches!(sibling.kind, hir::ItemKind::Const(..))
        && sibling
            .kind
            .ident()
            .is_some_and(|ident| ident.name == function_name && sibling.span == function_span)
}

fn collect_doc_text(attrs: &[HirAttribute]) -> String {
    let mut doc_text = String::new();
    for doc in attrs.iter().filter_map(attribute_doc_str) {
        doc_text.push_str(doc.as_str());
        doc_text.push('\n');
    }
    doc_text
}

/// Resolve diagnostic messages for a documentation-example violation.
fn localized_messages(
    localizer: &Localizer,
    function_name: &str,
    violation: DocExampleViolation,
    report_bug: impl FnOnce(String),
) -> DiagnosticMessageSet {
    let mut args: Arguments<'static> = Arguments::default();
    args.insert(
        Cow::Borrowed("test"),
        FluentValue::from(function_name.to_owned()),
    );

    let reason = violation.note_detail();
    args.insert(
        Cow::Borrowed("reason"),
        FluentValue::from(reason.to_owned()),
    );
    let resolution = MessageResolution {
        lint_name: LINT_NAME,
        key: MESSAGE_KEY,
        args: &args,
    };
    safe_resolve_message_set(localizer, resolution, report_bug, move || {
        fallback_messages(function_name, reason)
    })
}

fn fallback_messages(function_name: &str, reason: &str) -> DiagnosticMessageSet {
    DiagnosticMessageSet::new(
        format!("Remove example sections from test {function_name} documentation."),
        format!("The docs for {function_name} contain {reason}."),
        String::from("Drop the example or move it into standalone user-facing documentation."),
    )
}
