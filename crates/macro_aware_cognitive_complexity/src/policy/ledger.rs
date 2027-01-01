//! The ledger that charges each authored node once, however often a macro
//! copies it.

use std::collections::HashSet;

use super::{Event, Observed};

/// Remembers which authored charges a walk has already claimed.
///
/// A macro that duplicates its argument puts the same authored node in an
/// expansion more than once, as `tracing` does with its `log` feature. The
/// author wrote the node once, so only its first visit charges. A node is
/// identified by its charge class, the construct it was written as and the byte
/// offsets of its source span. The construct is needed because a `for` loop's
/// two-arm match takes the span of the head expression, which may itself be a
/// `?`, an `if` or a `match`: two authored branches at one position.
/// The syntax context is left out on purpose: each copy of a `for`, `?` or
/// `.await` is lowered under its own context, so the copies would never
/// compare equal, and the class already keeps the several nodes one lowering
/// puts at a position apart. The classes are the branch, the guard and the
/// `return`; a `return` is one class however its owner classifies it, because
/// copies of one `return` can sit in a closure and outside it.
///
/// # Examples
///
/// ```
/// use macro_aware_cognitive_complexity::policy::{
///     ChargeLedger,
///     Claim,
///     Construct,
///     Event,
///     Observed,
///     Site,
/// };
/// use whitaker_common::node_origin::NodeOrigin;
///
/// let branch = Event::new(Observed::Branch, NodeOrigin::Authored);
/// let guard = Event::new(Observed::Guard, NodeOrigin::Authored);
/// let mut ledger = ChargeLedger::default();
/// let head = Site {
///     construct: Construct::QuestionMark,
///     lo: 4,
///     hi: 9,
/// };
/// assert_eq!(ledger.claim_charge(branch, head), Claim::First, "new node");
/// assert_eq!(ledger.claim_charge(branch, head), Claim::Repeat, "a copy");
/// // Another class or construct at the same position is a different node.
/// assert_eq!(
///     ledger.claim_charge(guard, head),
///     Claim::First,
///     "another class"
/// );
/// let for_loop = Site {
///     construct: Construct::ForLoop,
///     ..head
/// };
/// assert_eq!(
///     ledger.claim_charge(branch, for_loop),
///     Claim::First,
///     "the loop shares the head's offsets and is still its own node"
/// );
/// ```
#[derive(Debug, Default)]
pub struct ChargeLedger {
    claimed: HashSet<(ChargeClass, Site)>,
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

/// The answer to a claim on an authored charge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Claim {
    /// The node is new, or never charges, so the walk records it.
    First,
    /// A copy of the node was already claimed, so the walk skips this one.
    Repeat,
}

/// What an authored node was written as, so two nodes at one position differ.
///
/// The copies a macro makes of one node share its construct.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Construct {
    /// An `if`, including the one a `while` lowers to.
    If,
    /// A written `match`.
    Match,
    /// The match a `for` loop lowers to.
    ForLoop,
    /// The match a `?` lowers to.
    QuestionMark,
    /// The match an `.await` lowers to.
    Await,
    /// A guard, a `return`, or a node that never charges.
    Other,
}

/// The kinds of authored node that charge, and so can repeat.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum ChargeClass {
    Branch,
    Guard,
    Return,
}

impl ChargeClass {
    /// Classify an event, or `None` when it never charges.
    const fn of(observed: Observed) -> Option<Self> {
        match observed {
            Observed::Branch => Some(Self::Branch),
            Observed::Guard => Some(Self::Guard),
            Observed::Return | Observed::BlockReturn { .. } => Some(Self::Return),
            Observed::Neutral => None,
        }
    }
}

impl ChargeLedger {
    /// Claim the authored charge of `event` at `site`.
    ///
    /// The first claim for a node answers [`Claim::First`] and every later one
    /// answers [`Claim::Repeat`]. A neutral or generated event never charges,
    /// so it always answers [`Claim::First`] and claims nothing.
    pub fn claim_charge(&mut self, event: Event, site: Site) -> Claim {
        let Some(class) = ChargeClass::of(event.observed) else {
            return Claim::First;
        };
        if event.origin.is_generated() {
            return Claim::First;
        }

        if self.claimed.insert((class, site)) {
            Claim::First
        } else {
            Claim::Repeat
        }
    }
}
