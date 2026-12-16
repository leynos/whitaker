//! The four sinks one method's capture feeds.
//!
//! ADR 0015 capture rule 4 asks for one dispatch type owning all four builders.
//! [`MethodSinks`] is that dispatch: it owns a cognitive complexity builder, an
//! LCOM4 metadata builder, and a decomposition profile builder, and it writes
//! foreign references into the subject's shared set.
//!
//! The constructor [`MethodSinks::declare`] is the only way in, and it records
//! the signature types before any body event. That makes the declaration the
//! single entry point bodied and bodyless methods share.

use whitaker_common::{
    brain_type_metrics::{CognitiveComplexityBuilder, ForeignReferenceSet},
    decomposition_advice::{MethodProfile, MethodProfileBuilder},
    lcom4::{MethodInfo, MethodInfoBuilder},
};

use super::{CcEvent, MethodDeclaration};

/// Everything one method contributes to its subject's deep capture.
///
/// # Examples
///
/// ```
/// use whitaker_common::brain_type_metrics::ForeignReferenceSet;
/// use whitaker_lint_core::brain_trust::{CapturedMethod, MethodDeclaration, MethodSinks};
///
/// let declaration = MethodDeclaration::new("reset", true, Vec::new());
/// let sinks = MethodSinks::declare(&declaration);
/// let mut foreign = ForeignReferenceSet::new();
/// let captured = sinks.finish(&mut foreign);
///
/// assert_eq!(
///     captured.cognitive_complexity, 0,
///     "a declaration-only capture charges nothing"
/// );
/// assert_eq!(
///     captured.info.name(),
///     "reset",
///     "the capture keeps the declared name"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedMethod {
    /// The method's Sonar cognitive complexity.
    pub cognitive_complexity: usize,
    /// The method's LCOM4 metadata.
    pub info: MethodInfo,
    /// The method's decomposition profile.
    pub profile: MethodProfile,
}

/// The four sinks for one method's capture.
///
/// The foreign reference set is not owned here: it belongs to the subject, so
/// every method of a subject writes into the same set and the foreign reach
/// count is a subject-level measure.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::{CcEvent, MethodDeclaration, MethodSinks};
///
/// let mut sinks = MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new()));
/// sinks.on_cc(CcEvent::StructuralNested, false);
/// assert_eq!(
///     sinks.cognitive_complexity_so_far(),
///     1,
///     "one nested structural event charges one"
/// );
/// ```
#[derive(Clone, Debug)]
pub struct MethodSinks {
    name: String,
    has_body: bool,
    complexity: CognitiveComplexityBuilder,
    info: MethodInfoBuilder,
    profile: MethodProfileBuilder,
}

impl MethodSinks {
    /// Start a capture for `declaration`.
    ///
    /// The signature types are recorded here, before any body event, so a
    /// bodyless method still contributes them. A bodyless method contributes
    /// zero complexity and no accesses, which is what keeps the method count
    /// stable between the phases.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{MethodDeclaration, MethodSinks};
    ///
    /// let declaration = MethodDeclaration::new(
    ///     "load",
    ///     false,
    ///     vec![String::from("PathBuf"), String::from("Store")],
    /// );
    /// let sinks = MethodSinks::declare(&declaration);
    /// let profile = sinks.into_profile();
    /// assert_eq!(
    ///     profile.signature_types().len(),
    ///     2,
    ///     "both signature types are recorded"
    /// );
    /// ```
    #[must_use]
    pub fn declare(declaration: &MethodDeclaration) -> Self {
        let mut profile = MethodProfileBuilder::new(declaration.name.clone());
        for signature_type in &declaration.signature_types {
            profile.record_signature_type(signature_type.clone());
        }
        Self {
            name: declaration.name.clone(),
            has_body: declaration.has_body,
            complexity: CognitiveComplexityBuilder::new(),
            info: MethodInfoBuilder::new(declaration.name.clone()),
            profile,
        }
    }

    /// Return the method's declared name.
    #[must_use]
    pub fn name(&self) -> &str { &self.name }

    /// Return whether the adapter found a body to walk.
    #[must_use]
    pub const fn has_body(&self) -> bool { self.has_body }

    /// Return the complexity accumulated so far.
    #[must_use]
    pub const fn cognitive_complexity_so_far(&self) -> usize { self.complexity.score() }

    /// Apply one complexity event.
    ///
    /// `is_generated` suppresses the charge entirely: a generated node neither
    /// scores nor raises nesting, matching ADR 0013's consumer rule.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{CcEvent, MethodDeclaration, MethodSinks};
    ///
    /// let mut sinks = MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new()));
    /// sinks.on_cc(CcEvent::Structural, false);
    /// sinks.on_cc(CcEvent::Structural, true); // generated — no charge
    /// assert_eq!(
    ///     sinks.cognitive_complexity_so_far(),
    ///     1,
    ///     "a generated event adds no charge"
    /// );
    /// ```
    pub const fn on_cc(&mut self, event: CcEvent, is_generated: bool) {
        if is_generated {
            return;
        }
        // `StructuralNested` and `Hybrid` charge identically here; they stay
        // distinct variants because the classifier reports different source
        // constructs, and a future Sonar revision may separate their weights.
        match event {
            CcEvent::Structural | CcEvent::Hybrid => {
                self.complexity.record_structural_increment(false);
            }
            CcEvent::StructuralNested | CcEvent::StructuralDepth => {
                self.complexity.record_structural_increment(false);
                self.complexity.record_nesting_increment(false);
            }
            CcEvent::Fundamental => self.complexity.record_fundamental_increment(false),
            CcEvent::NestingOnly => {}
        }
    }

    /// Raise the nesting level; the matching [`Self::leave_nesting`] is called
    /// by [`super::NestingScope`]'s destructor.
    pub fn enter_nesting(&mut self, is_generated: bool) {
        self.complexity.push_nesting(is_generated);
    }

    /// Lower the nesting level.
    ///
    /// # Panics
    ///
    /// Panics when the nesting stack is empty, which [`super::NestingScope`]
    /// makes unreachable by construction.
    pub fn leave_nesting(&mut self) { self.complexity.pop_nesting(); }

    /// Record a field access on the subject.
    ///
    /// `is_generated` suppresses the record so derive and macro output cannot
    /// manufacture cohesion components.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{MethodDeclaration, MethodSinks};
    ///
    /// let mut sinks = MethodSinks::declare(&MethodDeclaration::new("read", true, Vec::new()));
    /// sinks.on_field_access("buffer", false);
    /// sinks.on_whole_self_use(false);
    /// let profile = sinks.clone().into_profile();
    /// assert!(
    ///     profile.accessed_fields().contains("buffer"),
    ///     "the field access is recorded in the profile"
    /// );
    /// ```
    pub fn on_field_access(&mut self, name: &str, is_generated: bool) {
        if is_generated {
            return;
        }
        self.info.record_field_access(name, false);
        self.profile.record_accessed_field(name);
    }

    /// Record a whole-`self` use, such as passing, matching on, or
    /// dereferencing the receiver (D-11).
    ///
    /// The synthetic field name makes methods that inspect the whole value
    /// cohere with each other, without pretending they share a real field.
    pub fn on_whole_self_use(&mut self, is_generated: bool) {
        self.on_field_access(SELF_FIELD, is_generated);
    }

    /// Record a direct call to another method of the same subject.
    pub fn on_method_call(&mut self, name: &str, is_generated: bool) {
        if is_generated {
            return;
        }
        self.info.record_method_call(name, false);
    }

    /// Record a reference resolved into another crate.
    ///
    /// `key` is the crate-anchored path of the referenced item and `domain` is
    /// its external domain. The key goes into the subject's shared set, so the
    /// foreign reach count spans every method; the domain goes into this
    /// method's profile, so clustering sees which methods touch the same
    /// external area.
    ///
    /// A local reference records nothing: foreign reach measures coupling
    /// outside the crate, and a method calling its own module's types is not
    /// coupled.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::brain_type_metrics::ForeignReferenceSet;
    /// use whitaker_lint_core::brain_trust::{ForeignReference, MethodDeclaration, MethodSinks};
    ///
    /// let mut sinks = MethodSinks::declare(&MethodDeclaration::new("save", true, Vec::new()));
    /// let mut foreign = ForeignReferenceSet::new();
    /// sinks.on_foreign_reference(
    ///     &ForeignReference::foreign("std::fs::File", "std::fs", false),
    ///     &mut foreign,
    /// );
    /// assert_eq!(
    ///     foreign.count(),
    ///     1,
    ///     "the foreign reference enters the subject's set"
    /// );
    /// assert!(
    ///     sinks.into_profile().external_domains().contains("std::fs"),
    ///     "the profile records the external domain"
    /// );
    /// ```
    pub fn on_foreign_reference(
        &mut self,
        reference: &ForeignReference<'_>,
        foreign: &mut ForeignReferenceSet,
    ) {
        if reference.is_generated || !reference.is_foreign {
            return;
        }
        foreign.record_reference(reference.key, false);
        self.profile.record_external_domain(reference.domain);
    }

    /// Record a local binding's written type.
    pub fn on_local_type(&mut self, name: &str, is_generated: bool) {
        if is_generated {
            return;
        }
        self.profile.record_local_type(name);
    }

    /// Consume the sinks and return the method's profile only.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::{MethodDeclaration, MethodSinks};
    ///
    /// let sinks = MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new()));
    /// assert_eq!(
    ///     sinks.into_profile().name(),
    ///     "run",
    ///     "the profile keeps the declared name"
    /// );
    /// ```
    #[must_use]
    pub fn into_profile(self) -> MethodProfile { self.profile.build() }

    /// Consume the sinks and produce the captured method.
    ///
    /// `foreign` is the subject's set; it is passed so the signature makes the
    /// subject-level ownership explicit at the call site.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::brain_type_metrics::ForeignReferenceSet;
    /// use whitaker_lint_core::brain_trust::{MethodDeclaration, MethodSinks};
    ///
    /// let mut foreign = ForeignReferenceSet::new();
    /// let captured =
    ///     MethodSinks::declare(&MethodDeclaration::new("run", true, Vec::new())).finish(&mut foreign);
    /// assert_eq!(
    ///     captured.info.name(),
    ///     "run",
    ///     "the capture keeps the declared name"
    /// );
    /// ```
    #[must_use]
    pub fn finish(self, foreign: &mut ForeignReferenceSet) -> CapturedMethod {
        let _ = foreign;
        CapturedMethod {
            cognitive_complexity: self.complexity.build(),
            info: self.info.build(),
            profile: self.profile.build(),
        }
    }
}

/// One resolved reference and how to treat it.
///
/// Grouping these keeps [`MethodSinks::on_foreign_reference`] to two
/// parameters, and makes the two independent flags hard to transpose: a
/// generated local path and an authored foreign one differ only in which field
/// is set.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::brain_trust::ForeignReference;
///
/// let reference = ForeignReference::foreign("std::fs::File", "std::fs", false);
/// assert!(reference.is_foreign, "the reference leaves the crate");
/// assert!(
///     !reference.is_generated,
///     "an authored reference is not generated"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ForeignReference<'a> {
    /// The crate-anchored key of the referenced item.
    pub key: &'a str,
    /// The item's external domain, used for clustering.
    pub domain: &'a str,
    /// Whether the reference leaves this crate.
    pub is_foreign: bool,
    /// Whether the reference came from a macro expansion or AST pass.
    pub is_generated: bool,
}

impl<'a> ForeignReference<'a> {
    /// Describe a reference into another crate.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_lint_core::brain_trust::ForeignReference;
    ///
    /// let reference = ForeignReference::foreign("serde::json", "serde::json", false);
    /// assert_eq!(
    ///     reference.domain, "serde::json",
    ///     "the reference keeps its external domain"
    /// );
    /// ```
    #[must_use]
    pub const fn foreign(key: &'a str, domain: &'a str, is_generated: bool) -> Self {
        Self {
            key,
            domain,
            is_foreign: true,
            is_generated,
        }
    }
}

/// The synthetic field a whole-`self` use records.
pub const SELF_FIELD: &str = "self";

#[cfg(test)]
#[path = "sinks/tests.rs"]
mod tests;
