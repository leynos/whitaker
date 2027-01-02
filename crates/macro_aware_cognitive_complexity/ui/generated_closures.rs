// edition:2024
//! Generated closures and `async` blocks are transparent to the lint.
//!
//! RFC 0010 section 7.5: the author wrote no closure, so the authored
//! contents of a macro-generated closure or `async` block are charged to the
//! enclosing function at its own depth. The configured limit is zero, so every
//! function that scores at all warns, and each comment records the
//! hand-derived score.

pub mod fixture {
    //! Macro shapes that wrap an authored body in a generated closure.

    use std::future::Future;
    use std::pin::Pin;

    macro_rules! wrapped {
        ($body:block) => {
            (|| $body)()
        };
    }

    // 2: the two authored `if`s inside the generated closure.
    pub fn closure_two_branches(flag: bool, other: bool) {
        wrapped!({
            if flag {}
            if other {}
        });
    }

    // 3: the authored `for`, then the authored `if` one level deep.
    pub fn closure_nested(values: &[bool]) {
        wrapped!({
            for value in values {
                if *value {}
            }
        });
    }

    // 1: the authored `if` that follows the closure; the closure itself adds
    // nothing.
    pub fn closure_then_branch(flag: bool) {
        wrapped!({});
        if flag {}
    }

    // 0: the generated closure holds no authored branch.
    pub fn closure_empty() { wrapped!({}); }

    // 2: the authored closure is part of this function, and its `if` is one
    // level deep.
    pub fn authored_closure_nests(flag: bool) {
        let check = |value: bool| if value {};
        check(flag);
    }

    // 2: the generated closure adds no depth; the authored one inside it does.
    pub fn authored_closure_in_generated_closure(flag: bool) {
        wrapped!({
            let check = |value: bool| if value {};
            check(flag);
        });
    }

    // 2: the `async` block written in source nests its `if`.
    pub fn authored_async_block(flag: bool) -> impl Future<Output = ()> {
        async move { if flag {} }
    }

    macro_rules! boxed {
        ($body:block) => {
            Box::pin(async move $body)
        };
    }

    // 2: the two authored `if`s inside the generated `async move` block, which
    // adds no depth.
    pub fn trait_method_shape(flag: bool, other: bool) -> Pin<Box<dyn Future<Output = ()>>> {
        boxed!({
            if flag {}
            if other {}
        })
    }

    // 2: the same body written as a plain `async fn` scores the same.
    pub async fn plain_async_control(flag: bool, other: bool) {
        if flag {}
        if other {}
    }

    macro_rules! instrumented {
        ($body:block) => {
            async move $body.await
        };
    }

    // 2: the two authored `if`s inside the generated block; the `.await` the
    // macro adds is free.
    pub async fn instrument_shape(flag: bool, other: bool) {
        instrumented!({
            if flag {}
            if other {}
        })
    }

    pub struct Guard<F: FnMut()>(F);

    impl<F: FnMut()> Drop for Guard<F> {
        fn drop(&mut self) { (self.0)() }
    }

    macro_rules! defer {
        ($body:block) => {
            let _guard = Guard(|| $body);
        };
    }

    // 2: the two authored `if`s in the deferred closure, the shape of
    // `scopeguard::defer!`.
    pub fn defer_shape(flag: bool, other: bool) {
        defer!({
            if flag {}
            if other {}
        });
    }
}

fn main() {}
