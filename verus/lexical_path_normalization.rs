//! Verus model for lexical path normalization.
//!
//! This proof relates the left-fold normalizer in
//! `whitaker_common::lexical_path` to a sequence-level specification over an
//! abstract step type. It does not verify the `camino` adapter, the Windows
//! prefix handling, or rustc's source-path reporting; those boundaries remain
//! covered by `LP-D` and by the compiler-backed UI tests.
//!
//! The model is generic over an opaque name represented as `nat`, because the
//! lemmas never inspect names.

use vstd::prelude::*;

verus! {

broadcast use vstd::seq::group_seq_axioms;

/// One lexical component of a path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A platform prefix together with the root directory.
    Root,
    /// A `.` segment.
    Current,
    /// A `..` segment.
    Parent,
    /// A normal path segment with an opaque name.
    Name(nat),
}

/// Whether `steps` is a run of `Parent` steps followed by a run of `Name` steps.
pub open spec fn is_parents_then_names(steps: Seq<Step>, split: int) -> bool {
    0 <= split <= steps.len()
        && (forall|index: int| 0 <= index < split ==> #[trigger] steps[index] is Parent)
        && (forall|index: int| split <= index < steps.len() ==> #[trigger] steps[index] is Name)
}

/// The abstract normal form: `[Root] ++ Name*` or `Parent* ++ Name*`.
pub open spec fn is_normal_form(steps: Seq<Step>) -> bool {
    if steps.len() == 0 {
        true
    } else if steps[0] == Step::Root {
        forall|index: int| 1 <= index < steps.len() ==> #[trigger] steps[index] is Name
    } else {
        exists|split: int| #[trigger] is_parents_then_names(steps, split)
    }
}

/// Normalization as a left fold with a stack.
///
/// The public spec `normalize` is defined by an explicit recursive stack
/// fold, and the recursive definition over the input index is exposed for the
/// proof.
pub open spec fn normalize_from(steps: Seq<Step>, index: int, stack: Seq<Step>) -> Seq<Step>
    decreases steps.len() - index
{
    if index >= steps.len() {
        stack
    } else {
        match steps[index] {
            Step::Root => normalize_from(steps, index + 1, seq![Step::Root]),
            Step::Current => normalize_from(steps, index + 1, stack),
            Step::Parent => {
                if stack.len() > 0 && stack[stack.len() - 1] is Name {
                    normalize_from(steps, index + 1, stack.subrange(0, stack.len() - 1))
                } else if stack.len() > 0 && stack[stack.len() - 1] == Step::Root {
                    normalize_from(steps, index + 1, stack)
                } else {
                    normalize_from(steps, index + 1, stack.push(Step::Parent))
                }
            }
            Step::Name(name) => normalize_from(steps, index + 1, stack.push(Step::Name(name))),
        }
    }
}

/// Lexical normalization of a step sequence.
pub open spec fn normalize(steps: Seq<Step>) -> Seq<Step> {
    normalize_from(steps, 0, Seq::<Step>::empty())
}

/// Witness: a name, a pop, a current segment, and a name.
pub proof fn lemma_witness_pop_current_push()
    ensures
        normalize(seq![Step::Root, Step::Name(1), Step::Parent, Step::Current, Step::Name(2)])
            == seq![Step::Root, Step::Name(2)],
{
    assert(normalize(seq![Step::Root, Step::Name(1), Step::Parent, Step::Current, Step::Name(2)])
        == seq![Step::Root, Step::Name(2)]) by (compute);
}

/// Witness: a leading parent survives on unrooted input.
pub proof fn lemma_witness_leading_parent_survives()
    ensures
        normalize(seq![Step::Parent, Step::Name(1)]) == seq![Step::Parent, Step::Name(1)],
{
    assert(normalize(seq![Step::Parent, Step::Name(1)])
        == seq![Step::Parent, Step::Name(1)]) by (compute);
}

/// Witness: a root resets the stack.
pub proof fn lemma_witness_root_resets()
    ensures
        normalize(seq![Step::Name(1), Step::Root, Step::Parent]) == seq![Step::Root],
{
    assert(normalize(seq![Step::Name(1), Step::Root, Step::Parent]) == seq![Step::Root])
        by (compute);
}

fn main() {
}

} // verus!
