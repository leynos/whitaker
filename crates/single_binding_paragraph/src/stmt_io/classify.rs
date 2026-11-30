//! Pure HIR classifications used by the statement I/O adapter.
//!
//! Keeping these mappings out of the visitors lets `rstest` tables pin every
//! arm without constructing a `LateContext`.

use rustc_hir::{
    self as hir,
    ByRef,
    ClosureKind,
    LocalSource,
    LoopSource,
    MatchSource,
    PatKind,
    YieldSource,
};
use rustc_span::Span;
use whitaker_common::paragraph::{GuardKind, StmtForm};

/// Returns the guard a `match` expression contributes, if any.
///
/// `AwaitDesugar` and `TryDesugar` are handled by the caller, which visits
/// only the scrutinee so the desugared control flow is not mistaken for user
/// control flow.
#[must_use]
pub(crate) const fn guard_for_match_source(source: MatchSource) -> Option<GuardKind> {
    match source {
        MatchSource::Normal | MatchSource::Postfix => Some(GuardKind::Branch),
        MatchSource::ForLoopDesugar => Some(GuardKind::Loop),
        MatchSource::TryDesugar(_) => Some(GuardKind::EscapingExit),
        MatchSource::AwaitDesugar => Some(GuardKind::Await),
        MatchSource::FormatArgs => None,
    }
}

/// Returns the guard a `yield` contributes.
#[must_use]
pub(crate) const fn guard_for_yield_source(source: YieldSource) -> GuardKind {
    match source {
        YieldSource::Await { .. } => GuardKind::Await,
        YieldSource::Yield => GuardKind::EscapingExit,
    }
}

/// Returns the guard a closure-like expression contributes.
#[must_use]
pub(crate) const fn guard_for_closure_kind(kind: ClosureKind) -> GuardKind {
    match kind {
        ClosureKind::Closure => GuardKind::Closure,
        ClosureKind::Coroutine(_) | ClosureKind::CoroutineClosure(_) => GuardKind::AsyncBlock,
    }
}

/// Returns the guard a loop source contributes.
#[must_use]
pub(crate) const fn guard_for_loop_source(_source: LoopSource) -> GuardKind { GuardKind::Loop }

/// Reports whether a `let` statement came from user code.
#[must_use]
pub(crate) const fn is_user_local_source(source: LocalSource) -> bool {
    matches!(source, LocalSource::Normal)
}

/// Returns the simple-`let` form when the statement can be the sink
/// `let out = init;`.
///
/// A `ref`, `ref mut`, or `mut` binding mode keeps the pattern out of the
/// form, and so does a missing initializer or an `else` block: only a plain
/// binding with an initializer and no `else` is the sink shape the rule looks
/// for. A `let … else` statement has no single expression to extract, because
/// its value is only defined when the pattern matches.
#[must_use]
pub(crate) const fn simple_let_form(
    pat: &hir::Pat<'_>,
    is_ascribed: bool,
    has_initializer: bool,
    has_else: bool,
) -> Option<StmtForm<hir::ItemLocalId>> {
    if !has_initializer || has_else {
        return None;
    }
    match pat.kind {
        PatKind::Binding(mode, hir_id, _, None) if matches!(mode.0, ByRef::No) => {
            Some(StmtForm::SimpleLet {
                binding: hir_id.local_id,
                is_ascribed,
            })
        }
        _ => None,
    }
}
/// Returns the macro guard a statement's span earns, if any.
///
/// A statement produced by a macro expansion is flagged; a desugaring is not,
/// because it has no macro definition to skip.
pub(crate) fn macro_guard(span: Span) -> Option<GuardKind> {
    if !span.from_expansion() {
        return None;
    }
    match span.ctxt().outer_expn_data().macro_def_id {
        Some(def_id) if def_id.is_local() => Some(GuardKind::MacroGenerated),
        Some(_) => Some(GuardKind::ExternalMacroGenerated),
        None => None,
    }
}

#[cfg(test)]
#[path = "classify_tests.rs"]
mod tests;
