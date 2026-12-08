//! HIR-to-`CcEvent` classification for Sonar cognitive complexity.
//!
//! Table 1 of the `brain_type` `ExecPlan` is the contract this module
//! implements.
//! One HIR construct maps to at most one [`CcEvent`]; nesting is raised by the
//! caller through [`NestingScope`](crate::brain_trust::NestingScope), so a
//! construct that both charges and nests is described once.
//!
//! Two rules are easy to get wrong and are handled here rather than at the call
//! site:
//!
//! - **Desugaring scaffolding is authored but transparent.** `for` lowers to a `match` around a
//!   `loop` around a `match`; `while` to a `loop` around an `if`; `.await` to a `match` around a
//!   `loop`. ADR 0013 classifies all of these as authored, so charging the scaffolding naively
//!   would double-count every loop in the program and report async code wholesale. A node whose
//!   span carries the construct's own `DesugaringKind` is therefore skipped.
//! - **`?` is a branch.** ADR 0016's ruling, applied through [`question_mark_event`].

use rustc_ast::ast::BinOpKind;
use rustc_hir::{Expr, ExprKind, LoopSource, MatchSource};
use rustc_span::{DesugaringKind, ExpnKind, Span};

use crate::brain_trust::{CcEvent, question_mark_event};

/// Classify one authored expression as a complexity event.
///
/// Returns `None` for a construct that charges nothing: a plain expression, a
/// recursion, an early `return`, or desugaring scaffolding.
///
/// # Examples
///
/// ```ignore
/// if let Some(event) = classify_expr(expr) {
///     scope.sinks().on_cc(event, is_generated);
/// }
/// ```
#[must_use]
pub fn classify_expr(expr: &Expr<'_>) -> Option<CcEvent> {
    match expr.kind {
        // The condition check a `while` or `for` lowering wraps around its body
        // is scaffolding for a loop that charges on its own node; an authored
        // `if` inside the body keeps its root span and still charges.
        ExprKind::If(..) if is_loop_scaffolding(expr.span) => None,
        ExprKind::If(..) => Some(CcEvent::StructuralNested),
        ExprKind::Match(_, _, source) => classify_match(source),
        ExprKind::Loop(_, _, source, _) => classify_loop(expr.span, source),
        ExprKind::Closure(..) => Some(CcEvent::NestingOnly),
        ExprKind::Binary(operator, left, _) => classify_binary(operator.node, left),
        // Sonar charges a `break` or `continue` only when it names a label;
        // an unlabelled exit is part of the loop's own structure.
        // Sonar charges a `break` or `continue` only when it names a label;
        // an unlabelled exit is part of the loop's own structure.
        ExprKind::Break(destination, _) | ExprKind::Continue(destination)
            if destination.label.is_some() =>
        {
            Some(CcEvent::Fundamental)
        }
        _ => None,
    }
}

/// Report whether `span` sits inside an authored desugaring.
///
/// This is *not* a "skip this node" predicate. A `for` loop's `Loop` node is
/// itself a desugaring, yet it is the authored construct that must charge.
/// Suppression is expressed per construct, in `classify_match` and
/// `classify_loop`, where the scaffolding node and the charging node can be
/// told apart by their `MatchSource` and `LoopSource`.
///
/// Crate-private: it is an implementation detail of the classifier, and
/// exposing it would invite callers to reach for the blanket skip this
/// documentation warns against.
#[must_use]
pub(crate) fn is_desugared_span(span: Span) -> bool { is_desugared(span) }

/// Report whether `span` is the condition `if` of a `while` or `for` lowering.
///
/// The walker needs this before it dispatches an `if`: a loop's synthetic
/// condition check must stay transparent even though every authored `if` takes
/// the hybrid-aware `if` walk.
#[must_use]
pub fn is_loop_scaffolding_span(span: Span) -> bool { is_loop_scaffolding(span) }

/// Charge one fundamental increment per *sequence* of like boolean operators.
///
/// Sonar charges a boolean-operator sequence once, not once per operator, so
/// only the outermost operator of a run charges. Arithmetic, comparison and
/// bitwise operators charge nothing at all: they are not predicate logic, and
/// charging them would swamp the score of ordinary numeric code.
fn classify_binary(operator: BinOpKind, left: &Expr<'_>) -> Option<CcEvent> {
    if !matches!(operator, BinOpKind::And | BinOpKind::Or) {
        return None;
    }
    // A nested `&&` under a `&&` (or `||` under `||`) is part of the same
    // sequence; only the outermost one charges.
    let continues_run = matches!(
        left.kind,
        ExprKind::Binary(inner, _, _) if inner.node == operator
    );
    if continues_run {
        None
    } else {
        Some(CcEvent::Fundamental)
    }
}

const fn classify_match(source: MatchSource) -> Option<CcEvent> {
    match source {
        MatchSource::Normal => Some(CcEvent::StructuralNested),
        MatchSource::TryDesugar(_) => question_mark_event(),
        // Every other desugared match is scaffolding whose authored source
        // charges elsewhere, or charges nothing at all:
        // - `for` lowers to a match over `IntoIterator::into_iter`, and the `Loop` node carries the
        //   charge;
        // - `.await` charges nothing under RFC 0010's open question 2, and an `async` block's body
        //   nests through its own `Closure` node;
        // - postfix `?` and format-argument matching charge through the expression they came from.
        MatchSource::ForLoopDesugar
        | MatchSource::AwaitDesugar
        | MatchSource::Postfix
        | MatchSource::FormatArgs => None,
    }
}

fn classify_loop(span: Span, source: LoopSource) -> Option<CcEvent> {
    match source {
        // A `loop` written in source charges. The `loop` that `.await`
        // lowering introduces carries `LoopSource::Loop` too, so its span's
        // desugaring kind is what distinguishes it.
        LoopSource::Loop => {
            if is_desugared_span(span) {
                None
            } else {
                Some(CcEvent::StructuralNested)
            }
        }
        // `for` and `while` are authored once each: their `match` and `if`
        // scaffolding above is transparent, and the loop node charges.
        LoopSource::While | LoopSource::ForLoop => Some(CcEvent::StructuralNested),
    }
}

/// Report whether `span` is the condition scaffolding of a loop lowering.
///
/// `while` and `for` lower to a `Loop` whose body starts with a synthetic
/// `if` that tests the condition and breaks. That `if` carries the loop's
/// desugaring context; authored expressions inside the written body keep their
/// own root spans, so checking the context distinguishes the two.
fn is_loop_scaffolding(span: Span) -> bool {
    let context = span.ctxt();
    if context.is_root() {
        return false;
    }
    matches!(
        context.outer_expn_data().kind,
        ExpnKind::Desugaring(DesugaringKind::ForLoop | DesugaringKind::WhileLoop)
    )
}

/// Report whether `span` came from a compiler desugaring.
///
/// Desugarings are authored under ADR 0013 (their source is in the file), but
/// their *scaffolding* is compiler-generated, so this predicate distinguishes
/// the two without confusing a macro with a desugaring.
fn is_desugared(span: Span) -> bool {
    let context = span.ctxt();
    if context.is_root() {
        return false;
    }
    matches!(
        context.outer_expn_data().kind,
        ExpnKind::Desugaring(
            DesugaringKind::Await
                | DesugaringKind::ForLoop
                | DesugaringKind::WhileLoop
                | DesugaringKind::Async
                | DesugaringKind::QuestionMark
        )
    )
}

#[cfg(test)]
mod tests {
    //! The classifier is exercised end-to-end by the UI fixtures; these tests
    //! pin the parts that can be checked without building an `Expr`.

    use rustc_span::DUMMY_SP;

    use super::is_desugared;

    #[test]
    fn a_root_span_is_not_desugared() {
        assert!(
            !is_desugared(DUMMY_SP),
            "a dummy span has a root context and is authored"
        );
    }
}
