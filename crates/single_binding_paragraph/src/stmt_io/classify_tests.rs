//! Unit tests for the adapter's pure HIR classifications.

use rstest::rstest;
use rustc_hir::{
    self as hir,
    BindingMode,
    ClosureKind,
    CoroutineDesugaring,
    CoroutineKind,
    CoroutineSource,
    HirId,
    ItemLocalId,
    LocalSource,
    LoopSource,
    MatchSource,
    OwnerId,
    PatKind,
    YieldSource,
    def_id::CRATE_DEF_ID,
};
use rustc_span::{DUMMY_SP, Ident, sym};
use whitaker_common::paragraph::{GuardKind, StmtForm};

use super::{
    guard_for_closure_kind,
    guard_for_loop_source,
    guard_for_match_source,
    guard_for_yield_source,
    is_user_local_source,
    macro_guard,
    simple_let_form,
};

/// The local a synthetic binding pattern names.
const BINDING_LOCAL: ItemLocalId = ItemLocalId::from_u32(7);

/// The pattern's own HIR id, distinct from the binding it records.
const PAT_LOCAL: ItemLocalId = ItemLocalId::from_u32(99);

/// Builds a synthetic pattern carrying `kind` for a pure-classification test.
fn synthetic_pat(kind: PatKind<'static>) -> hir::Pat<'static> {
    hir::Pat {
        hir_id: HirId {
            owner: OwnerId {
                def_id: CRATE_DEF_ID,
            },
            local_id: PAT_LOCAL,
        },
        kind,
        span: DUMMY_SP,
        default_binding_modes: true,
    }
}

/// Returns the `PatKind` for a plain binding.
fn plain_binding() -> PatKind<'static> {
    PatKind::Binding(
        BindingMode::NONE,
        HirId {
            owner: OwnerId {
                def_id: CRATE_DEF_ID,
            },
            local_id: BINDING_LOCAL,
        },
        Ident::with_dummy_span(sym::underscore_const_names),
        None,
    )
}

#[rstest]
#[case::normal(MatchSource::Normal, Some(GuardKind::Branch))]
#[case::postfix(MatchSource::Postfix, Some(GuardKind::Branch))]
#[case::for_loop(MatchSource::ForLoopDesugar, Some(GuardKind::Loop))]
#[case::try_desugar(
    MatchSource::TryDesugar(rustc_hir::CRATE_HIR_ID),
    Some(GuardKind::EscapingExit)
)]
/// Verifies that match sources map to their guards.
#[case::await_desugar(MatchSource::AwaitDesugar, Some(GuardKind::Await))]
#[case::format_args(MatchSource::FormatArgs, None)]
fn match_sources_map_to_their_guards(
    #[case] source: MatchSource,
    #[case] expected: Option<GuardKind>,
) {
    assert_eq!(guard_for_match_source(source), expected);
}

/// Verifies that yield sources map to their guards.
#[rstest]
#[case::plain_yield(YieldSource::Yield, GuardKind::EscapingExit)]
#[case::await_yield(YieldSource::Await { expr: None }, GuardKind::Await)]
fn yield_sources_map_to_their_guards(#[case] source: YieldSource, #[case] expected: GuardKind) {
    assert_eq!(guard_for_yield_source(source), expected);
}

#[rstest]
#[case::plain_closure(ClosureKind::Closure, GuardKind::Closure)]
#[case::async_block(
    ClosureKind::Coroutine(CoroutineKind::Desugared(
        CoroutineDesugaring::Async,
        CoroutineSource::Block,
    )),
    GuardKind::AsyncBlock
)]
#[case::async_closure(
    ClosureKind::CoroutineClosure(CoroutineDesugaring::Async),
    GuardKind::AsyncBlock
)]
/// Verifies that closure kinds map to their guards.
fn closure_kinds_map_to_their_guards(#[case] kind: ClosureKind, #[case] expected: GuardKind) {
    assert_eq!(guard_for_closure_kind(kind), expected);
}

/// Verifies that every loop source records a loop guard.
#[rstest]
#[case::plain(LoopSource::Loop)]
#[case::while_loop(LoopSource::While)]
#[case::for_loop(LoopSource::ForLoop)]
fn every_loop_source_records_a_loop_guard(#[case] source: LoopSource) {
    assert_eq!(guard_for_loop_source(source), GuardKind::Loop);
}

/// Verifies that only normal locals are user-written.
#[rstest]
#[case::normal(LocalSource::Normal, true)]
#[case::async_fn(LocalSource::AsyncFn, false)]
#[case::await_desugar(LocalSource::AwaitDesugar, false)]
#[case::assign_desugar(LocalSource::AssignDesugar, false)]
fn only_normal_locals_are_user_written(#[case] source: LocalSource, #[case] expected: bool) {
    assert_eq!(is_user_local_source(source), expected);
}

/// Returns the sink form a plain, initialized binding classifies to.
fn plain_sink(is_ascribed: bool) -> StmtForm<ItemLocalId> {
    StmtForm::SimpleLet {
        binding: BINDING_LOCAL,
        is_ascribed,
    }
}

/// Verifies that a plain initialized binding is the sink form.
#[test]
fn a_plain_initialized_binding_is_the_sink_form() {
    let pat = synthetic_pat(plain_binding());

    assert_eq!(
        simple_let_form(&pat, false, true, false),
        Some(plain_sink(false))
    );
    assert_eq!(
        simple_let_form(&pat, true, true, false),
        Some(plain_sink(true)),
        "an ascription keeps the sink form"
    );
}

#[rstest]
#[case::no_initializer(plain_binding(), false, None)]
#[case::ref_binding(
    PatKind::Binding(
        BindingMode::REF,
        HirId { owner: OwnerId { def_id: CRATE_DEF_ID }, local_id: BINDING_LOCAL },
        Ident::with_dummy_span(sym::underscore_const_names),
        None,
    ),
    true,
    None
)]
#[case::ref_mut_binding(
    PatKind::Binding(
        BindingMode::REF_MUT,
        HirId { owner: OwnerId { def_id: CRATE_DEF_ID }, local_id: BINDING_LOCAL },
        Ident::with_dummy_span(sym::underscore_const_names),
        None,
    ),
    true,
    None
)]
/// Verifies that other patterns are not sinks.
#[case::wildcard(PatKind::Wild, true, None)]
fn other_patterns_are_not_sinks(
    #[case] kind: PatKind<'static>,
    #[case] has_initializer: bool,
    #[case] expected: Option<StmtForm<ItemLocalId>>,
) {
    let pat = synthetic_pat(kind);

    assert_eq!(
        simple_let_form(&pat, false, has_initializer, false),
        expected
    );
}

/// Verifies that a `let … else` statement is never the sink form.
#[test]
fn a_let_else_statement_is_never_the_sink_form() {
    let pat = synthetic_pat(plain_binding());

    assert_eq!(
        simple_let_form(&pat, false, true, true),
        None,
        "a let-else has no single expression whose value defines the binding"
    );
}

/// Verifies that the sink form ignores the statement ascription on rejection.
#[test]
fn the_sink_form_ignores_the_statement_ascription_on_rejection() {
    let pat = synthetic_pat(PatKind::Wild);

    assert_eq!(
        simple_let_form(&pat, false, false, false),
        None,
        "a missing initializer has no sink form even without an ascription"
    );
}

/// Verifies that an unexpanded span earns no macro guard.
#[test]
fn an_unexpanded_span_earns_no_macro_guard() {
    assert_eq!(macro_guard(DUMMY_SP), None);
}
