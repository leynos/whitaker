// edition:2024
//! A `for` loop over `?`, `if`, `match` or `.await` scores its whole body.
//!
//! The loop's desugared two-arm match takes the span of the head expression.
//! When the head is itself a match, both charge at one position, and only the
//! kind of each node tells them from a macro's copies of one node. The
//! configured limit is zero, so every function warns, and each comment records
//! the hand-derived score.

/// Verify a score of 5: the loop and two `if`s one level deep; `?` is free.
pub fn over_question_mark(items: Option<Vec<u8>>) -> Option<()> {
    for item in items? { if item > 1 {} if item > 2 {} }
    Some(())
}

/// Verify a score of 7: the `if` head and its `else`, the loop and two nested `if`s.
pub fn over_if(flag: bool, left: Vec<u8>, right: Vec<u8>) {
    for item in if flag { left } else { right } { if item > 1 {} if item > 2 {} }
}

/// Verify a score of 6: the `match` head, the loop and two nested `if`s.
pub fn over_match(flag: bool, left: Vec<u8>, right: Vec<u8>) {
    for item in match flag { true => left, false => right } { if item > 1 {} if item > 2 {} }
}

/// Verify a score of 5: the loop and two nested `if`s; `.await` is free.
pub async fn over_await(items: impl Future<Output = Vec<u8>>) {
    for item in items.await { if item > 1 {} if item > 2 {} }
}

macro_rules! twice {
    ($value:expr) => {{
        let _first = $value;
        let _second = $value;
    }};
}

/// Verify a score of 5, charging each copied node once: the `if` head and its
/// `else`, the loop and the nested `if` in its body.
pub fn duplicated_loop(flag: bool, values: &[u8]) {
    twice!(for value in if flag { values } else { &[] } { if *value > 1 {} });
}

/// Satisfy the harness with an empty entry point.
fn main() {}
