//! Real attribute and test macros around continued literals.
//!
//! The UI test compiles this as a test harness with the lint set to warn.
//! `rstest`, `fixture` and `tokio::test` rebuild or move the user's function, so its
//! literals are reported. `proptest!` is a bang macro whose matcher receives
//! the body, and its literals are not reported.
#![feature(rustc_private)]

fn main() {}

#[cfg(test)]
// rustfmt would join the continued literals and empty the fixture.
#[rustfmt::skip]
mod tests {
    use proptest::prelude::*;
    use rstest::{fixture, rstest};

    #[fixture]
    fn fixed() -> &'static str {
        "fixture \
         literal"
    }

    #[rstest]
    fn without_cases(fixed: &str) {
        let text = "single \
                    literal";
        assert!(text.len() > fixed.len() / 2);
    }

    #[rstest]
    #[case(1)]
    #[case(2)]
    fn with_cases(#[case] minimum: usize) {
        let text = "cases \
                    literal";
        assert!(text.len() > minimum);
    }

    #[rstest]
    #[tokio::test]
    async fn with_tokio() {
        let text = "tokio \
                    literal";
        assert!(!text.is_empty());
    }

    #[tokio::test]
    async fn with_tokio_alone() {
        let text = "runtime \
                    literal";
        assert!(!text.is_empty());
    }

    proptest! {
        #[test]
        fn inside_proptest(minimum in 0_usize..4) {
            let text = "property \
                        literal";
            prop_assert!(text.len() > minimum);
        }
    }
}
