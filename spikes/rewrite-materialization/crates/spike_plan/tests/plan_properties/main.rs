//! The property evidence for `INV-CANONICAL-ORDER`, `INV-WF-SOUND-COMPLETE`,
//! `INV-APPLY`, and `INV-FRAME`.
//!
//! The oracles here share no code with the implementation. Disjointness is
//! checked pairwise over every pair of edits, not just adjacent ones, so a
//! bug in the adjacent-pair shortcut cannot hide. Application is recomputed
//! end to start with string splicing, which is RFC 0007 §10.2's formulation,
//! not the production forward cursor.
//!
//! The generators and oracles live in [`generators`], the properties in
//! [`properties`], and the fixed-seed concrete checks in [`concrete`].

mod concrete;
mod generators;
mod no_panic;
mod properties;
