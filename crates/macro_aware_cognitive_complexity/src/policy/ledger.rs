//! The ledger that charges each authored node once, however often a macro
//! copies it.

use std::collections::HashSet;

use whitaker_common::node_origin::NodeOrigin;

/// Remembers which authored nodes a walk has already charged.
///
/// A macro that duplicates its argument puts the same authored node in an
/// expansion more than once, as `tracing` does with its `log` feature. The
/// author wrote the node once, so only its first visit charges. A node is
/// identified by the construct it was written as and the byte offsets of its
/// source span. The syntax context is left out on purpose: each copy of a
/// `for` is lowered under its own context, so the copies would never compare
/// equal.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::{
///     ChargeLedger,
///     Claim,
///     Construct,
///     NodeOrigin,
///     Site,
/// };
///
/// let mut ledger = ChargeLedger::default();
/// let head = Site {
///     construct: Construct::If,
///     lo: 4,
///     hi: 9,
/// };
/// assert_eq!(ledger.claim(head, NodeOrigin::Authored), Claim::First);
/// assert_eq!(ledger.claim(head, NodeOrigin::Authored), Claim::Repeat);
/// let a_loop = Site {
///     construct: Construct::Loop,
///     ..head
/// };
/// assert_eq!(ledger.claim(a_loop, NodeOrigin::Authored), Claim::First);
/// ```
#[derive(Debug, Default)]
pub struct ChargeLedger {
    claimed: HashSet<Site>,
}

/// Where an authored node sits and what it was written as.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Site {
    /// What the node was written as.
    pub construct: Construct,
    /// The byte offset where its source span starts.
    pub lo: u32,
    /// The byte offset where its source span ends.
    pub hi: u32,
}

/// The answer to a claim on an authored node.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Claim {
    /// The node is new, or generated, so the walk takes it.
    First,
    /// A copy of the node was already claimed, so the walk skips this one.
    Repeat,
}

/// What a charging node was written as, so two nodes at one position differ.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Construct {
    /// An `if`.
    If,
    /// A `match`.
    Match,
    /// A `for`, `while` or `loop`.
    Loop,
    /// A connected `&&`/`||` run.
    Boolean,
    /// A labelled `break` or `continue`.
    Jump,
    /// The failure block of a `let ... else`.
    LetElse,
}

impl ChargeLedger {
    /// Claim the node at `site`.
    ///
    /// The first claim for an authored node answers [`Claim::First`] and every
    /// later one [`Claim::Repeat`]. A generated node never charges, so it always
    /// answers [`Claim::First`] and claims nothing.
    pub fn claim(&mut self, site: Site, origin: NodeOrigin) -> Claim {
        if origin.is_generated() || self.claimed.insert(site) {
            Claim::First
        } else {
            Claim::Repeat
        }
    }
}
