//! Block selection and statement-slot planning for the HIR adapter.
//!
//! Planning decides which blocks and statements are user-written, and builds
//! the map from a statement's HIR ids to its slot so mutation events can be
//! attributed. It never descends into nested bodies.

use std::collections::HashMap;

use rustc_hir::{
    self as hir,
    HirId,
    intravisit::{self, Visitor, nested_filter},
};
use rustc_span::Span;
use whitaker_common::rstest::{UserEditableSpan, recover_user_editable_span};
use whitaker_lint_core::span_recovery_frames;

use super::classify;

/// One block selected for lowering, still referring to HIR nodes.
pub(crate) struct PlannedBlock<'tcx> {
    pub(crate) hir_id: HirId,
    pub(crate) span: Span,
    pub(crate) stmts: Vec<Option<&'tcx hir::Stmt<'tcx>>>,
    pub(crate) tail: Option<&'tcx hir::Expr<'tcx>>,
}

/// Collects the direct, user-editable blocks of one body.
pub(crate) fn plan_body<'tcx>(body: &'tcx hir::Body<'tcx>) -> Vec<PlannedBlock<'tcx>> {
    let mut collector = BlockCollector { blocks: Vec::new() };
    collector.visit_expr(body.value);
    collector.blocks.into_iter().map(plan_block).collect()
}

/// Reports whether a span is user-editable with no macro frames at all.
fn is_direct(span: Span) -> bool {
    matches!(
        recover_user_editable_span(&span_recovery_frames(span)),
        UserEditableSpan::Direct(_)
    )
}

/// Reports whether a statement came from a compiler desugaring.
const fn is_desugared_statement(stmt: &hir::Stmt<'_>) -> bool {
    match stmt.kind {
        hir::StmtKind::Let(local) => {
            local.super_.is_some() || !classify::is_user_local_source(local.source)
        }
        _ => false,
    }
}

/// Selects the statements and tail of one block for lowering.
fn plan_block<'tcx>(block: &'tcx hir::Block<'tcx>) -> PlannedBlock<'tcx> {
    PlannedBlock {
        hir_id: block.hir_id,
        span: block.span,
        stmts: block
            .stmts
            .iter()
            .map(|stmt| {
                if is_desugared_statement(stmt) {
                    None
                } else {
                    Some(stmt)
                }
            })
            .collect(),
        tail: block.expr,
    }
}

/// Maps every attributable HIR id to its statement slot.
pub(crate) fn slot_map(planned: &[PlannedBlock<'_>]) -> HashMap<HirId, (usize, usize)> {
    let mut slots = HashMap::new();
    for (block_index, block) in planned.iter().enumerate() {
        for (statement_index, planned_stmt) in block.stmts.iter().enumerate() {
            let Some(stmt) = planned_stmt else {
                continue;
            };
            for key in statement_keys(stmt) {
                slots.insert(key, (block_index, statement_index));
            }
        }
        if let Some(tail) = block.tail {
            slots.insert(tail.hir_id, (block_index, block.stmts.len()));
        }
    }
    slots
}

/// Returns every HIR id whose events belong to this statement.
fn statement_keys(stmt: &hir::Stmt<'_>) -> Vec<HirId> {
    let mut keys = vec![stmt.hir_id];
    match stmt.kind {
        hir::StmtKind::Let(local) => keys.push(local.hir_id),
        hir::StmtKind::Semi(expr) | hir::StmtKind::Expr(expr) => keys.push(expr.hir_id),
        hir::StmtKind::Item(_) => {}
    }
    keys
}

/// Collects the direct blocks of one body without descending into nested
/// bodies.
struct BlockCollector<'tcx> {
    blocks: Vec<&'tcx hir::Block<'tcx>>,
}

impl<'tcx> Visitor<'tcx> for BlockCollector<'tcx> {
    type NestedFilter = nested_filter::None;

    /// Records a block, then visits its statements and tail.
    fn visit_block(&mut self, block: &'tcx hir::Block<'tcx>) {
        if is_direct(block.span) {
            self.blocks.push(block);
        }
        intravisit::walk_block(self, block);
    }
}
