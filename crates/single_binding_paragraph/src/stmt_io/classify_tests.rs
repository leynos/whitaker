//! Unit tests for the adapter's pure HIR classifications.

use rstest::rstest;
use rustc_hir::{
    ClosureKind,
    CoroutineDesugaring,
    CoroutineKind,
    CoroutineSource,
    LocalSource,
    LoopSource,
    MatchSource,
    YieldSource,
};
use whitaker_common::paragraph::GuardKind;

use super::{
    guard_for_closure_kind,
    guard_for_loop_source,
    guard_for_match_source,
    guard_for_yield_source,
    is_user_local_source,
};

#[rstest]
#[case::normal(MatchSource::Normal, Some(GuardKind::Branch))]
#[case::postfix(MatchSource::Postfix, Some(GuardKind::Branch))]
#[case::for_loop(MatchSource::ForLoopDesugar, Some(GuardKind::Loop))]
#[case::try_desugar(
    MatchSource::TryDesugar(rustc_hir::CRATE_HIR_ID),
    Some(GuardKind::EscapingExit)
)]
#[case::await_desugar(MatchSource::AwaitDesugar, Some(GuardKind::Await))]
#[case::format_args(MatchSource::FormatArgs, None)]
fn match_sources_map_to_their_guards(
    #[case] source: MatchSource,
    #[case] expected: Option<GuardKind>,
) {
    assert_eq!(guard_for_match_source(source), expected);
}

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
fn closure_kinds_map_to_their_guards(#[case] kind: ClosureKind, #[case] expected: GuardKind) {
    assert_eq!(guard_for_closure_kind(kind), expected);
}

#[rstest]
#[case::plain(LoopSource::Loop)]
#[case::while_loop(LoopSource::While)]
#[case::for_loop(LoopSource::ForLoop)]
fn every_loop_source_records_a_loop_guard(#[case] source: LoopSource) {
    assert_eq!(guard_for_loop_source(source), GuardKind::Loop);
}

#[rstest]
#[case::normal(LocalSource::Normal, true)]
#[case::async_fn(LocalSource::AsyncFn, false)]
#[case::await_desugar(LocalSource::AwaitDesugar, false)]
#[case::assign_desugar(LocalSource::AssignDesugar, false)]
fn only_normal_locals_are_user_written(#[case] source: LocalSource, #[case] expected: bool) {
    assert_eq!(is_user_local_source(source), expected);
}
