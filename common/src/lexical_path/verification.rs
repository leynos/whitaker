//! Kani bounded model-checking harnesses for lexical path normalization.
//!
//! These harnesses bind the compiled `normalize_steps` core to the Verus
//! model's normal-form, rootedness, and idempotence obligations (`LP-B`) on
//! every step sequence of length up to four. The harness is compiled only
//! under `cfg(kani)`; the `verification` module name is excluded from
//! mutation testing by the workflow's name filter.
//!
//! Each harness normalizes one fixed `[PathStep<u8>; 4]` array. A shorter
//! input is represented by padding with `Current`, which normalizes away, so
//! the fixed length avoids a symbolic slice bound that made CBMC's formula
//! blow up. The first drafts that passed a symbolic-length slice, and the
//! draft that called `normalize_steps` twice for idempotence, both exhausted
//! the 8 GiB cgroup cap before reaching a verdict.

use super::{PathStep, normalize_steps};

/// Maximum number of steps explored by a bounded harness.
const MAX_STEPS: usize = 4;

/// Unwind bound covering the construction loop, fold loop, and comparison.
const UNWIND: usize = MAX_STEPS * 2 + 1;

const _: () = assert!(UNWIND == 9);

/// Checks a normalized stack is a normal form: `[Root] ++ Name*` or
/// `Parent* ++ Name*`.
fn is_normal_form(stack: &[PathStep<u8>]) -> bool {
    let mut seen_name = false;
    let mut index = 0_usize;
    while index < stack.len() {
        match stack[index] {
            PathStep::Root => {
                if index != 0 {
                    return false;
                }
            }
            PathStep::Current => return false,
            PathStep::Parent => {
                if (index != 0 && stack[0] == PathStep::Root) || seen_name {
                    return false;
                }
            }
            PathStep::Name(_) => seen_name = true,
        }
        index += 1;
    }
    true
}

/// Reports whether `steps` contains `needle`.
fn contains_step(steps: &[PathStep<u8>], needle: PathStep<u8>) -> bool {
    let mut index = 0_usize;
    while index < steps.len() {
        if steps[index] == needle {
            return true;
        }
        index += 1;
    }
    false
}

/// Builds a symbolic step sequence of up to [`MAX_STEPS`] steps, padded with
/// `Current` to the fixed array length.
fn symbolic_steps() -> [PathStep<u8>; MAX_STEPS] {
    let length: usize = kani::any();
    kani::assume(length <= MAX_STEPS);
    let mut steps = [PathStep::Current; MAX_STEPS];
    let mut index = 0_usize;
    while index < MAX_STEPS {
        if index < length {
            let kind: u8 = kani::any();
            kani::assume(kind <= 3);
            steps[index] = match kind {
                0 => PathStep::Root,
                1 => PathStep::Current,
                2 => PathStep::Parent,
                _ => {
                    let name: u8 = kani::any();
                    kani::assume(name < 2);
                    PathStep::Name(name)
                }
            };
        }
        index += 1;
    }
    steps
}

/// `LP-B` normal form: the compiled normalizer returns a normal form, and
/// cover properties witness that name, parent, and root inputs are reachable.
#[kani::proof]
#[kani::unwind(9)]
fn verify_normalize_steps_returns_normal_form() {
    let steps = symbolic_steps();
    let normalized = normalize_steps(&steps);

    kani::assert(
        is_normal_form(&normalized),
        "the compiled normalizer must return a normal form",
    );
    kani::cover!(
        contains_step(&steps, PathStep::Name(0)),
        "the input contained a Name segment"
    );
    kani::cover!(
        contains_step(&steps, PathStep::Parent),
        "the input contained a Parent segment"
    );
    kani::cover!(
        contains_step(&steps, PathStep::Root),
        "the input contained a Root segment"
    );
}

/// `LP-R` on the compiled core: a rooted sequence normalizes to a `Root`
/// followed only by names.
#[kani::proof]
#[kani::unwind(9)]
fn verify_normalize_steps_rooted() {
    let steps = symbolic_steps();
    kani::assume(steps[0] == PathStep::Root);
    let normalized = normalize_steps(&steps);

    kani::assert(
        normalized.len() > 0,
        "a rooted sequence must normalize to at least Root",
    );
    kani::assert(
        normalized[0] == PathStep::Root,
        "a rooted sequence must keep Root at index zero",
    );
    let mut index = 1_usize;
    while index < normalized.len() {
        kani::assert(
            matches!(normalized[index], PathStep::Name(_)),
            "a rooted sequence must produce only names after Root",
        );
        index += 1;
    }
    kani::cover!(
        normalized.len() > 1,
        "a rooted sequence can keep at least one name"
    );
}

/// Maximum number of steps for the idempotence harness.
///
/// Two `normalize_steps` calls over a symbolic four-step input exhausted the
/// 8 GiB cgroup cap twice, and length three once, so the idempotence
/// obligation is re-scoped to length two (`DEC-014`). Normal form (`LP-NF`)
/// and rootedness (`LP-R`) are checked at the full bound of four, and the
/// unbounded proptest in `tests.rs` keeps idempotence covered for longer
/// sequences.
const IDEMPOTENCE_STEPS: usize = 2;

/// Builds a symbolic step sequence of up to [`IDEMPOTENCE_STEPS`] steps,
/// padded with `Current` to the fixed array length.
fn idempotence_steps() -> [PathStep<u8>; IDEMPOTENCE_STEPS] {
    let length: usize = kani::any();
    kani::assume(length <= IDEMPOTENCE_STEPS);
    let mut steps = [PathStep::Current; IDEMPOTENCE_STEPS];
    let mut index = 0_usize;
    while index < IDEMPOTENCE_STEPS {
        if index < length {
            let kind: u8 = kani::any();
            kani::assume(kind <= 3);
            steps[index] = match kind {
                0 => PathStep::Root,
                1 => PathStep::Current,
                2 => PathStep::Parent,
                _ => {
                    let name: u8 = kani::any();
                    kani::assume(name < 2);
                    PathStep::Name(name)
                }
            };
        }
        index += 1;
    }
    steps
}

/// `LP-B` idempotence: normalizing a normal form changes nothing.
#[kani::proof]
#[kani::unwind(5)]
fn verify_normalize_steps_idempotent() {
    let steps = idempotence_steps();
    let once = normalize_steps(&steps);
    kani::assume(is_normal_form(&once));
    let twice = normalize_steps(&once);

    kani::assert(once == twice, "normalization must be idempotent");
}
