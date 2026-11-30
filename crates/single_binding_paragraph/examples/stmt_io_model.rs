//! Fixture for the statement I/O adapter.
//!
//! Each interesting statement's snapshot facts are described beside it.
#![feature(rustc_private)]
#![expect(
    dead_code,
    unused_assignments,
    unused_mut,
    unused_variables,
    clippy::let_and_return,
    clippy::missing_const_for_fn,
    clippy::needless_late_init,
    clippy::shadow_reuse,
    clippy::toplevel_ref_arg,
    reason = "the fixture exercises statement and lint shapes, not their use"
)]

fn method_receiver(seed: u32, mut items: Vec<u32>) -> Vec<u32> {
    // The receiver's auto-reference is a method-receiver modification.
    // `seed` is only read; `items` is read and modified, not killed.
    //
    // The snapshot must show, on this line:
    items.push(seed);
    items
}

fn main() {
    let _ = method_receiver(3, Vec::new());
    let _ = chain(3);
    let _ = ascribed(3);
    let _ = reference(3);
    let _ = destructuring((1, 2));
    let _ = shadowing();
    let _ = assignment_shapes(3);
    let _ = closures();
    let _await_future = await_shape();
    let _async_future = async_block_shape();
    let _ = branch_if(0);
    let _ = loops(1);
    let _ = fallible(Some(1));
    let _ = early(1);
    let _ = let_else(Some(1));
    let _ = with_item();
    let _ = expansions(1, 2);
    assertion(1);
    let _ = local_macro(1);
    let _ = nested_block(1);
    let _ = unused_shapes(1);
}

fn chain(seed: u32) -> u32 {
    // A plain chain ending in a sink: `a` and `b` are intermediates.
    let a = seed + 1;
    let b = a * 2;
    let out = b - 3;
    out
}

struct Client(u32);

fn ascribed(seed: u32) -> Client {
    // An ascribed simple let is still a sink candidate.
    let client: Client = Client(seed);
    client
}

fn reference(seed: u32) -> u32 {
    // A `ref` binding is a pattern let, not a simple let.
    let ref r = seed;
    *r
}

fn no_initializer() -> u32 {
    // A simple let with no initializer is not a sink: there is no single
    // expression to extract.
    let later: u32;
    later = 1;
    later
}

fn wildcard_pattern(pair: (u32, u32)) -> u32 {
    // A wildcard pattern is neither a simple let nor a sink candidate.
    let (_, kept) = pair;
    kept
}

fn destructuring(pair: (u32, u32)) -> u32 {
    // A destructuring let defines each binding; an or-pattern defines one.
    let (a, b) = pair;
    let (Ok(x) | Err(x)) = Ok::<u32, u32>(a + b);
    x
}

fn shadowing() -> u32 {
    // The second `x` is a distinct local, rendered with ordinal 1.
    let x = 1_u32;
    let x = x + 1;
    x
}

struct Point {
    x: u32,
    y: u32,
}

const fn compute(seed: u32) -> u32 { seed * 3 }

fn assignment_shapes(seed: u32) -> u32 {
    // `count += 1;` keeps the old value, so it is a compound modification.
    let mut count = 0_u32;
    count += 1;
    // A compound assignment through a projection is still a compound
    // modification, because the operator, not the place's shape, decides.
    let mut point = Point { x: 0, y: 0 };
    point.x += 1;
    // A plain field write keeps the rest of the struct, so it is a projection
    // write.
    point.y = 3;
    // An index write is a projection write through the index's dereference.
    let mut values = [0_u32; 2];
    values[0] = 1;
    // A mutable borrow modifies the borrowed local in place.
    let mut borrowed = 0_u32;
    let reference = &mut borrowed;
    // A `ref mut` binding modifies the binding's initializer in place.
    let mut loaned = 5_u32;
    let ref mut alias = loaned;
    // A whole-value assignment with no projection is a kill, not a read.
    let total;
    total = compute(seed);
    // `amount = amount + 1;` both reads and kills `amount`. The long form is
    // the point: `amount += 1` would be a compound modification instead.
    let mut amount = count;
    #[expect(
        clippy::assign_op_pattern,
        reason = "the read-and-kill shape must stay long-form to exercise the kill classification"
    )]
    {
        amount = amount + 1;
    }
    point.x + point.y + values[0] + *reference + *alias + total + amount
}

fn let_else_form(candidate: Option<u32>) -> u32 {
    // A `let … else` statement defines its value only when the pattern
    // matches, so it is a pattern let, never the sink form.
    let Some(value) = candidate else {
        return 0;
    };
    value
}

fn closures() -> u32 {
    // A closure capturing a local by mutable reference modifies it here too.
    let mut items = Vec::new();
    let mut push = || items.push(1_u32);
    push();
    // A closure writing through a captured `&mut` reference is a modification.
    let mut value = 0_u32;
    let mut reference = &mut value;
    let mut bump = || *reference += 1;
    bump();
    u32::try_from(items.len()).unwrap_or(u32::MAX) + value
}

async fn await_shape() {
    // `.await` records only an await guard, not the desugaring's loop.
    let future = async { 1_u32 };
    let value = future.await;
    assert_eq!(value, 1, "the awaited value should be one");
}

async fn async_block_shape() {
    // An async block that modifies an outer local: the enclosing statement
    // records the capture as a read, and the coroutine body records the
    // in-place modification.
    let mut counter = 0_u32;
    let block = async {
        counter += 1;
        counter
    };
    let result = block.await;
    assert_eq!(result, 1, "the block should increment once");
}

fn branch_if(value: u32) -> u32 {
    // `if`, `match`, and `matches!` all record a branch guard.
    let picked = if value > 10 { value } else { 0 };
    let described = match value {
        0 => "zero",
        _ => "other",
    };
    let is_small = matches!(value, 1..=9);
    if is_small {
        picked
    } else {
        u32::try_from(described.len()).unwrap_or(u32::MAX)
    }
}

fn loops(value: u32) -> u32 {
    // `while` and `for` record a loop guard; a `while`'s desugared
    // condition also records a branch, and their exits stay inside.
    let mut total = 0_u32;
    while total < value {
        total += 1;
    }
    for item in [1_u32, 2] {
        total += item;
    }
    // A contained `break value` and a labelled block's `break` do not escape.
    let mut attempts = 0_u32;
    let stopped = loop {
        attempts += 1;
        if attempts == 1 {
            break 7_u32;
        }
    };
    'outer: {
        break 'outer;
    }
    total + stopped
}

fn fallible(value: Option<u32>) -> Option<u32> {
    // `?` records an escaping exit.
    let inner = value?;
    Some(inner + 1)
}

fn early(value: u32) -> u32 {
    // `return` records an escaping exit.
    if value == 0 {
        return 0;
    }
    value
}

fn let_else(value: Option<u32>) -> u32 {
    // A `let ... else` records the let-else and escaping-exit guards.
    let Some(inner) = value else {
        return 0;
    };
    inner
}

#[expect(dead_code, reason = "a diverging statement must not run")]
fn diverging() {
    // `panic!` records a diverging guard.
    panic!("the fixture must not call this function");
}

fn with_item() -> u32 {
    // A nested item is an item statement, never a paragraph boundary candidate.
    const fn local() -> u32 { 1 }
    local()
}

fn expansions(a: u32, b: u32) -> String {
    // Reads through `vec!` and `format!` expansions are recorded, with no
    // guard and no `super let` statement lines.
    let numbers = vec![a, b];
    let text = format!("{numbers:?}");
    text
}

fn assertion(value: u32) {
    // `assert!` expands to a branch, and the statement is macro-generated.
    assert!(value > 0, "the fixture needs a positive value");
}

macro_rules! local_statement {
    ($value:expr) => {
        let _from_local_macro = $value;
    };
}

fn local_macro(seed: u32) -> u32 {
    // A statement produced by a local macro records a macro guard.
    local_statement!(seed);
    seed
}

fn unused_shapes(seed: u32) -> u32 {
    // An unread local, an unread assignment, and a read but never-mutated
    // binding each keep one expected lint firing.
    let unused_value = seed;
    let mut overwritten = 0_u32;
    overwritten = 1;
    let mut never_mutated = seed;
    assert_eq!(never_mutated, seed, "the binding should keep its value");
    seed
}

fn nested_block(a: u32) -> u32 {
    // A nested block's own binding is invisible to the enclosing statement.
    let y = {
        let t = a;
        t + 1
    };
    y
}

fn nested_block_mutation(seed: u32) -> u32 {
    // An overwrite inside a nested block belongs to the inner statement and to
    // the enclosing `let`, which otherwise looks as though it never wrote
    // `total`.
    let mut total = seed;
    let out = {
        total = seed + 1;
        0_u32
    };
    total + out
}

// The lint is unregistered under plain `cargo check`, so it must be allowed
// rather than expected; the harness registers it, where `expect` would be
// unfulfilled because this milestone's pass emits no diagnostics. `allow` is
// itself denied by the workspace's Clippy policy, hence the scoped expect.
#[expect(
    clippy::allow_attributes,
    reason = "the kill-switch fixture must allow a lint that no build both registers and fires"
)]
#[allow(
    unknown_lints,
    single_binding_paragraph,
    reason = "the lint is unregistered outside the harness and this body proves the kill switch"
)]
fn allow_kill_switch(seed: u32) -> u32 {
    // The allow attribute must keep this body out of the summary entirely, so
    // nothing below is rendered.
    let doubled = seed * 2;
    doubled
}