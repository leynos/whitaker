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
/// writes a recipe kind and how a manifest records it. The handwritten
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

impl SemanticConfidence {
    /// Parse the wire spelling a manifest records, or `None` when unknown.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "mechanical" => Some(Self::Mechanical),
            "locally_reasoned" => Some(Self::LocallyReasoned),
            "review_required" => Some(Self::ReviewRequired),
            _ => None,
        }
    }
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

impl CheckerRequirement {
    /// Parse the wire spelling a manifest records, or `None` when unknown.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "nll" => Some(Self::Nll),
            "polonius-next" => Some(Self::PoloniusNext),
            _ => None,
        }
    }
}

/// A behavioural dimension the rewrite is allowed to change.
///
/// The declaration order is the canonical sort order for `may_change` lists,
/// so a manifest lists `evaluation_order`, then `panic`, `drop_order`,
/// `map_order`, and `allocation` — the order the variants appear.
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

impl MayChange {
    /// Parse the wire spelling a manifest records, or `None` when unknown.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "evaluation_order" => Some(Self::EvaluationOrder),
            "panic" => Some(Self::Panic),
            "drop_order" => Some(Self::DropOrder),
            "map_order" => Some(Self::MapOrder),
            "allocation" => Some(Self::Allocation),
            _ => None,
        }
    }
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

impl SignatureChange {
    /// Parse the wire spelling a manifest records, or `None` when unknown.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "none" => Some(Self::None),
            "private" => Some(Self::Private),
            _ => None,
        }
    }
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

/// One role a builtin schema declares: its name, count, and expected syntax.
type RoleSpec = (&'static str, u16, ExpectedSyntax);

/// The roles `own001-clone-only-borrow` supplies.
const CLONE_ONLY_USED_BY_BORROW_ROLES: &[RoleSpec] = &[
    ("binding", 1, ExpectedSyntax::LetStatement),
    ("use", 2, ExpectedSyntax::PathExpression),
    ("source", 1, ExpectedSyntax::PathExpression),
];

/// The roles `own002-owned-param` supplies.
const OWNED_PARAM_CAUSES_CLONE_ROLES: &[RoleSpec] = &[
    ("param_type", 1, ExpectedSyntax::FunctionParameterType),
    ("clone_arg", 3, ExpectedSyntax::MethodCallExpression),
];

/// The roles `bor001-conditional-lookup` supplies.
const LOOKUP_THEN_RELOOKUP_ROLES: &[RoleSpec] = &[
    ("region", 1, ExpectedSyntax::TailExpression),
    ("map", 1, ExpectedSyntax::PathExpression),
    ("key", 1, ExpectedSyntax::PathExpression),
    ("default", 1, ExpectedSyntax::Expression),
];

/// The roles `bor002-remove-reinsert` supplies.
const REMOVE_THEN_REINSERT_ROLES: &[RoleSpec] = &[
    ("extraction", 1, ExpectedSyntax::LetStatement),
    ("mutation", 1, ExpectedSyntax::ExpressionStatement),
    ("reinsertion", 1, ExpectedSyntax::ExpressionStatement),
];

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
    let roles = match &id.kind {
        RecipeKind::CloneOnlyUsedByBorrow => CLONE_ONLY_USED_BY_BORROW_ROLES,
        RecipeKind::OwnedParamCausesClone => OWNED_PARAM_CAUSES_CLONE_ROLES,
        RecipeKind::LookupThenRelookup => LOOKUP_THEN_RELOOKUP_ROLES,
        RecipeKind::RemoveThenReinsert => REMOVE_THEN_REINSERT_ROLES,
        RecipeKind::Unknown(_) => return None,
    };
    let roles = roles
        .iter()
        .map(|&(role, count, expected)| RoleSchema::new(role, count, expected))
        .collect();
    Some(RecipeSchema::new(id.clone(), roles, false))
}

#[cfg(test)]
#[path = "recipe_tests.rs"]
mod tests;
