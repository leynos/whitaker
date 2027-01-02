//! Tests for the ledger and the source-text predicates.

use proptest::prelude::*;
use rstest::rstest;
use whitaker_common::node_origin::NodeOrigin;

use super::{ChargeLedger, Claim, Construct, Site, reads_as_async_block, reads_as_closure};

#[rstest]
#[case::block("async {}", true)]
#[case::moved("async move { x }", true)]
#[case::keyword_alone("async", false)]
#[case::braces("{ x }", false)]
#[case::longer_word("asynchronous { x }", false)]
fn async_blocks_are_recognized(#[case] source: &str, #[case] expected: bool) {
    assert_eq!(reads_as_async_block(source), expected, "{source}");
}

#[rstest]
#[case::bare("|x| x", true)]
#[case::moved("move || 1", true)]
#[case::asynchronous("async move |x| x", true)]
#[case::higher_ranked("for<'a> |x: &'a u8| x", true)]
#[case::braces("{ x }", false)]
#[case::longer_word("moved()", false)]
fn closures_are_recognized(#[case] source: &str, #[case] expected: bool) {
    assert_eq!(reads_as_closure(source), expected, "{source}");
}

proptest! {
    /// An authored node is charged once and a generated one is never held.
    #[test]
    fn each_authored_site_is_claimed_once(
        visits in prop::collection::vec((0_u32..4, 0_u32..4, any::<bool>()), 0..40),
    ) {
        let mut ledger = ChargeLedger::default();
        let mut seen = std::collections::HashSet::new();
        for (lo, hi, generated) in visits {
            let site = Site { construct: Construct::If, lo, hi };
            let origin = if generated { NodeOrigin::Generated } else { NodeOrigin::Authored };
            let expected = if generated || seen.insert((lo, hi)) {
                Claim::First
            } else {
                Claim::Repeat
            };
            prop_assert_eq!(ledger.claim(site, origin), expected);
        }
    }
}
