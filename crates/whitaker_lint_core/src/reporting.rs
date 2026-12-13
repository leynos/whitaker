//! Production reporting for internal suite problems.
//!
//! Dylint loads each lint library with `RTLD_LOCAL`, so the library's `log`
//! and `tracing` facades are inert (ADR 0015). An internal problem that must
//! reach the user therefore travels as a rustc warning, the same route the
//! filesystem lint uses for configuration problems.

use rustc_lint::LintContext;

/// Emit a spanless warning for an internal localization failure.
///
/// The safe localization helpers accept a reporter so each caller chooses the
/// destination. Lint drivers pass this function so a masked or terminal
/// formatting failure reaches the compiler's diagnostic stream, where the
/// driver's own logging cannot carry it.
pub fn report_internal_warning(context: &impl LintContext, message: &str) {
    context.sess().dcx().struct_warn(message.to_owned()).emit();
}
