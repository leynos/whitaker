//! Decides whether a dead-code suppression attribute should be reported.
//!
//! The decision combines the three facts the compiler adapter gathers for an
//! attribute: its classified suppression (`suppression`), where it was written
//! relative to the support module (`placement`), and whether a person wrote it
//! (`origin`). Keeping the decision a pure function here lets the finite table
//! be enumerated exhaustively (`RD-1`) without linking rustc.

use super::suppression::DeadCodeSuppression;
use crate::node_origin::NodeOrigin;

/// Where an attribute sits relative to a support module (`DEC-004`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Placement {
    /// On harness-local code that does not govern any support module.
    HarnessLocal,
    /// Written anywhere inside a support module's own file.
    InSupport,
    /// Written on a harness-root node whose subtree contains a support module.
    Dominating,
}

/// A dead-code suppression that should be reported, with its placement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    /// The classified suppression.
    pub suppression: DeadCodeSuppression,
    /// Where the attribute was written relative to the support module.
    pub placement: Placement,
}

/// Reports a finding exactly when a suppression governs a support module and
/// was authored.
///
/// A generated attribute is never reported, because the user cannot edit the
/// site the compiler reports (`DEC-007`). A harness-local placement never
/// governs a support module, so it is not reported (`DEC-004`).
///
/// # Examples
///
/// ```
/// use whitaker_common::{
///     node_origin::NodeOrigin,
///     test_support_dead_code::{
///         decision::{Placement, should_report},
///         suppression::{LintLevel, LintLevelAttribute, dead_code_suppression},
///     },
/// };
///
/// let attribute = LintLevelAttribute::new(LintLevel::Allow, [String::from("dead_code")]);
/// let suppression = dead_code_suppression(&attribute);
/// assert!(
///     should_report(
///         suppression.clone(),
///         Placement::InSupport,
///         NodeOrigin::Authored
///     )
///     .is_some()
/// );
/// assert!(
///     should_report(
///         suppression.clone(),
///         Placement::InSupport,
///         NodeOrigin::Generated
///     )
///     .is_none()
/// );
/// assert!(should_report(suppression, Placement::HarnessLocal, NodeOrigin::Authored).is_none());
/// ```
#[must_use]
pub fn should_report(
    suppression: Option<DeadCodeSuppression>,
    placement: Placement,
    origin: NodeOrigin,
) -> Option<Finding> {
    let classified = suppression?;
    if origin != NodeOrigin::Authored {
        return None;
    }
    match placement {
        Placement::InSupport | Placement::Dominating => Some(Finding {
            suppression: classified,
            placement,
        }),
        Placement::HarnessLocal => None,
    }
}

#[cfg(test)]
#[path = "decision/tests.rs"]
mod tests;
