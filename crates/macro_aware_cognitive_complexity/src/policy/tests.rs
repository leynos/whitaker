//! Tests for the ledger.

use proptest::prelude::*;
use whitaker_common::node_origin::NodeOrigin;

use super::{ChargeLedger, Claim, Construct, Site};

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
