//! Compiler-bound instantiation of the async-trait family index.
//!
//! The model lives in [`whitaker_common::async_trait_hygiene`], where it is
//! exercised by the ordinary test and property suites. This module supplies
//! the two types that tie it to `rustc`: a key for items of the crate being
//! linted, and the `Span` type for sites.
//!
//! Nothing here traverses HIR. Populating the facts from `TyKind::TraitObject`
//! occurrences, supertrait predicates, impls, and method return shapes belongs
//! to roadmap item 10.1.2. Item spans come from `tcx.def_span`.
//!
//! Ordering is safe because [`DefIndex`] implements `Ord` and is assigned
//! deterministically within one compilation session. `DefId` and `LocalDefId`
//! deliberately do not implement it (rust-lang/rust#90317), which is why keys
//! wrap the index rather than the id.

use rustc_span::{
    Span,
    def_id::{DefId, DefIndex, LocalDefId},
};
use whitaker_common::async_trait_hygiene::{AsyncTraitFamilyFacts, AsyncTraitFamilyIndex};

/// Identifies an item of the crate being linted.
///
/// # Examples
///
/// ```ignore
/// use whitaker_lint_core::async_trait_hygiene::LocalItemKey;
/// use rustc_span::def_id::LocalDefId;
///
/// let id = LocalDefId { local_def_index: rustc_span::def_id::DefIndex::from_usize(7) };
/// let key = LocalItemKey::from_local_def_id(id);
/// assert_eq!(key.local_def_id(), id);
/// # fn main() {}
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalItemKey(DefIndex);

impl LocalItemKey {
    /// Creates a key for an item of the crate being linted.
    #[must_use]
    pub const fn from_local_def_id(id: LocalDefId) -> Self { Self(id.local_def_index) }

    /// Returns the local definition this key names.
    #[must_use]
    pub const fn local_def_id(self) -> LocalDefId {
        LocalDefId {
            local_def_index: self.0,
        }
    }

    /// Returns the definition id, valid within the current compilation session.
    #[must_use]
    pub fn def_id(self) -> DefId { self.local_def_id().to_def_id() }

    /// Returns the raw definition index.
    #[must_use]
    pub const fn def_index(self) -> DefIndex { self.0 }
}

/// The fact set a HIR extractor fills in for the crate being linted.
pub type HirAsyncTraitFamilyFacts = AsyncTraitFamilyFacts<LocalItemKey, Span>;

/// The family index keyed by local items and spanned by `rustc_span::Span`.
pub type HirAsyncTraitFamilyIndex = AsyncTraitFamilyIndex<LocalItemKey, Span>;

#[cfg(test)]
mod tests {
    //! Unit tests for the compiler-bound key and aliases.

    use super::*;

    /// Builds a local definition id from a raw index.
    fn local_id(index: usize) -> LocalDefId {
        LocalDefId {
            local_def_index: DefIndex::from_usize(index),
        }
    }

    #[test]
    fn key_round_trips_the_definition() {
        let id = local_id(7);
        let key = LocalItemKey::from_local_def_id(id);
        assert_eq!(
            key.local_def_id(),
            id,
            "the key must round-trip its local definition"
        );
        assert_eq!(
            key.def_index(),
            id.local_def_index,
            "the key must expose the same index"
        );
        assert_eq!(
            key.def_id(),
            id.to_def_id(),
            "the key must resolve to the same definition id"
        );
    }

    #[test]
    fn keys_order_by_definition_index() {
        let low = LocalItemKey::from_local_def_id(local_id(3));
        let high = LocalItemKey::from_local_def_id(local_id(9));
        assert!(low < high, "keys must order as their definition indices do");
        assert_eq!(low.def_index(), DefIndex::from_usize(3));
    }
}
