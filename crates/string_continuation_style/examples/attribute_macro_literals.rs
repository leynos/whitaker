//! Real attribute and test macros around continued literals.
//!
//! The UI test compiles this as a test harness with the lint set to warn.
//! `rstest`, `fixture` and `tokio::test` rebuild or move the user's function, so its
//! literals are reported. `proptest!` is a bang macro whose matcher receives
//! the body, and its literals are not reported.
#![feature(rustc_private)]

/// Do nothing; the fixtures are the test functions below.
fn main() {}

#[cfg(test)]
// rustfmt would join the continued literals and empty the fixture.
#[rustfmt::skip]
mod tests {
    //! Continued literals inside functions that real macros rebuild or move.

    use proptest::prelude::*;
    use rstest::{fixture, rstest};

    /// Supply a continued literal from a fixture.
    #[fixture]
    fn fixed() -> &'static str {
        "fixture \
         literal"
    }

    /// Hold a literal in a test without cases.
    #[rstest]
    fn without_cases(fixed: &str) {
        let text = "single \
                    literal";
        assert!(text.len() > fixed.len() / 2, "the literal is too short");
    }

    /// Hold a literal once across two cases.
    #[rstest]
    #[case(1)]
    #[case(2)]
    fn with_cases(#[case] minimum: usize) {
        let text = "cases \
                    literal";
        assert!(text.len() > minimum, "the literal should exceed {minimum}");
    }

    /// Hold a literal under `rstest` and `tokio::test`.
    #[rstest]
    #[tokio::test]
    async fn with_tokio() {
        let text = "tokio \
                    literal";
        assert!(!text.is_empty(), "the literal should not be empty");
    }

    /// Hold a literal under `tokio::test` alone.
    #[tokio::test]
    async fn with_tokio_alone() {
        let text = "runtime \
                    literal";
        assert!(!text.is_empty(), "the literal should not be empty");
    }

    proptest! {
        /// Keep a literal that `proptest!` receives.
        #[test]
        fn inside_proptest(minimum in 0_usize..4) {
            let text = "property \
                        literal";
            prop_assert!(text.len() > minimum, "the literal should exceed {minimum}");
        }
    }
}
