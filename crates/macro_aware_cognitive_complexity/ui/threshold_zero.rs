// edition:2024
//! Threshold-zero fixtures for the macro-aware complexity lint.
//!
//! The configured limit is zero, so every function that scores at all warns.
//! Each comment records the hand-derived Sonar score: one for each `if`,
//! `match` and loop plus its nesting depth, one for each `else`, one for each
//! run of `&&` or `||`, and nothing for `?`, `return` or `.await`.

pub mod fixture {
    //! Authored and generated constructs the lint must tell apart.

    // 0, and so silent: there is no baseline point.
    pub fn baseline() {}

    // 1: the authored `if`.
    pub fn authored_if(flag: bool) { if flag {} }

    // 0: the `match` comes from `matches!` and is generated.
    pub fn generated_match(value: Option<u8>) { let _ = matches!(value, Some(_)); }

    // 2: the authored `if` and `else` passed as a macro argument.
    pub fn authored_if_in_assert(flag: bool) { assert!(if flag { true } else { false }); }

    // 2: the authored `if` and `else` passed as a macro argument.
    pub fn authored_if_in_println(flag: bool) { println!("{}", if flag { 1 } else { 2 }); }

    // 0: a guard is free and the `match` around it is generated.
    pub fn authored_guard(value: Option<u8>) { let _ = matches!(value, Some(v) if v > 0); }

    // 1: the authored `&&`; the `if` inside `assert!` is generated.
    pub fn logical_assert(a: bool, b: bool) { assert!(a && b); }

    // 3: the `for`, then the `if` one level deep.
    pub fn source_for(values: &[u8]) { for value in values { if *value > 0 {} } }

    // 1: the `while`.
    pub fn source_while(mut count: u8) { while count > 0 { count -= 1; } }

    // 0: `?` is free.
    pub fn result_try(input: Result<u8, ()>) -> Result<u8, ()> { let value = input?; Ok(value) }

    // 1: the authored `if`; the coroutine wrapper adds no depth.
    pub async fn async_if(flag: bool) { if flag {} }

    // 2: the `if` is one level deep inside the written `async` block.
    pub fn async_block(flag: bool) { let future = async { if flag {} }; let _ = future; }

    // 2: the closure is part of this function, and its `if` is one level deep.
    pub fn with_closure() { let callback = |flag: bool| if flag {}; let _ = callback; }

    macro_rules! call {
        ($f:expr) => {
            $f(true)
        };
    }

    // 2: the same for a closure passed as a macro argument.
    pub fn closure_argument() { call!(|flag: bool| if flag {}); }

    macro_rules! body_if {
        () => {
            if true {}
        };
    }

    // 0: the expanded `if` is generated.
    pub fn generated_body() { body_if!(); }

    macro_rules! identity {
        ($expr:expr) => {
            $expr
        };
    }

    // 1: the authored argument; the macro adds nothing.
    pub fn authored_argument(flag: bool) { identity!(if flag {}); }

    macro_rules! when {
        ($condition:expr, $body:block) => {
            if $condition $body
        };
    }

    // 1: the expanded outer `if` is generated and adds no depth.
    pub fn mixed(flag: bool) { when!(flag, { if flag {} }); }

    macro_rules! wrapped {
        ($body:block) => {
            (|| $body)()
        };
    }

    // 1: a generated closure adds no depth.
    pub fn generated_closure(flag: bool) { wrapped!({ if flag {} }); }

    // 0: a nested `fn` is a unit of its own, and scores 1.
    pub fn outer() {
        fn inner(flag: bool) { if flag {} }
        inner(false);
    }

    // No diagnostic: functions carrying `#[test]` are skipped.
    #[test]
    pub fn test_shaped(flag: bool) { if flag {} }

    pub struct Service;

    impl Service {
        // 1: anchored on the method identifier.
        pub fn method(&self, flag: bool) { if flag {} }
    }

    // 0: `.await` is free.
    pub async fn awaited() { std::future::ready(()).await; }

    macro_rules! in_range {
        ($value:expr) => {
            matches!($value, 1..=9)
        };
    }

    // 2: the `match` and the `&&` in its guard; the guard itself is free.
    pub fn authored_match_generated_guard(value: Option<u8>) -> u8 {
        match value {
            Some(v) if v > 0 && in_range!(v) => v,
            _ => 0,
        }
    }

    // ---- Remaining V4 real-compiler cases --------------------------------

    // 1: the authored `if`.
    pub fn authored_if_wrapping_generated_match(value: Option<u8>, flag: bool) {
        if flag { let _ = matches!(value, Some(_)); }
    }

    // 1: the authored `&&` inside two macros.
    pub fn nested_generated_branches(a: bool, b: bool) { assert!(matches!(a && b, true)); }

    macro_rules! guarded_match_body {
        ($value:expr) => {
            match $value { Some(v) if v > 0 => v, _ => 0 }
        };
    }

    // 0: the `match` and its guard are written in a macro body.
    pub fn generated_guard_ignored(value: Option<u8>) -> u8 { guarded_match_body!(value) }

    pub struct Wrapper(u8);

    // 1: the Sonar mapping charges every written `match`.
    pub fn authored_single_arm_match(value: Wrapper) -> u8 { match value { Wrapper(v) => v } }

    // 1: the authored `match`.
    pub fn authored_two_arm_match(value: Option<u8>) -> u8 {
        match value { Some(v) => v, None => 0 }
    }

    macro_rules! body_for {
        ($values:expr) => {
            for value in $values { let _ = *value; }
        };
    }

    // 0: the `for` is written in a macro body.
    pub fn generated_body_for(values: &[u8]) { body_for!(values) }

    macro_rules! body_while {
        ($count:expr) => {{
            let mut count = $count;
            while count > 0 { count -= 1; }
        }};
    }

    // 0: the `while` is written in a macro body.
    pub fn generated_body_while(count: u8) { body_while!(count) }

    macro_rules! body_try {
        ($input:expr) => {{
            let value = $input?;
            Ok(value)
        }};
    }

    // 0: `?` is free.
    pub fn generated_body_try(input: Result<u8, ()>) -> Result<u8, ()> { body_try!(input) }

    // 0: `?` is free.
    pub fn authored_argument_try(input: Result<u8, ()>) -> Result<u8, ()> {
        identity!(Ok(input?))
    }

    macro_rules! body_await {
        ($future:expr) => {
            $future.await;
        };
    }

    // 0: `.await` is free.
    pub async fn generated_body_await() { body_await!(std::future::ready(())); }

    // 0: `.await` is free.
    pub async fn authored_argument_await(future: impl core::future::Future<Output = u8>) -> u8 {
        identity!(future.await)
    }

    macro_rules! body_async_block {
        () => {
            async { if true {} }
        };
    }

    // 0: the `if` inside is macro-written.
    pub fn generated_body_async_block() {
        let future = body_async_block!();
        let _ = future;
    }

    // 2: the authored `async` block nests its `if`.
    pub fn authored_argument_async_block(flag: bool) {
        let future = identity!(async { if flag {} });
        let _ = future;
    }

    macro_rules! generated_async_item {
        () => {
            async fn generated_async(flag: bool) { if flag {} }
        };
    }

    // No diagnostic: the item identifier comes from a macro body.
    generated_async_item!();

    // 2: two `if`s; a `return` is free.
    pub fn non_result_returns(flag: bool, other: bool) -> u8 {
        if flag { return 1; }
        if other { return 2; }
        3
    }

    // 2: two `if`s; a `return` is free.
    pub fn result_returns(flag: bool, other: bool) -> Result<u8, ()> {
        if flag { return Ok(1); }
        if other { return Ok(2); }
        Ok(3)
    }

    macro_rules! early_return {
        () => {
            return 0;
        };
    }

    // 1: the authored `if`.
    pub fn generated_return(flag: bool) -> u8 {
        if flag { early_return!(); }
        1
    }

    // 3: the `if`, the `match` and the `&&` in the guard.
    pub fn mixed_authored_if_match_guard(value: Option<u8>, flag: bool) -> u8 {
        if flag { return 0; }
        match value {
            Some(v) if v > 0 && in_range!(v) => v,
            _ => 0,
        }
    }

    // 3: the `if`, the `else if` and the `else`, none of them nested.
    pub fn else_chain(a: bool, b: bool) { if a {} else if b {} else {} }

    // 6: the `for`, the `if` one deep (2), the `match` two deep (3).
    pub fn three_deep(values: &[u8]) {
        for value in values { if *value > 0 { match value { 1 => {}, _ => {} } } }
    }

    // 4: the `loop`, the `if` one deep and the labelled `break`.
    pub fn labelled_break(flag: bool) { 'outer: loop { if flag { break 'outer; } } }

    // 3: the `while` and two runs of operators.
    pub fn operator_runs(a: bool, b: bool, c: bool) { while a && b || c { return; } }

    // 3: the outer `if`, and the `if` inside the failure block one level deep.
    // The `let ... else` is free and adds no depth, so that `if` costs 2 and
    // not 3.
    pub fn nested_let_else(value: Option<u8>, flag: bool) {
        if flag { let Some(_v) = value else { if flag { return } return }; }
    }

    // 1: recursion is not charged.
    pub fn recursive(depth: u8) { if depth > 0 { recursive(depth - 1); } }

    // 5: the `if` inside a written `async move` block that is the whole body
    // keeps its depth, and so does the one inside it.
    pub fn whole_body_block(flag: bool) -> impl core::future::Future<Output = ()> {
        async move { if flag { if flag {} } }
    }


    // ---- Written constructs whose span does not open on the keyword ------

    // 2 and 1: rustc widens a parenthesized expression's span to its
    // parentheses, and a comment may follow them.
    pub fn parenthesized_if(flag: bool) { let _ = (if flag { 1 } else { 2 }); }

    pub fn commented_match(value: Option<u8>) {
        let _ = (/* why */ match value { Some(v) => v, None => 0 });
    }

    // 1: an `if let`.
    pub fn if_let(value: Option<u8>) { if let Some(_v) = value {} }

    // 2: the `if` and the one `&&` of the chain.
    pub fn let_chain(value: Option<u8>) { if let Some(v) = value && v > 0 {} }

    // 3: the labelled `for`, then the `if` one level deep. The label and the
    // lowering keep both.
    pub fn labelled_for(values: &[u8]) { 'all: for value in values { if *value > 0 {} } }

    // 3: the labelled `while`, then the `if` one level deep.
    pub fn labelled_while(mut count: u8) {
        'count: while count > 0 { if count > 1 {} count -= 1; }
    }

    // 2: the `?` is free and the `if` and `else` inside its operand count.
    pub fn try_of_an_if(flag: bool) -> Result<(), ()> {
        (if flag { Ok(()) } else { Err(()) })?;
        Ok(())
    }

}

// 1: the empty entry point behaves like any other baseline function.
fn main() {}
