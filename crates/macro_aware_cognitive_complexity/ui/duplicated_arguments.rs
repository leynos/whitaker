// edition:2024
//! A macro that duplicates its argument charges the author's code once.
//!
//! `tracing` with its `log` feature expands a call into two copies of every
//! argument, and each copy carries the one source span the author wrote. The
//! configured limit is zero, so every scored function warns, and each comment
//! records the hand-derived score.

pub mod fixture {
    //! Macros that put an authored argument into their expansion twice.

    macro_rules! twice {
        ($value:expr) => {{
            let _first = $value;
            let _second = $value;
        }};
    }

    /// Charge the duplicated `if` once.
    ///
    /// Scores 2: the `if` and its `else`, though they expand twice.
    pub fn duplicated_if(flag: bool) { twice!(if flag { 1 } else { 2 }); }

    /// Score the control for `duplicated_if`.
    ///
    /// Scores 2: the same `if` and `else` written once outside a macro.
    pub fn single_if(flag: bool) { let _value = if flag { 1 } else { 2 }; }

    /// Charge the duplicated match and its guard once.
    ///
    /// Scores 1: the `match`, charged once.
    pub fn duplicated_match_guard(value: Option<u8>) {
        twice!(match value { Some(v) if v > 0 => v, _ => 0 });
    }

    /// Charge the duplicated `for` once.
    ///
    /// Scores 1: the `for`.
    pub fn duplicated_for(values: &[u8]) { twice!(for _value in values {}); }

    macro_rules! guard_in_two_matches {
        ($guard:expr) => {{
            let _first = match 1u8 { n if $guard => n, _ => 0 };
            let _second = match 2u8 { n if $guard => n, _ => 0 };
        }};
    }

    /// Charge an authored guard once when two generated matches copy it.
    ///
    /// Scores 2: the `if` and `else` inside the guard, charged
    /// once although both generated matches carry a copy; the generated
    /// matches themselves are not counted.
    pub fn guard_copied_into_generated_matches(flag: bool, other: bool) {
        guard_in_two_matches!(if flag { other } else { !other });
    }

    /// Charge a duplicated boolean run once.
    ///
    /// Scores 1: the run of `&&`.
    pub fn duplicated_operators(a: bool, b: bool) { twice!(a && b); }

    /// Charge a duplicated `let ... else` once.
    ///
    /// Scores 1: the failure block.
    pub fn duplicated_let_else(value: Option<u8>) {
        twice!({ let Some(_inner) = value else { return } ; });
    }

    /// Charge two different call sites separately.
    ///
    /// Scores 4: two different `if`s and their `else`s, one pair per call.
    /// Only a repeat of the same source span is skipped, not a second call
    /// site.
    pub fn two_call_sites(flag: bool, other: bool) {
        twice!(if flag { 1 } else { 2 });
        twice!(if other { 1 } else { 2 });
    }
}

/// Satisfy the harness with an empty entry point.
fn main() {}
