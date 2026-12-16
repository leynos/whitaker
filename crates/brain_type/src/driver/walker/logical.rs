//! Boolean-run charging for the body walker.
//!
//! Each connected `&&`/`||` run charges once per operator change at its own
//! root. A call or other non-boolean expression separates two runs, so the
//! walker charges every run in the expression and then walks the children with
//! charging suppressed, rather than trusting a single root charge. Keeping this
//! here lets the main walker file stay within the module size limit.

use rustc_hir::Expr;
use whitaker_lint_core::{brain_trust::CcEvent, hir::boolean_charges};

use super::MethodVisitor;

impl<'v> MethodVisitor<'_, 'v> {
    /// Charge the boolean run rooted at `expr`, then walk its children.
    ///
    /// The run charges once per operator change here, at its root. Its boolean
    /// nodes are recorded as charged, so the nested nodes that `intravisit`
    /// reaches afterwards charge nothing of their own. A boolean run behind a
    /// call is not one of those nodes, so it still charges when the call's
    /// arguments are visited.
    ///
    /// The charge is attributed as authored: [`boolean_charges`] already omits
    /// generated operators from its count, so the root's own origin must not
    /// suppress the authored operators a generated expression may capture. For
    /// `both!(a && b, c)`, whose macro wraps an authored `&&`, the root is
    /// generated but the inner `&&` still charges.
    pub(super) fn visit_logical_run(&mut self, expr: &'v Expr<'v>) {
        let charges = boolean_charges(expr);
        for _ in 0..charges.charge() {
            self.sinks.on_cc(CcEvent::Fundamental, false);
        }
        for &node in charges.nodes() {
            self.charged_boolean.insert(node);
        }
    }
}
