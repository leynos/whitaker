//! The properties themselves, over the strategies in [`super::generators`].

use std::collections::BTreeMap;

use proptest::prelude::*;
use spike_contract::{ByteRange, TextEdit, WorkspaceRelativePath};
use spike_plan::{
    apply_canonical_plan,
    canonicalize_plan,
    edit_range_set,
    untouched_bytes_preserved,
};

use super::generators::{
    GeneratedEdit,
    apply_end_to_start,
    declared,
    expected_violation,
    is_well_formed,
    path,
    plan_of,
    plan_strategy,
    sources,
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Canonicalization accepts exactly the lists the independent oracle calls
    /// well formed, and reports a violation otherwise.
    #[test]
    fn canonicalization_agrees_with_the_pairwise_oracle((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let outcome = canonicalize_plan(&plan, &declared(), &sources(&body));
        let expected = is_well_formed(&body, &edits.iter().map(GeneratedEdit::to_edit).collect::<Vec<_>>());
        prop_assert_eq!(
            outcome.is_ok(),
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }

    /// Every emission order of an accepted plan canonicalizes identically.
    #[test]
    fn canonicalization_is_independent_of_input_order((body, edits) in plan_strategy()) {
        let mut reversed = edits.clone();
        reversed.reverse();
        let forward = plan_of(&edits);
        let backward = plan_of(&reversed);
        let first = canonicalize_plan(&forward, &declared(), &sources(&body));
        let second = canonicalize_plan(&backward, &declared(), &sources(&body));
        prop_assert_eq!(
            first.is_ok(),
            second.is_ok(),
            "both orders must agree on acceptance for {:?}",
            edits
        );
        if let (Ok(canonical), Ok(again)) = (first, second) {
            prop_assert_eq!(canonical, again, "both orders must produce one canonical plan");
        }
    }

    /// A well-formed plan's forward application equals the end-to-start oracle.
    #[test]
    fn forward_application_equals_end_to_start((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let source_map = sources(&body);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &source_map) else {
            return Ok(());
        };
        let applied = apply_canonical_plan(&canonical, &source_map)
            .expect("a canonical plan must apply");
        let rewritten = applied.get(&path()).cloned().unwrap_or_default();
        let expected = apply_end_to_start(&body, &edits.iter().map(GeneratedEdit::to_edit).collect::<Vec<_>>());
        prop_assert_eq!(
            rewritten,
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }

    /// Applying a well-formed plan preserves every byte outside the ranges.
    #[test]
    fn application_preserves_untouched_bytes((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let source_map = sources(&body);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &source_map) else {
            return Ok(());
        };
        let applied = apply_canonical_plan(&canonical, &source_map)
            .expect("a canonical plan must apply");
        let rewritten = applied.get(&path()).cloned().unwrap_or_default();
        for file in &canonical.files {
            prop_assert_eq!(
                untouched_bytes_preserved(&body, &rewritten, file),
                Ok(()),
                "body {:?}, edits {:?}",
                body,
                edits
            );
        }
    }

    /// The range set is exactly the canonical ranges, in canonical order.
    #[test]
    fn the_range_set_matches_the_canonical_edits((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let Ok(canonical) = canonicalize_plan(&plan, &declared(), &sources(&body)) else {
            return Ok(());
        };
        let ranges: BTreeMap<WorkspaceRelativePath, Vec<ByteRange>> = edit_range_set(&canonical);
        let expected: BTreeMap<WorkspaceRelativePath, Vec<ByteRange>> = canonical
            .files
            .iter()
            .map(|file| (file.path.clone(), file.ranges()))
            .collect();
        prop_assert_eq!(
            ranges,
            expected,
            "the range set must match the canonical edits"
        );
    }
}

/// Check that a violation is the one the oracle predicts, per class.
fn expected_violation(body: &str, edits: &[TextEdit]) -> &'static str {
    let length = body.len();
    let mut sorted = edits.to_vec();
    sorted.sort_by_key(|edit| (edit.range.start, edit.range.end));
    for edit in &sorted {
        if edit.range.start > edit.range.end
            || edit.range.end > length
            || !body.is_char_boundary(edit.range.start)
            || !body.is_char_boundary(edit.range.end)
        {
            return "spike.plan.range.invalid";
        }
        if body.get(edit.range.start..edit.range.end) == Some(edit.replacement.as_str()) {
            return "spike.plan.edit.no_op";
        }
    }
    for (index, first) in sorted.iter().enumerate() {
        for second in sorted.iter().skip(index.saturating_add(1)) {
            if first.range.start == second.range.start {
                return "spike.plan.edit.shared_start";
            }
            if first.range.end > second.range.start {
                return "spike.plan.edit.overlap";
            }
        }
    }
    "spike.plan.edit.unknown"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A refused plan is refused for the reason the oracle predicts, not
    /// merely refused.
    #[test]
    fn a_refused_plan_names_the_oracle_violation((body, edits) in plan_strategy()) {
        let plan = plan_of(&edits);
        let contract_edits: Vec<TextEdit> = edits.iter().map(GeneratedEdit::to_edit).collect();
        let Err(violation) = canonicalize_plan(&plan, &declared(), &sources(&body)) else {
            return Ok(());
        };
        let expected = expected_violation(&body, &contract_edits);
        prop_assert_eq!(
            violation.diagnostic_key(),
            expected,
            "body {:?}, edits {:?}",
            body,
            edits
        );
    }
}
