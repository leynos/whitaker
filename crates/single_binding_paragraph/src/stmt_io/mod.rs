//! HIR lowering into the compiler-free statement I/O model.
//!
//! The adapter lists the blocks of one body whose spans recover to
//! `UserEditableSpan::Direct`, lowers every user-written statement into a
//! `StmtIo` fact, and attributes mutation events from rustc's
//! `ExprUseVisitor` to the statement that contains them. It does not descend
//! into nested bodies: every function, closure, and coroutine body is lowered
//! by its own `check_fn` call.

mod classify;
mod facts;
mod mutations;
mod plan;

use std::collections::{BTreeSet, HashMap};

use rustc_hir::{self as hir, HirId, ItemLocalId, def_id::LocalDefId};
use rustc_lint::LateContext;
use rustc_span::Span;
use whitaker_common::paragraph::{GuardKind, StmtForm, StmtIo, StmtIoBuilder, StmtIoError};

use self::{
    classify::macro_guard,
    mutations::MutationEffect,
    plan::{PlannedBlock, plan_body, slot_map},
};

/// One lowered statement, aligned with its position in the block.
pub(crate) struct StmtEntry {
    /// The statement's own HIR id, retained for later diagnostics.
    #[expect(dead_code, reason = "8.3.3 diagnostics locate the statement by HIR id")]
    pub(crate) hir_id: HirId,
    /// The statement's span.
    pub(crate) span: Span,
    /// The statement's facts.
    pub(crate) io: StmtIo<ItemLocalId>,
}

/// One lowered block.
pub(crate) struct BlockIo {
    /// The block's own HIR id.
    pub(crate) hir_id: HirId,
    /// The block's span.
    pub(crate) span: Span,
    /// Index-aligned with `block.stmts`; `None` marks a skipped desugared
    /// statement.
    pub(crate) stmts: Vec<Option<StmtEntry>>,
    /// The block's tail expression, when it has one.
    pub(crate) tail: Option<StmtEntry>,
    /// Well-formedness violations found while lowering the block.
    pub(crate) violations: Vec<String>,
}

/// Lowers every listed block of one body.
pub(crate) fn lower_body<'tcx>(
    cx: &LateContext<'tcx>,
    body: &'tcx hir::Body<'tcx>,
    def_id: LocalDefId,
) -> Vec<BlockIo> {
    let planned = plan_body(body);
    if planned.is_empty() {
        return Vec::new();
    }
    let slots = slot_map(&planned);
    let collected = mutations::collect(
        cx,
        def_id,
        body,
        &mutations::MutationSlots {
            slots: &slots,
            body_root: body.value.hir_id,
        },
    );
    // A failed pass leaves partial events behind. Reporting them as though the
    // body were fully walked would understate the paragraph's effects, so the
    // incompleteness is recorded against every block instead.
    let mut grouped = group_mutations(collected.events);
    let internal_params = coroutine_parameters(cx, def_id, body);
    planned
        .iter()
        .enumerate()
        .map(|(index, block)| {
            let context = BlockContext {
                cx,
                block_index: index,
                internal_params: &internal_params,
            };
            let mut lowered = lower_block(&context, block, &mut grouped);
            if !collected.is_complete {
                lowered
                    .violations
                    .push(String::from("mutations-incomplete"));
            }
            lowered
        })
        .collect()
}

/// Returns the compiler-generated coroutine parameters of one body.
///
/// A coroutine body takes the resume argument as a parameter. It is not a user
/// local, so every statement reads it as an internal binding rather than as a
/// paragraph input. Closure parameters are user-written and stay free.
fn coroutine_parameters(
    cx: &LateContext<'_>,
    def_id: LocalDefId,
    body: &hir::Body<'_>,
) -> BTreeSet<ItemLocalId> {
    let mut parameters = BTreeSet::new();
    let hir::Node::Expr(expr) = cx.tcx.hir_node(cx.tcx.local_def_id_to_hir_id(def_id)) else {
        return parameters;
    };
    let hir::ExprKind::Closure(closure) = expr.kind else {
        return parameters;
    };
    if !matches!(closure.kind, hir::ClosureKind::Coroutine(_)) {
        return parameters;
    }
    for param in body.params {
        param.pat.each_binding_or_first(&mut |_, hir_id, _, _| {
            parameters.insert(hir_id.local_id);
        });
    }
    parameters
}

/// Collects mutations by the statement slot they belong to.
fn group_mutations(
    events: Vec<mutations::AttributedMutation>,
) -> HashMap<(usize, usize), Vec<(ItemLocalId, MutationEffect)>> {
    let mut grouped: HashMap<(usize, usize), Vec<(ItemLocalId, MutationEffect)>> = HashMap::new();
    for event in events {
        grouped
            .entry((event.block, event.statement))
            .or_default()
            .push((event.local, event.effect));
    }
    grouped
}

/// The collected parts of one statement, before they are built into a fact.
struct StatementInput {
    form: StmtForm<ItemLocalId>,
    span: Span,
    defs: Vec<ItemLocalId>,
    facts: facts::StatementFacts,
    effects: Vec<(ItemLocalId, MutationEffect)>,
}

/// The per-body context one block's lowering shares.
struct BlockContext<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    block_index: usize,
    internal_params: &'a BTreeSet<ItemLocalId>,
}

/// The accumulators one block's lowering fills.
struct BlockLowering<'a> {
    grouped: &'a mut HashMap<(usize, usize), Vec<(ItemLocalId, MutationEffect)>>,
    block_index: usize,
    internal_params: &'a BTreeSet<ItemLocalId>,
    lowered: Vec<(Span, StmtIo<ItemLocalId>)>,
    violations: Vec<String>,
}

impl BlockLowering<'_> {
    /// Removes the mutation events attributed to one statement slot.
    fn take_effects(&mut self, statement_index: usize) -> Vec<(ItemLocalId, MutationEffect)> {
        self.grouped
            .remove(&(self.block_index, statement_index))
            .unwrap_or_default()
    }
}

/// Lowers one block and its well-formedness checks.
fn lower_block<'tcx>(
    context: &BlockContext<'_, 'tcx>,
    block: &PlannedBlock<'tcx>,
    grouped: &mut HashMap<(usize, usize), Vec<(ItemLocalId, MutationEffect)>>,
) -> BlockIo {
    let cx = context.cx;
    let mut lowering = BlockLowering {
        grouped,
        block_index: context.block_index,
        internal_params: context.internal_params,
        lowered: Vec::new(),
        violations: Vec::new(),
    };
    let mut stmts = Vec::with_capacity(block.stmts.len());
    for (statement_index, planned_stmt) in block.stmts.iter().enumerate() {
        let Some(stmt) = planned_stmt else {
            stmts.push(None);
            continue;
        };
        let effects = lowering.take_effects(statement_index);
        let input = StatementInput {
            form: statement_form(stmt),
            span: stmt.span,
            defs: statement_defs(stmt),
            facts: facts::collect_statement(cx, stmt, lowering.internal_params),
            effects,
        };
        match build(input) {
            Ok(io) => {
                lowering.lowered.push((stmt.span, io.clone()));
                stmts.push(Some(StmtEntry {
                    hir_id: stmt.hir_id,
                    span: stmt.span,
                    io,
                }));
            }
            Err(error) => {
                lowering.violations.push(describe_error(&error));
                stmts.push(None);
            }
        }
    }
    let tail = lower_tail_entry(cx, block, &mut lowering);
    let mut violations = lowering.violations;
    violations.extend(use_before_def_violations(&lowering.lowered));
    BlockIo {
        hir_id: block.hir_id,
        span: block.span,
        stmts,
        tail,
        violations,
    }
}

/// Lowers the block's tail expression, when present.
fn lower_tail_entry<'tcx>(
    cx: &LateContext<'tcx>,
    block: &PlannedBlock<'tcx>,
    lowering: &mut BlockLowering<'_>,
) -> Option<StmtEntry> {
    let expr = block.tail?;
    let effects = lowering.take_effects(block.stmts.len());
    let input = StatementInput {
        form: StmtForm::Expr,
        span: expr.span,
        defs: Vec::new(),
        facts: facts::collect_tail(cx, expr, lowering.internal_params),
        effects,
    };
    match build(input) {
        Ok(io) => {
            lowering.lowered.push((expr.span, io.clone()));
            Some(StmtEntry {
                hir_id: expr.hir_id,
                span: expr.span,
                io,
            })
        }
        Err(error) => {
            lowering.violations.push(describe_error(&error));
            None
        }
    }
}

/// Builds a statement fact from its collected parts.
fn build(input: StatementInput) -> Result<StmtIo<ItemLocalId>, StmtIoError<ItemLocalId>> {
    let mut builder = StmtIoBuilder::new(input.form);
    apply_defs(&mut builder, &input.defs);
    apply_facts(&mut builder, &input.facts);
    apply_effects(&mut builder, input.effects);
    apply_guards(&mut builder, input.span, &input.facts);
    builder.build()
}

/// Records the statement's definitions.
fn apply_defs(builder: &mut StmtIoBuilder<ItemLocalId>, defs: &[ItemLocalId]) {
    for local in defs {
        builder.define(*local);
    }
}

/// Records the statement's internal bindings and reads.
fn apply_facts(builder: &mut StmtIoBuilder<ItemLocalId>, facts: &facts::StatementFacts) {
    for local in &facts.internal {
        builder.bind_internal(*local);
    }
    for local in &facts.uses {
        builder.read(*local);
    }
}

/// Records the statement's kills and in-place modifications.
fn apply_effects(
    builder: &mut StmtIoBuilder<ItemLocalId>,
    effects: Vec<(ItemLocalId, MutationEffect)>,
) {
    for (local, effect) in effects {
        match effect {
            MutationEffect::Kill => builder.kill(local),
            MutationEffect::Modify(kind) => builder.modify(local, kind),
        }
    }
}

/// Records the statement's guards, including the span- and divergence-derived
/// ones.
fn apply_guards(
    builder: &mut StmtIoBuilder<ItemLocalId>,
    span: Span,
    facts: &facts::StatementFacts,
) {
    for guard in facts.guards.iter() {
        builder.guard(guard);
    }
    if let Some(kind) = macro_guard(span) {
        builder.guard(kind);
    }
    if facts.is_diverging {
        builder.guard(GuardKind::Diverging);
    }
}

/// Returns the form of one statement.
fn statement_form(stmt: &hir::Stmt<'_>) -> StmtForm<ItemLocalId> {
    match stmt.kind {
        hir::StmtKind::Let(local) => classify::simple_let_form(
            local.pat,
            local.ty.is_some(),
            local.init.is_some(),
            local.els.is_some(),
        )
        .unwrap_or(StmtForm::PatternLet),
        hir::StmtKind::Item(_) => StmtForm::Item,
        hir::StmtKind::Semi(_) => StmtForm::Semi,
        hir::StmtKind::Expr(_) => StmtForm::Expr,
    }
}

/// Returns the locals one statement's patterns bind.
fn statement_defs(stmt: &hir::Stmt<'_>) -> Vec<ItemLocalId> {
    let mut defs = Vec::new();
    if let hir::StmtKind::Let(local) = stmt.kind {
        local
            .pat
            .each_binding_or_first(&mut |_, hir_id, _, _| defs.push(hir_id.local_id));
    }
    defs
}

/// Describes a builder error for the block's well-formedness line.
fn describe_error(error: &StmtIoError<ItemLocalId>) -> String {
    match error {
        StmtIoError::DefinedAndUsed(_) => String::from("defined-and-used"),
        StmtIoError::DefinedAndInternal(_) => String::from("defined-and-internal"),
        StmtIoError::ExtraDefinition(_) => String::from("extra-definition"),
    }
}

/// Reports statements that read, kill, or modify a later definition.
fn use_before_def_violations(stmts: &[(Span, StmtIo<ItemLocalId>)]) -> Vec<String> {
    let mut violations = Vec::new();
    for (index, (_, earlier)) in stmts.iter().enumerate() {
        let mut produced: BTreeSet<ItemLocalId> =
            earlier.uses().union(earlier.kills()).copied().collect();
        produced.extend(earlier.muts().keys().copied());
        for (later_index, (_, later)) in stmts.iter().enumerate().skip(index + 1) {
            if !produced.is_disjoint(later.defs()) {
                violations.push(format!("use-before-def:{later_index}"));
            }
        }
    }
    violations
}
