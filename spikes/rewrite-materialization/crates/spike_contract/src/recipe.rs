//! Recipe identifiers, capture schemas, and the metadata carried into reports.
//!
//! A recipe is the domain concept the RFCs call a rewrite rule: it knows which
//! captures it needs, what syntax each must denote, and how confident its
//! rewrite is. The spike fixes the *shape* of that information here so that
//! 14.1.2 can add fixtures and backends without changing the contract.
//!
//! Recipe kinds serialize as the stable dotted names RFC 0009 §8.3 defines,
//! with an independent integer version. An unrecognized kind is preserved as
//! [`RecipeKind::Unknown`] so an intent from a newer rule stays inspectable;
//! [`crate::capture::prepare_intent`] then rejects it as unsupported.

use serde::{Deserialize, Serialize};

use crate::syntax::ExpectedSyntax;

/// The stable, dotted kind of a recipe.
///
/// It serializes as a bare dotted string, because that is how RFC 0009 §8.3
/// writes a recipe kind and how a manifest records it. The hand-written
/// conversion exists so an unknown kind round-trips as itself rather than
/// being wrapped in a variant tag.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecipeKind {
    /// A local clone whose uses only need a shared borrow.
    CloneOnlyUsedByBorrow,
    /// A private owned parameter that only causes clones at its call sites.
    OwnedParamCausesClone,
    /// A contains-then-get lookup that can be one conditional mutable borrow.
    LookupThenRelookup,
    /// A remove, mutate, and reinsert sequence that can be one mutable borrow.
    RemoveThenReinsert,
    /// A kind this spike does not know, retained so the intent stays readable.
    Unknown(String),
}

impl RecipeKind {
    /// Return the dotted wire spelling, or the unknown kind as given.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::CloneOnlyUsedByBorrow => "ownership.clone_only_used_by_borrow",
            Self::OwnedParamCausesClone => "ownership.owned_param_causes_clone",
            Self::LookupThenRelookup => "borrow.lookup_then_relookup",
            Self::RemoveThenReinsert => "borrow.remove_then_reinsert",
            Self::Unknown(kind) => kind,
        }
    }

    /// Return whether this spike can materialize the kind.
    #[must_use]
    pub const fn is_supported(&self) -> bool { !matches!(self, Self::Unknown(_)) }

    /// Map a dotted wire spelling to its kind, keeping an unknown one intact.
    #[must_use]
    pub fn from_dotted(text: &str) -> Self {
        match text {
            "ownership.clone_only_used_by_borrow" => Self::CloneOnlyUsedByBorrow,
            "ownership.owned_param_causes_clone" => Self::OwnedParamCausesClone,
            "borrow.lookup_then_relookup" => Self::LookupThenRelookup,
            "borrow.remove_then_reinsert" => Self::RemoveThenReinsert,
            other => Self::Unknown(String::from(other)),
        }
    }
}

impl Serialize for RecipeKind {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for RecipeKind {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_dotted(&raw))
    }
}

/// A recipe kind plus its independent integer version.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RecipeId {
    /// The dotted kind.
    pub kind: RecipeKind,
    /// The kind's own version, incremented when its capture contract changes.
    pub version: u16,
}

impl RecipeId {
    /// Construct a recipe identifier.
    #[must_use]
    pub const fn new(kind: RecipeKind, version: u16) -> Self { Self { kind, version } }
}

/// How much confidence the emitting rule has in a proposed rewrite.
///
/// Mirrors RFC 0008 and RFC 0009's `SemanticConfidence`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticConfidence {
    /// The rewrite follows mechanically from the captured shape.
    Mechanical,
    /// The rewrite needs local reasoning the rule performed.
    LocallyReasoned,
    /// A reviewer must confirm the rewrite before it is applied.
    ReviewRequired,
}

/// Which borrow checker must accept the rewritten code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckerRequirement {
    /// Ordinary non-lexical lifetimes (NLL) suffice.
    Nll,
    /// The rewrite needs Polonius (`-Zpolonius=next`).
    PoloniusNext,
}

/// A behavioural dimension the rewrite is allowed to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MayChange {
    /// The order in which expressions with effects are evaluated.
    EvaluationOrder,
    /// Whether or how a panic can occur.
    Panic,
    /// The order in which values are dropped.
    DropOrder,
    /// The iteration order of a map.
    MapOrder,
    /// The number or size of allocations.
    Allocation,
}

/// Whether the rewrite touches a function's signature, and how visible it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureChange {
    /// The signature is unchanged.
    None,
    /// A private function's signature changes.
    Private,
}

/// The recipe-level facts every manifest records and every report repeats.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RecipeMetadata {
    /// How much confidence the emitting rule has.
    pub confidence: SemanticConfidence,
    /// Which borrow checker the rewritten code is expected to need.
    pub checker_requirement: CheckerRequirement,
    /// Behavioural dimensions the rewrite may change.
    pub may_change: Vec<MayChange>,
    /// Whether and how the signature changes.
    pub signature_change: SignatureChange,
}

impl RecipeMetadata {
    /// Construct recipe metadata from its parts.
    #[must_use]
    pub const fn new(
        confidence: SemanticConfidence,
        checker_requirement: CheckerRequirement,
        may_change: Vec<MayChange>,
        signature_change: SignatureChange,
    ) -> Self {
        Self {
            confidence,
            checker_requirement,
            may_change,
            signature_change,
        }
    }

    /// Load a metadata value from a fixture manifest, refusing an unsorted
    /// `may_change` list.
    ///
    /// Ordering is a determinism concern: two manifests that mean the same
    /// thing must produce the same report bytes. Requiring the author to sort
    /// the list is cheaper than sorting it here, because a silently reordered
    /// manifest then no longer matches the fixture it documents.
    ///
    /// # Errors
    ///
    /// Returns [`RecipeMetadataFault::UnsortedMayChange`] when the list is not
    /// strictly ascending.
    pub fn from_parts(
        confidence: SemanticConfidence,
        checker_requirement: CheckerRequirement,
        may_change: Vec<MayChange>,
        signature_change: SignatureChange,
    ) -> Result<Self, RecipeMetadataFault> {
        let is_strictly_ascending = may_change
            .iter()
            .zip(may_change.iter().skip(1))
            .all(|(earlier, later)| earlier < later);
        if !is_strictly_ascending {
            return Err(RecipeMetadataFault::UnsortedMayChange { found: may_change });
        }
        Ok(Self::new(
            confidence,
            checker_requirement,
            may_change,
            signature_change,
        ))
    }
}

/// Why a recipe metadata value could not be accepted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RecipeMetadataFault {
    /// The `may_change` list was not strictly ascending.
    #[error("`may_change` must be sorted and free of duplicates, got {found:?}")]
    UnsortedMayChange {
        /// The offending list.
        found: Vec<MayChange>,
    },
}

/// One capture role a recipe requires.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoleSchema {
    /// The role's name, as the prefix of its capture names.
    pub role: String,
    /// How many captures the role must supply.
    pub count: u16,
    /// The syntax each capture in the role must denote.
    pub expected: ExpectedSyntax,
}

impl RoleSchema {
    /// Construct a role requirement.
    #[must_use]
    pub fn new(role: impl Into<String>, count: u16, expected: ExpectedSyntax) -> Self {
        Self {
            role: role.into(),
            count,
            expected,
        }
    }
}

/// Everything the validator needs to know about one recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipeSchema {
    /// The recipe this schema describes.
    pub id: RecipeId,
    /// The roles it requires, in declaration order.
    pub roles: Vec<RoleSchema>,
    /// Whether a capture may sit at an editable macro call site.
    pub allows_macro_call_site: bool,
}

impl RecipeSchema {
    /// Construct a schema.
    #[must_use]
    pub const fn new(id: RecipeId, roles: Vec<RoleSchema>, allows_macro_call_site: bool) -> Self {
        Self {
            id,
            roles,
            allows_macro_call_site,
        }
    }

    /// Return the role named `role`, if the schema declares it.
    #[must_use]
    pub fn role(&self, role: &str) -> Option<&RoleSchema> {
        self.roles.iter().find(|candidate| candidate.role == role)
    }
}

/// Return the schema for `id`, or `None` when this spike does not know it.
///
/// The schemas are built in rather than loaded, because they encode the
/// capture contract each recipe version defines: changing one is a contract
/// change and must bump that recipe's version. None of the four recipes
/// accepts an editable macro call site, following RFC 0009 §7.3. A recipe
/// whose version this spike does not implement is reported as unsupported,
/// which is what keeps a version bump honest.
#[must_use]
pub fn builtin_schema(id: &RecipeId) -> Option<RecipeSchema> {
    if id.version != 1 {
        return None;
    }
    let schema = match id.kind {
        RecipeKind::CloneOnlyUsedByBorrow => clone_only_used_by_borrow_schema(),
        RecipeKind::OwnedParamCausesClone => owned_param_causes_clone_schema(),
        RecipeKind::LookupThenRelookup => lookup_then_relookup_schema(),
        RecipeKind::RemoveThenReinsert => remove_then_reinsert_schema(),
        RecipeKind::Unknown(_) => return None,
    };
    Some(schema)
}

/// The capture roles `own001-clone-only-borrow` supplies.
fn clone_only_used_by_borrow_schema() -> RecipeSchema {
    RecipeSchema::new(
        RecipeId::new(RecipeKind::CloneOnlyUsedByBorrow, 1),
        vec![
            RoleSchema::new("binding", 1, ExpectedSyntax::LetStatement),
            RoleSchema::new("use", 2, ExpectedSyntax::PathExpression),
            RoleSchema::new("source", 1, ExpectedSyntax::PathExpression),
        ],
        false,
    )
}

/// The capture roles `own002-owned-param` supplies.
fn owned_param_causes_clone_schema() -> RecipeSchema {
    RecipeSchema::new(
        RecipeId::new(RecipeKind::OwnedParamCausesClone, 1),
        vec![
            RoleSchema::new("param_type", 1, ExpectedSyntax::FunctionParameterType),
            RoleSchema::new("clone_arg", 3, ExpectedSyntax::MethodCallExpression),
        ],
        false,
    )
}

/// The capture roles `bor001-conditional-lookup` supplies.
fn lookup_then_relookup_schema() -> RecipeSchema {
    RecipeSchema::new(
        RecipeId::new(RecipeKind::LookupThenRelookup, 1),
        vec![
            RoleSchema::new("region", 1, ExpectedSyntax::TailExpression),
            RoleSchema::new("map", 1, ExpectedSyntax::PathExpression),
            RoleSchema::new("key", 1, ExpectedSyntax::PathExpression),
            RoleSchema::new("default", 1, ExpectedSyntax::Expression),
        ],
        false,
    )
}

/// The capture roles `bor002-remove-reinsert` supplies.
fn remove_then_reinsert_schema() -> RecipeSchema {
    RecipeSchema::new(
        RecipeId::new(RecipeKind::RemoveThenReinsert, 1),
        vec![
            RoleSchema::new("extraction", 1, ExpectedSyntax::LetStatement),
            RoleSchema::new("mutation", 1, ExpectedSyntax::ExpressionStatement),
            RoleSchema::new("reinsertion", 1, ExpectedSyntax::ExpressionStatement),
        ],
        false,
    )
}

#[cfg(test)]
mod tests {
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
            vec![MayChange::Allocation, MayChange::MapOrder],
            SignatureChange::None,
        );
        assert!(
            outcome.is_ok(),
            "a sorted list must be accepted, got {outcome:?}"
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
}
