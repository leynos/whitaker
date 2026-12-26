//! Unit tests for the `recipe` module.
//!
//! Split out of the module file to keep both within the repository's file-size
//! budget; the tests exercise the same `super::` items as before.

use super::*;

/// One expected recipe: its dotted kind, version, and (role, count,
/// expected syntax) triple for every role.
type Case = (
    &'static str,
    u16,
    &'static [(&'static str, u16, ExpectedSyntax)],
);

#[test]
fn supported_kinds_report_their_dotted_names() {
    let cases = [
        (
            RecipeKind::CloneOnlyUsedByBorrow,
            "ownership.clone_only_used_by_borrow",
        ),
        (
            RecipeKind::OwnedParamCausesClone,
            "ownership.owned_param_causes_clone",
        ),
        (
            RecipeKind::LookupThenRelookup,
            "borrow.lookup_then_relookup",
        ),
        (
            RecipeKind::RemoveThenReinsert,
            "borrow.remove_then_reinsert",
        ),
    ];
    for (kind, expected) in cases {
        assert_eq!(kind.as_str(), expected, "{kind:?} must have a stable name");
        assert!(kind.is_supported(), "{kind:?} is a kind this spike knows");
    }
}

#[test]
fn an_unknown_kind_is_retained_but_unsupported() {
    let kind = RecipeKind::from_dotted("ownership.future_rule");
    assert_eq!(
        kind.as_str(),
        "ownership.future_rule",
        "an unknown kind must keep its spelling"
    );
    assert!(
        !kind.is_supported(),
        "an unknown kind cannot be materialized"
    );
}

#[test]
fn kinds_round_trip_through_their_dotted_names() {
    for kind in [
        RecipeKind::CloneOnlyUsedByBorrow,
        RecipeKind::OwnedParamCausesClone,
        RecipeKind::LookupThenRelookup,
        RecipeKind::RemoveThenReinsert,
        RecipeKind::Unknown(String::from("borrow.future_rule")),
    ] {
        assert_eq!(
            RecipeKind::from_dotted(kind.as_str()),
            kind,
            "{kind:?} must survive a round trip through its wire name"
        );
    }
}

#[test]
fn metadata_refuses_an_unsorted_may_change_list() {
    let outcome = RecipeMetadata::from_parts(
        SemanticConfidence::ReviewRequired,
        CheckerRequirement::Nll,
        vec![MayChange::Allocation, MayChange::MapOrder],
        SignatureChange::None,
    );
    assert_eq!(
        outcome,
        Err(RecipeMetadataFault::UnsortedMayChange {
            found: vec![MayChange::Allocation, MayChange::MapOrder]
        }),
        "an unsorted list must be refused rather than silently sorted"
    );
}

#[test]
fn metadata_refuses_a_duplicate_may_change_entry() {
    let outcome = RecipeMetadata::from_parts(
        SemanticConfidence::Mechanical,
        CheckerRequirement::Nll,
        vec![MayChange::Allocation, MayChange::Allocation],
        SignatureChange::None,
    );
    assert!(
        outcome.is_err(),
        "a duplicate entry must be refused, got {outcome:?}"
    );
}

#[test]
fn metadata_accepts_a_sorted_may_change_list() {
    let outcome = RecipeMetadata::from_parts(
        SemanticConfidence::ReviewRequired,
        CheckerRequirement::PoloniusNext,
        vec![MayChange::MapOrder, MayChange::Allocation],
        SignatureChange::None,
    );
    assert!(
        outcome.is_ok(),
        "a list in declaration order must be accepted, got {outcome:?}"
    );
}

#[test]
fn a_schema_finds_its_roles_by_name() {
    let schema = RecipeSchema::new(
        RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        vec![
            RoleSchema::new("binding", 1, ExpectedSyntax::LetStatement),
            RoleSchema::new("use", 2, ExpectedSyntax::PathExpression),
        ],
        false,
    );
    assert_eq!(
        schema.role("use").map(|role| role.count),
        Some(2),
        "the use role must be found with its count"
    );
    assert!(
        schema.role("region").is_none(),
        "an undeclared role must not resolve"
    );
}

/// The role counts each primary fixture's manifest must supply, and the
/// syntax each role claims. These are the contract 14.1.2's backends are
/// written against, so they are asserted rather than left to the fixture
/// loader to discover.
#[test]
fn the_builtin_schemas_declare_the_primary_fixture_roles() {
    let cases: [Case; 4] = [
        (
            "ownership.clone_only_used_by_borrow",
            1,
            &[
                ("binding", 1, ExpectedSyntax::LetStatement),
                ("use", 2, ExpectedSyntax::PathExpression),
                ("source", 1, ExpectedSyntax::PathExpression),
            ],
        ),
        (
            "ownership.owned_param_causes_clone",
            1,
            &[
                ("param_type", 1, ExpectedSyntax::FunctionParameterType),
                ("clone_arg", 3, ExpectedSyntax::MethodCallExpression),
            ],
        ),
        (
            "borrow.lookup_then_relookup",
            1,
            &[
                ("region", 1, ExpectedSyntax::TailExpression),
                ("map", 1, ExpectedSyntax::PathExpression),
                ("key", 1, ExpectedSyntax::PathExpression),
                ("default", 1, ExpectedSyntax::Expression),
            ],
        ),
        (
            "borrow.remove_then_reinsert",
            1,
            &[
                ("extraction", 1, ExpectedSyntax::LetStatement),
                ("mutation", 1, ExpectedSyntax::ExpressionStatement),
                ("reinsertion", 1, ExpectedSyntax::ExpressionStatement),
            ],
        ),
    ];
    for (dotted, version, roles) in cases {
        let id = RecipeId::new(RecipeKind::from_dotted(dotted), version);
        let schema = builtin_schema(&id).expect("every primary recipe has a schema");
        assert_eq!(schema.id, id, "{dotted} must return its own schema");
        assert!(
            !schema.allows_macro_call_site,
            "{dotted} must not accept a macro call site (RFC 0009 §7.3)"
        );
        assert_eq!(
            schema.roles.len(),
            roles.len(),
            "{dotted} must declare exactly its fixture's roles"
        );
        for (role, count, expected) in roles {
            let declared = schema.role(role).expect("the role must be declared");
            assert_eq!(declared.count, *count, "{dotted} role `{role}` count");
            assert_eq!(
                declared.expected, *expected,
                "{dotted} role `{role}` expected syntax"
            );
        }
    }
}

#[test]
fn an_unknown_kind_or_version_has_no_schema() {
    assert!(
        builtin_schema(&RecipeId::new(
            RecipeKind::Unknown(String::from("borrow.future_rule")),
            1
        ))
        .is_none(),
        "an unknown kind must have no schema"
    );
    assert!(
        builtin_schema(&RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 2)).is_none(),
        "a version this spike does not implement must have no schema"
    );
}
