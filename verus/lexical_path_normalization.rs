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

/// The abstract normal form: `[Root] + Name*` or `Parent* + Name*`.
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

/// The stack after consuming `step` from `stack`, matching the fold.
pub open spec fn step_stack(stack: Seq<Step>, step: Step) -> Seq<Step> {
    match step {
        Step::Root => seq![Step::Root],
        Step::Current => stack,
        Step::Parent => {
            if stack.len() > 0 && stack[stack.len() - 1] is Name {
                stack.subrange(0, stack.len() - 1)
            } else if stack.len() > 0 && stack[stack.len() - 1] == Step::Root {
                stack
            } else {
                stack.push(Step::Parent)
            }
        }
        Step::Name(name) => stack.push(Step::Name(name)),
    }
}

/// One step of `normalize_from` is one step of `step_stack`.
pub proof fn lemma_normalize_from_step(steps: Seq<Step>, index: int, stack: Seq<Step>)
    requires
        0 <= index < steps.len(),
    ensures
        normalize_from(steps, index, stack)
            == normalize_from(steps, index + 1, step_stack(stack, steps[index])),
{
}

/// A normal stack stays normal after one step.
pub proof fn lemma_step_stack_normal(stack: Seq<Step>, step: Step)
    requires
        is_normal_form(stack),
    ensures
        is_normal_form(step_stack(stack, step)),
{
    match step {
        Step::Root => {
            assert(is_normal_form(seq![Step::Root]));
        }
        Step::Current => {
        }
        Step::Parent => {
            if stack.len() > 0 && stack[stack.len() - 1] is Name {
                let prefix = stack.subrange(0, stack.len() - 1);
                if stack[0] == Step::Root {
                    assert forall|index: int| 1 <= index < prefix.len()
                        implies #[trigger] prefix[index] is Name by {
                        assert(prefix[index] == stack[index]);
                    }
                } else {
                    let split = choose|split: int| #[trigger] is_parents_then_names(stack, split);
                    assert(is_parents_then_names(prefix, if split > prefix.len() {
                        prefix.len() as int
                    } else {
                        split
                    }));
                }
            } else if stack.len() > 0 && stack[stack.len() - 1] == Step::Root {
                assert(stack == seq![Step::Root]);
            } else {
                if stack.len() == 0 {
                    assert(is_parents_then_names(stack.push(Step::Parent), 1));
                } else {
                    assert(stack[0] != Step::Root);
                    let split = choose|split: int| #[trigger] is_parents_then_names(stack, split);
                    let pushed = stack.push(Step::Parent);
                    let boundary = stack.len() as int;
                    assert(is_parents_then_names(pushed, boundary + 1)) by {
                        assert(pushed.len() == stack.len() + 1);
                        assert forall|index: int| 0 <= index < boundary + 1
                            implies #[trigger] pushed[index] is Parent by {
                            if index < boundary {
                                assert(pushed[index] == stack[index]);
                            }
                        }
                        assert forall|index: int| boundary + 1 <= index < pushed.len()
                            implies #[trigger] pushed[index] is Name by {}
                    };
                }
            }
        }
        Step::Name(name) => {
            let pushed = stack.push(Step::Name(name));
            if stack.len() == 0 {
                assert(is_parents_then_names(pushed, 0));
            } else if stack[0] == Step::Root {
                assert forall|index: int| 1 <= index < pushed.len()
                    implies #[trigger] pushed[index] is Name by {
                        if index < stack.len() {
                            assert(pushed[index] == stack[index]);
                        }
                    }
            } else {
                let split = choose|split: int| #[trigger] is_parents_then_names(stack, split);
                assert(is_parents_then_names(pushed, split)) by {
                    assert forall|index: int| 0 <= index < split
                        implies #[trigger] pushed[index] is Parent by {
                        assert(pushed[index] == stack[index]);
                    }
                    assert forall|index: int| split <= index < pushed.len()
                        implies #[trigger] pushed[index] is Name by {
                        if index < stack.len() {
                            assert(pushed[index] == stack[index]);
                        }
                    }
                }
            }
        }
    }
}

/// The fold preserves normal-formness of the stack.
pub proof fn lemma_normalize_from_normal(steps: Seq<Step>, index: int, stack: Seq<Step>)
    requires
        0 <= index <= steps.len(),
        is_normal_form(stack),
    ensures
        is_normal_form(normalize_from(steps, index, stack)),
    decreases steps.len() - index,
{
    if index >= steps.len() {
    } else {
        lemma_normalize_from_step(steps, index, stack);
        lemma_step_stack_normal(stack, steps[index]);
        lemma_normalize_from_normal(steps, index + 1, step_stack(stack, steps[index]));
    }
}

/// `LP-NF`: every step sequence normalizes to a normal form.
pub proof fn lemma_normalize_normal_form(steps: Seq<Step>)
    ensures
        is_normal_form(normalize(steps)),
{
    assert(is_normal_form(Seq::<Step>::empty()));
    lemma_normalize_from_normal(steps, 0, Seq::<Step>::empty());
}

/// Shape of a normal form: no `Current` can appear in one.
pub proof fn lemma_normal_form_no_current(s: Seq<Step>)
    requires
        is_normal_form(s),
    ensures
        forall|index: int|
            0 <= index < s.len() ==> !(#[trigger] s[index] is Current),
{
    if s.len() == 0 {
    } else if s[0] == Step::Root {
    } else {
        let split = choose|split: int| #[trigger] is_parents_then_names(s, split);
    }
}

/// Shape of a normal form: a `Root` sits only at index 0.
pub proof fn lemma_normal_form_root_only_first(s: Seq<Step>, index: int)
    requires
        is_normal_form(s),
        0 < index < s.len(),
    ensures
        s[index] != Step::Root,
{
    if s[0] == Step::Root {
    } else {
        let split = choose|split: int| #[trigger] is_parents_then_names(s, split);
    }
}

/// Shape of an unrooted normal form: parents form a prefix.
pub proof fn lemma_normal_form_parent_prefix(s: Seq<Step>, from: int, to: int)
    requires
        is_normal_form(s),
        0 <= to <= from < s.len(),
        s[0] != Step::Root,
        s[from] is Parent,
    ensures
        s[to] is Parent,
{
    let split = choose|split: int| #[trigger] is_parents_then_names(s, split);
    assert(from < split) by {
        if from >= split {
            assert(s[from] is Name);
        }
    };
    assert(to < split);
}

/// One step of folding a normal-form sequence from its own prefix rebuilds
/// that prefix.
pub proof fn lemma_step_stack_prefix(s: Seq<Step>, index: int)
    requires
        is_normal_form(s),
        0 <= index < s.len(),
    ensures
        step_stack(s.subrange(0, index), s[index]) == s.subrange(0, index + 1),
{
    let prefix = s.subrange(0, index);
    if index == 0 {
        assert(prefix.len() == 0);
    } else {
        lemma_normal_form_root_only_first(s, index);
        lemma_normal_form_no_current(s);
    }
    if s[0] == Step::Root {
        if index == 0 {
        } else {
            assert(s[index] is Name);
        }
    } else {
        assert(s[0] != Step::Root);
        if s[index] is Name {
            assert(prefix.len() == 0 || !(prefix[prefix.len() - 1] is Root));
        } else if s[index] is Parent {
            if index > 0 {
                lemma_normal_form_parent_prefix(s, index - 1, 0);
                assert(prefix[prefix.len() - 1] is Parent);
            }
        }
    }
}

/// Folding a normal-form sequence from index `index` starting from its own
/// prefix returns the whole sequence.
pub proof fn lemma_normalize_from_prefix(s: Seq<Step>, index: int)
    requires
        is_normal_form(s),
        0 <= index <= s.len(),
    ensures
        normalize_from(s, index, s.subrange(0, index)) == s,
    decreases s.len() - index,
{
    if index == s.len() {
        assert(s.subrange(0, index) =~= s);
    } else {
        lemma_step_stack_prefix(s, index);
        lemma_normalize_from_step(s, index, s.subrange(0, index));
        lemma_normalize_from_prefix(s, index + 1);
        assert(s.subrange(0, index + 1) =~= s.subrange(0, index).push(s[index]));
    }
}

/// A normal form is a fixed point of normalization.
pub proof fn lemma_normalize_normal_form_id(s: Seq<Step>)
    requires
        is_normal_form(s),
    ensures
        normalize(s) == s,
{
    assert(s.subrange(0, 0) =~= Seq::<Step>::empty());
    lemma_normalize_from_prefix(s, 0);
}

/// Normalization is idempotent.
pub proof fn lemma_normalize_idempotent(steps: Seq<Step>)
    ensures
        normalize(normalize(steps)) == normalize(steps),
{
    lemma_normalize_normal_form(steps);
    lemma_normalize_normal_form_id(normalize(steps));
}

/// Folding a sequence from `index` equals folding its suffix from zero.
pub proof fn lemma_normalize_from_suffix(steps: Seq<Step>, index: int, stack: Seq<Step>)
    requires
        0 <= index <= steps.len(),
    ensures
        normalize_from(steps, index, stack)
            == normalize_from(
                steps.subrange(index, steps.len() as int),
                0,
                stack,
            ),
    decreases steps.len() - index,
{
    let suffix = steps.subrange(index, steps.len() as int);
    let next_stack = if index < steps.len() {
        step_stack(stack, steps[index])
    } else {
        stack
    };
    if index == steps.len() {
    } else {
        assert(suffix.len() > 0);
        assert(suffix[0] == steps[index]);
        assert(suffix.subrange(1, suffix.len() as int) =~= steps.subrange(index + 1, steps.len() as int));
        lemma_normalize_from_step(steps, index, stack);
        assert(normalize_from(steps, index, stack)
            == normalize_from(steps, index + 1, next_stack));
        lemma_normalize_from_suffix(steps, index + 1, next_stack);
        assert(normalize_from(steps, index + 1, next_stack)
            == normalize_from(steps.subrange(index + 1, steps.len() as int), 0, next_stack));
        lemma_normalize_from_step(suffix, 0, stack);
        assert(normalize_from(suffix, 0, stack)
            == normalize_from(suffix, 1, next_stack));
        lemma_normalize_from_suffix(suffix, 1, next_stack);
        assert(normalize_from(suffix, 1, next_stack)
            == normalize_from(suffix.subrange(1, suffix.len() as int), 0, next_stack));
    }
}

/// Folding `a + b` from `stack` is folding `b` from the result of folding `a`.
pub proof fn lemma_fold_append(a: Seq<Step>, b: Seq<Step>, stack: Seq<Step>)
    ensures
        normalize_from(a + b, 0, stack)
            == normalize_from(b, 0, normalize_from(a, 0, stack)),
    decreases a.len(),
{
    if a.len() == 0 {
        assert(a + b == b);
    } else {
        let tail = a.subrange(1, a.len() as int);
        assert((a + b).subrange(1, (a + b).len() as int) == tail + b);
        lemma_normalize_from_suffix(a + b, 1, step_stack(stack, a[0]));
        lemma_normalize_from_suffix(a, 1, step_stack(stack, a[0]));
        lemma_normalize_from_suffix(a, 0, stack);
        lemma_fold_append(tail, b, step_stack(stack, a[0]));
    }
}

/// `LP-R`: a rooted path normalizes to `Root` followed only by names.
pub proof fn lemma_normalize_rooted(steps: Seq<Step>)
    requires
        steps.len() > 0,
        steps[0] == Step::Root,
    ensures
        normalize(steps).len() > 0,
        normalize(steps)[0] == Step::Root,
        forall|index: int|
            1 <= index < normalize(steps).len() ==> #[trigger] normalize(steps)[index] is Name,
{
    assert(normalize(steps) == normalize_from(steps, 1, seq![Step::Root]));
    lemma_fold_rooted(steps, 1, seq![Step::Root]);
}

/// A stack that is a normal form rooted at `Root` stays so through the fold.
pub proof fn lemma_fold_rooted(steps: Seq<Step>, index: int, stack: Seq<Step>)
    requires
        0 <= index <= steps.len(),
        is_normal_form(stack),
        stack.len() > 0,
        stack[0] == Step::Root,
    ensures
        normalize_from(steps, index, stack).len() > 0,
        normalize_from(steps, index, stack)[0] == Step::Root,
        forall|other: int|
            1 <= other < normalize_from(steps, index, stack).len()
                ==> #[trigger] normalize_from(steps, index, stack)[other] is Name,
    decreases steps.len() - index,
{
    if index >= steps.len() {
    } else {
        lemma_normalize_from_step(steps, index, stack);
        lemma_step_stack_rooted(stack, steps[index]);
        lemma_fold_rooted(steps, index + 1, step_stack(stack, steps[index]));
    }
}

/// A stack that is a normal form rooted at `Root` stays rooted at `Root`
/// through one step.
pub proof fn lemma_step_stack_rooted(stack: Seq<Step>, step: Step)
    requires
        is_normal_form(stack),
        stack.len() > 0,
        stack[0] == Step::Root,
    ensures
        step_stack(stack, step).len() > 0,
        step_stack(stack, step)[0] == Step::Root,
        forall|other: int|
            1 <= other < step_stack(stack, step).len()
                ==> #[trigger] step_stack(stack, step)[other] is Name,
{
    lemma_step_stack_normal(stack, step);
    if step is Current {
        assert(step_stack(stack, step) == stack);
    } else if step is Parent {
        if stack.len() > 0 && stack[stack.len() - 1] is Name {
            assert(step_stack(stack, step) == stack.subrange(0, stack.len() - 1));
            assert(stack.len() > 1);
        } else if stack.len() > 0 && stack[stack.len() - 1] == Step::Root {
            assert(stack == seq![Step::Root]);
        } else {
            assert(false);
        }
    } else if step is Root {
        assert(step_stack(stack, step) == seq![Step::Root]);
    } else {
        let extended = stack.push(step);
        assert(step_stack(stack, step) == extended);
        assert(extended.len() == stack.len() + 1);
    }
}

/// `LP-C`: normalization is compositional.
pub proof fn lemma_normalize_composition(p: Seq<Step>, q: Seq<Step>)
    ensures
        normalize(normalize(p) + q) == normalize(p + q),
{
    lemma_fold_append(normalize(p), q, Seq::<Step>::empty());
    lemma_fold_append(p, q, Seq::<Step>::empty());
    lemma_normalize_idempotent(p);
}

/// Folding a single `Current` segment leaves the stack alone.
pub proof fn lemma_fold_current_identity(stack: Seq<Step>)
    ensures
        normalize_from(seq![Step::Current], 0, stack) == stack,
{
    let single = seq![Step::Current];
    assert(normalize_from(single, 0, stack) == normalize_from(single, 1, stack));
}

/// Inserting a `Current` segment anywhere does not change the normal form.
pub proof fn lemma_normalize_ignores_current(
    p: Seq<Step>,
    q: Seq<Step>,
)
    ensures
        normalize(p + seq![Step::Current] + q) == normalize(p + q),
{
    assert((p + seq![Step::Current]) + q =~= p + (seq![Step::Current] + q));
    lemma_fold_append(p, seq![Step::Current] + q, Seq::<Step>::empty());
    lemma_normalize_composition(p, seq![Step::Current] + q);
    lemma_fold_append(p, q, Seq::<Step>::empty());
    lemma_fold_append(seq![Step::Current], q, normalize(p));
    lemma_fold_current_identity(normalize(p));
}

/// Folding a `Name` followed by `Parent` leaves the stack alone.
pub proof fn lemma_fold_name_parent_identity(stack: Seq<Step>, name: nat)
    ensures
        normalize_from(seq![Step::Name(name), Step::Parent], 0, stack) == stack,
{
    let pair = seq![Step::Name(name), Step::Parent];
    assert(normalize_from(pair, 0, stack)
        == normalize_from(pair, 1, stack.push(Step::Name(name))));
    assert(normalize_from(pair, 1, stack.push(Step::Name(name)))
        == normalize_from(
            pair,
            2,
            stack.push(Step::Name(name)).subrange(0, stack.len() as int),
        ));
    assert(stack.push(Step::Name(name)).subrange(0, stack.len() as int) == stack);
}

/// Inserting `Name(x)` followed by `Parent` anywhere does not change the
/// normal form.
pub proof fn lemma_normalize_ignores_name_parent(
    p: Seq<Step>,
    q: Seq<Step>,
    name: nat,
)
    ensures
        normalize(p + seq![Step::Name(name), Step::Parent] + q) == normalize(p + q),
{
    let pair = seq![Step::Name(name), Step::Parent];
    assert((p + pair) + q =~= p + (pair + q));
    lemma_fold_append(p, pair + q, Seq::<Step>::empty());
    lemma_normalize_composition(p, pair + q);
    lemma_fold_append(p, q, Seq::<Step>::empty());
    lemma_fold_append(pair, q, normalize(p));
    lemma_fold_name_parent_identity(normalize(p), name);
}

/// Witness: the `LP-C` instance from the plan.
pub proof fn lemma_witness_composition()
    ensures
        normalize(
            normalize(seq![Step::Parent, Step::Parent, Step::Name(0), Step::Parent])
                + seq![Step::Name(1)],
        ) == normalize(
            seq![Step::Parent, Step::Parent, Step::Name(0), Step::Parent, Step::Name(1)],
        ),
{
    let prefix = seq![Step::Parent, Step::Parent, Step::Name(0), Step::Parent];
    let tail = seq![Step::Name(1)];
    assert(prefix + tail =~= seq![
        Step::Parent,
        Step::Parent,
        Step::Name(0),
        Step::Parent,
        Step::Name(1),
    ]);
    lemma_normalize_composition(prefix, tail);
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
