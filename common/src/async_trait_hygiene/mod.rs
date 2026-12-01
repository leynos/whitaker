//! Compiler-independent analysis of async interface families.
//!
//! A *family* is a dyn-facing trait that returns boxed futures, an optional
//! `Native*` sibling that returns `impl Future + Send`, and a blanket adapter
//! bridging the two, following Axinite ADR 0006. The planned async-trait
//! hygiene lints all query one shared, crate-local [`AsyncTraitFamilyIndex`],
//! so the error-prone reasoning is done once, deterministically, and verified
//! once.
//!
//! This module holds the model only. It reads no compiler state: an extractor
//! supplies plain facts and this module derives everything else. The
//! compiler-bound instantiation lives in
//! `whitaker_lint_core::async_trait_hygiene` behind the `dylint-driver`
//! feature, and the HIR extraction that populates the facts belongs to roadmap
//! item 10.1.2.
//!
//! # Re-use policy
//!
//! Build the index at most once per crate per lint pass, then query it. It is
//! never mutated after construction and never persists beyond the pass. New
//! derived fields belong inside [`AsyncTraitFamilyFacts::build_with`]; new
//! facts need validation and a read-back test.
//!
//! # Invariants
//!
//! Every constructed index satisfies the following, which its accessors may
//! rely on:
//!
//! - RI-0: trait, impl, alias, and method-item keys are pairwise disjoint.
//! - RI-1: every reference resolves — dyn uses, both ends of every supertrait edge, method trait
//!   keys, impl trait keys, and type-parameter bounds name recorded traits, and every local alias
//!   reference names a recorded alias.
//! - RI-2: `dyn_required` is exactly the least set containing every dyn-used trait and closed under
//!   supertrait edges.
//! - RI-3: `impl_counts` has an entry exactly for each trait with at least one impl, and returns
//!   the zero count otherwise.
//! - RI-4: `native_siblings` and its reverse equal the naming-policy specification.
//! - RI-5: `adapter_impls` names exactly the impls of a dyn-facing trait whose self type is a type
//!   parameter bounded by its unique native sibling.
//! - RI-6: every recorded dyn-use set is non-empty.
//! - RI-7: building from any permutation of the same facts yields an equal index, errors included.
//!
//! # Errors
//!
//! [`FamilyIndexError`] reports caller defects only: duplicate keys, a key
//! recorded under two item kinds, and references to unrecorded keys. Every
//! state that compiling Rust can produce is representable and queryable,
//! however poorly designed it is. Consumers must treat an error as a Whitaker
//! defect, log it, emit no diagnostics, and never panic.

mod builder;
pub(crate) mod closure;
pub(crate) mod derive;
mod error;
mod facts;
mod index;
mod policy;
mod shape;

#[cfg(test)]
mod tests;

pub use builder::AsyncTraitFamilyFacts;
pub use derive::{FamilyAnomaly, SiblingMatch};
pub use error::{FactKind, FamilyIndexError};
pub use facts::{
    AsyncMethodShape,
    BoxedFutureAliasInfo,
    ImplCounts,
    ImplInfo,
    MethodDispatch,
    MethodKey,
    TraitInfo,
};
pub use index::AsyncTraitFamilyIndex;
pub use policy::FamilyNamingPolicy;
pub use shape::{AliasRef, LifetimeBound, ReturnShape, SelfTyKind, SendBound};
