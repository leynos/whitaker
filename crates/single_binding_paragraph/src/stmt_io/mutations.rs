//! Mutation and overwrite facts from rustc's `ExprUseVisitor`.
//!
//! `ExprUseVisitor` already accounts for adjustments, overloaded `IndexMut`,
//! `ref mut` patterns, and closure captures, which a syntactic visitor would
//! have to rediscover. Its events carry a diagnostic expression rather than a
//! statement, so one bounded parent walk attributes each event to the
//! statement of every enclosing listed block.

use std::collections::HashMap;

use log::debug;
use rustc_hir::{self as hir, HirId, ItemLocalId, def_id::LocalDefId};
use rustc_hir_typeck::expr_use_visitor::{Delegate, ExprUseVisitor};
use rustc_lint::LateContext;
use rustc_middle::{
    hir::place::{Place, PlaceBase, PlaceWithHirId},
    mir::FakeReadCause,
    ty,
};
use whitaker_common::paragraph::MutationKind;

/// The lint name used for diagnostic logging.
const LINT_NAME: &str = "single_binding_paragraph";

/// What one mutation event does to a local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MutationEffect {
    /// The whole value is replaced; the statement may also read it.
    Kill,
    /// Part of the value survives, or it is exposed mutably.
    Modify(MutationKind),
}

/// One mutation event attributed to a statement slot.
pub(crate) struct AttributedMutation {
    /// Index of the block in the lowered body.
    pub(crate) block: usize,
    /// Index of the statement in that block.
    pub(crate) statement: usize,
    /// The local the event modifies.
    pub(crate) local: ItemLocalId,
    /// What the event does.
    pub(crate) effect: MutationEffect,
}

/// The statement slots one body's mutation events are attributed to.
pub(crate) struct MutationSlots<'a> {
    /// Maps an attributable HIR id to its statement slot.
    pub(crate) slots: &'a HashMap<HirId, (usize, usize)>,
    /// The body's root expression, where the parent walk stops.
    pub(crate) body_root: HirId,
}

/// The outcome of collecting one body's mutation events.
pub(crate) struct CollectedMutations {
    /// The events that were attributed before the pass finished, or stopped.
    pub(crate) events: Vec<AttributedMutation>,
    /// Whether the pass walked the whole body.
    ///
    /// `ExprUseVisitor` visits as it consumes, so a failure leaves the events
    /// collected so far in place. Callers must not present such a body's
    /// mutation facts as complete: [`super::lower_body`] records a
    /// block-level violation instead of silently reporting an empty set.
    pub(crate) is_complete: bool,
}

/// Collects mutation events for one body and attributes them to statements.
pub(crate) fn collect<'tcx>(
    cx: &LateContext<'tcx>,
    body_def_id: LocalDefId,
    body: &'tcx hir::Body<'tcx>,
    targets: &MutationSlots<'_>,
) -> CollectedMutations {
    let mut delegate = MutationDelegate::new(cx, targets.slots, targets.body_root);
    let is_complete = {
        let visitor = ExprUseVisitor::for_clippy(cx, body_def_id, &mut delegate);
        visitor.consume_body(body).is_ok()
    };
    if !is_complete {
        debug!(
            target: LINT_NAME,
            "mutation pass could not consume a body; mutation facts are incomplete"
        );
    }
    CollectedMutations {
        events: delegate.events,
        is_complete,
    }
}

/// Returns the local a place denotes, when it denotes one.
const fn local_of(place: &Place<'_>) -> Option<ItemLocalId> {
    match place.base {
        PlaceBase::Local(hir_id) => Some(hir_id.local_id),
        PlaceBase::Upvar(upvar) => Some(upvar.var_path.hir_id.local_id),
        PlaceBase::Rvalue | PlaceBase::StaticItem => None,
    }
}

/// Receives `ExprUseVisitor` events and records mutation facts.
struct MutationDelegate<'a, 'tcx> {
    cx: &'a LateContext<'tcx>,
    slots: &'a HashMap<HirId, (usize, usize)>,
    body_root: HirId,
    events: Vec<AttributedMutation>,
}

impl<'a, 'tcx> MutationDelegate<'a, 'tcx> {
    /// Starts a delegate that records into its own event list.
    const fn new(
        cx: &'a LateContext<'tcx>,
        slots: &'a HashMap<HirId, (usize, usize)>,
        body_root: HirId,
    ) -> Self {
        Self {
            cx,
            slots,
            body_root,
            events: Vec::new(),
        }
    }

    /// Classifies a `mutate` event as a kill, a compound assignment, or a
    /// projection write.
    ///
    /// The assignment operator decides the kind: `=` with no projection is a
    /// whole-value kill, while `+=` is a compound assignment whether or not it
    /// targets a projection. Only a write that keeps the value without an
    /// assignment operator is a projection write.
    fn classify_mutation(&self, place: &PlaceWithHirId<'tcx>) -> MutationEffect {
        if matches!(
            self.enclosing_expr_kind(place.hir_id),
            Some(hir::ExprKind::AssignOp(..))
        ) {
            return MutationEffect::Modify(MutationKind::CompoundAssign);
        }
        if place.place.projections.is_empty()
            && matches!(
                self.enclosing_expr_kind(place.hir_id),
                Some(hir::ExprKind::Assign(..))
            )
        {
            return MutationEffect::Kill;
        }
        MutationEffect::Modify(MutationKind::ProjectionWrite)
    }

    /// Returns the kind of the expression whose child is `id`, when it is an
    /// expression.
    fn enclosing_expr_kind(&self, id: HirId) -> Option<hir::ExprKind<'tcx>> {
        match self.cx.tcx.parent_hir_node(id) {
            hir::Node::Expr(expr) => Some(expr.kind),
            _ => None,
        }
    }

    /// Reports whether a mutable borrow is an auto-referenced method receiver.
    ///
    /// A closure capture whose place is a method receiver would otherwise look
    /// identical, so an event raised inside a nested closure or coroutine body
    /// is never a receiver of the enclosing statement.
    fn is_method_receiver(&self, receiver: HirId) -> bool {
        if self.is_inside_closure(receiver) {
            return false;
        }
        let hir::Node::Expr(expr) = self.cx.tcx.parent_hir_node(receiver) else {
            return false;
        };
        match expr.kind {
            hir::ExprKind::MethodCall(_, place, ..) => place.hir_id == receiver,
            _ => false,
        }
    }

    /// Reports whether a node lies inside a closure or coroutine body.
    fn is_inside_closure(&self, start: HirId) -> bool {
        let owner = self.body_root.owner;
        let mut current = start;
        loop {
            if current == self.body_root {
                return false;
            }
            let parent = self.cx.tcx.parent_hir_id(current);
            if parent == current || parent.owner != owner {
                return false;
            }
            if let hir::Node::Expr(expr) = self.cx.tcx.hir_node(parent)
                && matches!(expr.kind, hir::ExprKind::Closure(_))
            {
                return true;
            }
            current = parent;
        }
    }

    /// Attributes an event to every listed statement that contains it.
    ///
    /// A mutation inside a nested user-written block belongs to the inner
    /// statement and to each enclosing one: `let out = { total = seed; 0 };`
    /// overwrites `total` as part of the outer `let` too. The walk continues
    /// from the innermost slot to the body root, so callers see one event per
    /// enclosing paragraph. It stops at the first listed block boundary
    /// because a block that is not listed is lowered on its own, and its
    /// statements are accounted for there.
    fn attribute(&self, start: HirId) -> Vec<(usize, usize)> {
        let owner = self.body_root.owner;
        let mut slots = Vec::new();
        let mut current = start;
        loop {
            if let Some(slot) = self.slots.get(&current) {
                slots.push(*slot);
            }
            if current == self.body_root {
                return slots;
            }
            let parent = self.cx.tcx.parent_hir_id(current);
            if parent == current || parent.owner != owner {
                return slots;
            }
            current = parent;
        }
    }

    /// Records one event against every statement it belongs to.
    ///
    /// A capture is anchored at the expression that creates the capturing
    /// body rather than at the captured local's declaration, which is what
    /// `PlaceBase::Upvar`'s `hir_id` names.
    fn record(
        &mut self,
        place: &PlaceWithHirId<'tcx>,
        diag_expr_id: HirId,
        effect: MutationEffect,
    ) {
        let Some(local) = local_of(&place.place) else {
            return;
        };
        let anchor = if matches!(place.place.base, PlaceBase::Upvar(_)) {
            diag_expr_id
        } else {
            place.hir_id
        };
        let mut slots = self.attribute(anchor);
        // The walk passes through both the statement node and its expression
        // node, and `slot_map` maps both to the same slot, so a slot can arrive
        // twice. Recording it once keeps the event list free of duplicates.
        slots.dedup();
        for (block, statement) in slots {
            self.events.push(AttributedMutation {
                block,
                statement,
                local,
                effect,
            });
        }
    }
}

impl<'tcx> Delegate<'tcx> for MutationDelegate<'_, 'tcx> {
    /// Ignores value consumption; only mutations and borrows are facts.
    fn consume(&mut self, _place: &PlaceWithHirId<'tcx>, _diag_expr_id: HirId) {}

    /// Ignores a cloned use; it neither mutates nor borrows.
    fn use_cloned(&mut self, _place: &PlaceWithHirId<'tcx>, _diag_expr_id: HirId) {}

    /// Records a mutable borrow as a modification.
    fn borrow(
        &mut self,
        place: &PlaceWithHirId<'tcx>,
        diag_expr_id: HirId,
        borrow_kind: ty::BorrowKind,
    ) {
        if !matches!(
            borrow_kind,
            ty::BorrowKind::Mutable | ty::BorrowKind::UniqueImmutable
        ) {
            return;
        }
        let kind = if self.is_method_receiver(diag_expr_id) {
            MutationKind::MethodReceiver
        } else {
            MutationKind::MutBorrow
        };
        self.record(place, diag_expr_id, MutationEffect::Modify(kind));
    }

    /// Ignores a copy; it neither mutates nor borrows.
    fn copy(&mut self, _place: &PlaceWithHirId<'tcx>, _diag_expr_id: HirId) {}

    /// Records an assignment as a kill, compound assignment, or projection write.
    fn mutate(&mut self, assignee_place: &PlaceWithHirId<'tcx>, diag_expr_id: HirId) {
        let effect = self.classify_mutation(assignee_place);
        self.record(assignee_place, diag_expr_id, effect);
    }

    /// Ignores a bind; `let` bindings are not overwrites.
    fn bind(&mut self, _place: &PlaceWithHirId<'tcx>, _diag_expr_id: HirId) {}

    /// Ignores compiler-inserted fake reads.
    fn fake_read(
        &mut self,
        _place: &PlaceWithHirId<'tcx>,
        _cause: FakeReadCause,
        _diag_expr_id: HirId,
    ) {
    }
}
