//! The `INV-CAPTURE-PRECEDENCE` evidence: a table naming each rule, and a
//! property that injects several faults at once and expects the highest-
//! precedence one.
//!
//! The oracle is the construction, not a second copy of the rules: each case
//! builds a valid intent, breaks exactly one thing (or several, in the
//! property), and states which error must win. A swap of two checks therefore
//! fails a case that has both faults rather than passing both single-fault
//! rows.
//!
//! The fixture intent lives in [`fixtures`], the single-fault table and the
//! concrete precedence checks in [`rules`], and the multi-fault property in
//! [`property`].

mod fixtures;
mod property;
mod rules;
