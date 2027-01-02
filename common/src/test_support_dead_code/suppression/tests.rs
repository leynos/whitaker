//! Exhaustive tests for the dead-code suppression classifier.
//!
//! The input domain is finite and small, so these tests enumerate it
//! completely instead of sampling: every attribute name list of length 0 to 4
//! over the seven representative names, and every lint level. Sampling would
//! prove less here, because the obligations (`SC-1`, `SC-2`, `SC-3`) are
//! quantified over the whole finite domain.

use rstest::rstest;

use super::{
    DeadCodeCoverage,
    LintLevel,
    LintLevelAttribute,
    SuppressingLevel,
    dead_code_suppression,
};

/// The seven names the enumeration draws from.
///
/// They cover each suppressing spelling, the `warnings` group that v1 leaves
/// out, an unrelated lint, a tool-qualified lint of the same final name, and
/// the `missing_docs` lint that is not a dead-code suppression.
const NAMES: [&str; 7] = [
    "dead_code",
    "unused",
    "unused_tuple_struct_fields",
    "warnings",
    "unused_imports",
    "clippy::dead_code",
    "missing_docs",
];

/// Every lint level the early pass can see.
const LEVELS: [LintLevel; 5] = [
    LintLevel::Allow,
    LintLevel::Expect,
    LintLevel::Warn,
    LintLevel::Deny,
    LintLevel::Forbid,
];

/// Every name list of lengths 0 to 4, in lexicographic order.
///
/// There are 1 + 7 + 49 + 343 + 2401 = 2,801 lists.
fn all_name_lists() -> Vec<Vec<String>> {
    let mut lists = vec![Vec::new()];
    let mut frontier = vec![Vec::new()];
    for _ in 0..4 {
        let mut next = Vec::new();
        for prefix in &frontier {
            for name in NAMES {
                let mut list = prefix.clone();
                list.push(String::from(name));
                next.push(list);
            }
        }
        lists.extend(next.iter().cloned());
        frontier = next;
    }
    lists
}

/// Classify one level and name list through the public attribute type.
fn classify(level: LintLevel, names: &[String]) -> Option<DeadCodeCoverage> {
    let attribute = LintLevelAttribute::new(level, names.iter().cloned());
    dead_code_suppression(&attribute).map(|suppression| suppression.coverage())
}

#[test]
fn the_name_list_domain_has_the_documented_size() {
    assert_eq!(
        all_name_lists().len(),
        2_801,
        "the enumeration must cover every name list of length 0 to 4"
    );
}

/// `SC-1`: classification depends only on the set of names, so permuting or
/// duplicating a list leaves the answer unchanged.
#[test]
fn classification_is_invariant_under_permutation_and_duplication() {
    let lists = all_name_lists();
    for level in LEVELS {
        for list in &lists {
            let expected = classify(level, list);
            let mut reversed = list.clone();
            reversed.reverse();
            assert_eq!(
                classify(level, &reversed),
                expected,
                "reversing {list:?} at {level:?} changed the classification"
            );
            let mut duplicated = list.clone();
            duplicated.extend(list.iter().cloned());
            assert_eq!(
                classify(level, &duplicated),
                expected,
                "duplicating {list:?} at {level:?} changed the classification"
            );
        }
    }
}

/// `SC-2`: raising the lint level never suppresses dead code.
#[test]
fn raising_the_level_never_suppresses() {
    let lists = all_name_lists();
    for level in [LintLevel::Warn, LintLevel::Deny, LintLevel::Forbid] {
        for list in &lists {
            assert_eq!(
                classify(level, list),
                None,
                "{level:?} with {list:?} must not classify as a suppression"
            );
        }
    }
}

/// `SC-3`: adding more names never removes a suppression classification.
#[test]
fn adding_names_is_monotonic() {
    let lists = all_name_lists();
    for level in LEVELS {
        for list in &lists {
            if classify(level, list).is_some() {
                assert_every_extension_keeps_the_classification(level, list);
            }
        }
    }
}

/// Check that appending any single name leaves `list` classified at `level`.
fn assert_every_extension_keeps_the_classification(level: LintLevel, list: &[String]) {
    for extra in NAMES {
        let mut extended = list.to_vec();
        extended.push(String::from(extra));
        assert!(
            classify(level, &extended).is_some(),
            "extending {list:?} at {level:?} with {extra:?} lost the classification"
        );
    }
}

/// Non-vacuity: each `Some(k)` class and `None` occurs in the enumeration.
#[test]
fn every_class_and_none_occur() {
    let lists = all_name_lists();
    let mut seen = Vec::new();
    for level in [LintLevel::Allow, LintLevel::Expect] {
        for list in &lists {
            seen.push(classify(level, list));
        }
    }
    assert!(
        seen.contains(&None),
        "the enumeration must produce a non-suppressing case"
    );
    assert!(
        seen.contains(&Some(DeadCodeCoverage::DeadCode)),
        "the enumeration must produce a dead_code case"
    );
    assert!(
        seen.contains(&Some(DeadCodeCoverage::RenamedAlias)),
        "the enumeration must produce a renamed-alias case"
    );
    assert!(
        seen.contains(&Some(DeadCodeCoverage::UnusedGroup)),
        "the enumeration must produce an unused-group case"
    );
}

/// Representative cases from `DEC-006`, including the ones that must not match.
#[rstest]
#[case(LintLevel::Allow, &["dead_code"], Some(DeadCodeCoverage::DeadCode))]
#[case(LintLevel::Expect, &["dead_code"], Some(DeadCodeCoverage::DeadCode))]
#[case(LintLevel::Allow, &["unused"], Some(DeadCodeCoverage::UnusedGroup))]
#[case(
    LintLevel::Allow,
    &["unused_tuple_struct_fields"],
    Some(DeadCodeCoverage::RenamedAlias)
)]
#[case(LintLevel::Allow, &["warnings"], None)]
#[case(LintLevel::Allow, &["clippy::dead_code"], None)]
#[case(LintLevel::Allow, &["unused_imports"], None)]
#[case(LintLevel::Allow, &["missing_docs"], None)]
#[case(LintLevel::Warn, &["dead_code"], None)]
#[case(LintLevel::Deny, &["dead_code"], None)]
#[case(LintLevel::Forbid, &["dead_code"], None)]
#[case(LintLevel::Allow, &[], None)]
fn representative_cases(
    #[case] level: LintLevel,
    #[case] names: &[&str],
    #[case] expected: Option<DeadCodeCoverage>,
) {
    let owned: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        classify(level, &owned),
        expected,
        "{level:?} with {names:?} should classify as {expected:?}"
    );
}

/// The most specific name wins when an attribute names several.
#[rstest]
#[case(&["unused", "dead_code"], DeadCodeCoverage::DeadCode)]
#[case(&["unused", "unused_tuple_struct_fields"], DeadCodeCoverage::RenamedAlias)]
#[case(
    &["dead_code", "unused_tuple_struct_fields"],
    DeadCodeCoverage::DeadCode
)]
#[case(
    &["unused_tuple_struct_fields", "dead_code"],
    DeadCodeCoverage::DeadCode
)]
#[case(&["unused", "warnings"], DeadCodeCoverage::UnusedGroup)]
fn the_most_specific_name_wins(#[case] names: &[&str], #[case] expected: DeadCodeCoverage) {
    let owned: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        classify(LintLevel::Allow, &owned),
        Some(expected),
        "the most specific of {names:?} should win"
    );
}

/// Empty names never match.
#[test]
fn an_empty_lint_name_never_matches() {
    let attribute = LintLevelAttribute::new(LintLevel::Allow, [String::new()]);
    assert_eq!(
        dead_code_suppression(&attribute),
        None,
        "an empty lint name should never match a suppressing name"
    );
}

/// The suppressing level is reported as written.
#[test]
fn the_suppressing_level_preserves_allow_and_expect() {
    let allow = LintLevelAttribute::new(LintLevel::Allow, [String::from("dead_code")]);
    let expect = LintLevelAttribute::new(LintLevel::Expect, [String::from("dead_code")]);
    assert_eq!(
        dead_code_suppression(&allow).map(|suppression| suppression.level()),
        Some(SuppressingLevel::Allow),
        "allow should be reported as Allow"
    );
    assert_eq!(
        dead_code_suppression(&expect).map(|suppression| suppression.level()),
        Some(SuppressingLevel::Expect),
        "expect should be reported as Expect"
    );
}

/// The level names parse from attribute name spellings.
#[rstest]
#[case("allow", Some(LintLevel::Allow))]
#[case("expect", Some(LintLevel::Expect))]
#[case("warn", Some(LintLevel::Warn))]
#[case("deny", Some(LintLevel::Deny))]
#[case("forbid", Some(LintLevel::Forbid))]
#[case("dead_code", None)]
#[case("", None)]
fn level_names_parse_from_attribute_names(#[case] name: &str, #[case] expected: Option<LintLevel>) {
    assert_eq!(
        LintLevel::from_attribute_name(name),
        expected,
        "{name:?} should parse as {expected:?}"
    );
}
