//! The driven port phase two implements.
//!
//! Phase one records only cheap scalars per trait item: its kind, name,
//! definition index, line count and provenance. Phase two re-walks exactly the
//! subjects the gate admits, and for each authored method it needs the
//! cognitive complexity and the decomposition profile. The policy core owns
//! the traversal decision; the adapter owns the compiler.
//!
//! The port is per-method so the core keeps the metric aggregation,
//! reportability and the required-method zero-complexity rule. A port that
//! returned whole-subject captures would move those decisions into the
//! adapter, where they cannot be tested without linking rustc.

use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfile,
};

/// Whether a recorded trait item is a method, an associated type or an
/// associated constant.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::ItemKind;
///
/// assert!(
///     ItemKind::RequiredMethod.is_method(),
///     "required methods are methods"
/// );
/// assert!(
///     !ItemKind::AssociatedType.is_method(),
///     "associated types are not methods"
/// );
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemKind {
    /// A method declaration without a default body.
    RequiredMethod,
    /// A method declaration with a default body.
    DefaultMethod,
    /// An associated type declaration.
    AssociatedType,
    /// An associated constant declaration, with or without an initializer.
    AssociatedConst,
}

impl ItemKind {
    /// Return `true` for the two method kinds.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::ItemKind;
    ///
    /// assert!(
    ///     ItemKind::DefaultMethod.is_method(),
    ///     "default methods are methods"
    /// );
    /// assert!(
    ///     !ItemKind::AssociatedConst.is_method(),
    ///     "constants are not methods"
    /// );
    /// ```
    #[must_use]
    pub const fn is_method(self) -> bool {
        matches!(self, Self::RequiredMethod | Self::DefaultMethod)
    }
}

/// What phase one recorded about one trait item.
///
/// `line_count` is the number of physical lines from a provided method's `fn`
/// keyword through its closing brace; it is zero for everything else. It is
/// recorded under ADR 0015 capture rule 2 even though `brain_trait` evaluation
/// does not consume a line threshold, so the phase-one inventory matches the
/// rule's shape.
///
/// `is_generated` is the shared provenance decision, computed once in phase
/// one from the item's identifier and item spans and passed to the default
/// builder in phase two. A generated declaration contributes nothing to the
/// interface size, default complexity or burden.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{ItemKind, PhaseOneItem};
///
/// let item = PhaseOneItem::default_method(7, "render", 12);
/// assert_eq!(item.kind, ItemKind::DefaultMethod, "the kind is recorded");
/// assert_eq!(item.line_count, 12, "the phase-one line count is kept");
/// assert!(!item.is_generated, "an authored item is not generated");
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhaseOneItem {
    /// The item's local definition index, which orders capture.
    pub def_index: u32,
    /// The item's declared name.
    pub name: String,
    /// Which trait-item category it belongs to.
    pub kind: ItemKind,
    /// Whether the compiler generated the declaration.
    pub is_generated: bool,
    /// The physical line count measured in phase one; zero unless provided.
    pub line_count: usize,
}

impl PhaseOneItem {
    /// Build a phase-one item record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{ItemKind, PhaseOneItem};
    ///
    /// let item = PhaseOneItem::new(0, "run", ItemKind::AssociatedType, 0);
    /// assert_eq!(item.def_index, 0, "the record keeps the definition index");
    /// assert_eq!(
    ///     item.kind,
    ///     ItemKind::AssociatedType,
    ///     "the record keeps the kind"
    /// );
    /// ```
    #[must_use]
    pub fn new(def_index: u32, name: impl Into<String>, kind: ItemKind, line_count: usize) -> Self {
        Self {
            def_index,
            name: name.into(),
            kind,
            is_generated: false,
            line_count,
        }
    }

    /// Build a required-method record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{ItemKind, PhaseOneItem};
    ///
    /// let item = PhaseOneItem::required_method(1, "parse");
    /// assert_eq!(
    ///     item.kind,
    ///     ItemKind::RequiredMethod,
    ///     "a required method has no body"
    /// );
    /// assert_eq!(item.line_count, 0, "a bodyless method has no line count");
    /// ```
    #[must_use]
    pub fn required_method(def_index: u32, name: impl Into<String>) -> Self {
        Self::new(def_index, name, ItemKind::RequiredMethod, 0)
    }

    /// Build a provided-method record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::{ItemKind, PhaseOneItem};
    ///
    /// let item = PhaseOneItem::default_method(2, "render", 9);
    /// assert_eq!(
    ///     item.kind,
    ///     ItemKind::DefaultMethod,
    ///     "a default method has a body"
    /// );
    /// assert_eq!(item.line_count, 9, "the provided line count is kept");
    /// ```
    #[must_use]
    pub fn default_method(def_index: u32, name: impl Into<String>, line_count: usize) -> Self {
        Self::new(def_index, name, ItemKind::DefaultMethod, line_count)
    }

    /// Build an associated-type record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::PhaseOneItem;
    ///
    /// let item = PhaseOneItem::associated_type(3, "Output");
    /// assert_eq!(
    ///     item.name, "Output",
    ///     "an associated type is recorded by name"
    /// );
    /// ```
    #[must_use]
    pub fn associated_type(def_index: u32, name: impl Into<String>) -> Self {
        Self::new(def_index, name, ItemKind::AssociatedType, 0)
    }

    /// Build an associated-constant record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::PhaseOneItem;
    ///
    /// let item = PhaseOneItem::associated_const(4, "VERSION");
    /// assert_eq!(
    ///     item.name, "VERSION",
    ///     "an associated const is recorded by name"
    /// );
    /// ```
    #[must_use]
    pub fn associated_const(def_index: u32, name: impl Into<String>) -> Self {
        Self::new(def_index, name, ItemKind::AssociatedConst, 0)
    }

    /// Mark the record as compiler-generated.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::PhaseOneItem;
    ///
    /// let item = PhaseOneItem::default_method(5, "generated", 1).generated();
    /// assert!(item.is_generated, "the provenance marks the item generated");
    /// ```
    #[must_use]
    pub const fn generated(mut self) -> Self {
        self.is_generated = true;
        self
    }
}

/// Everything one method contributes to a trait's deep capture.
///
/// Unlike `brain_type`, the trait lint has no cohesion metric, so the LCOM4
/// `MethodInfo` the shared [`MethodSinks`](whitaker_lint_core::brain_trust::MethodSinks)
/// still builds is not carried here. The shared dispatch type feeds all four
/// sinks; the port carries the two outputs trait metrics and advice consume.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::CapturedMethod;
/// use whitaker_common::decomposition_advice::MethodProfileBuilder;
///
/// let captured = CapturedMethod::new(3, MethodProfileBuilder::new("render").build());
/// assert_eq!(
///     captured.cognitive_complexity, 3,
///     "the capture keeps its complexity"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedMethod {
    /// The Sonar cognitive complexity of the method body; zero when bodyless.
    pub cognitive_complexity: usize,
    /// The decomposition profile: signature, local and domain features.
    pub profile: MethodProfile,
}

impl CapturedMethod {
    /// Build a capture from its two outputs.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_trait::policy::CapturedMethod;
    /// use whitaker_common::decomposition_advice::MethodProfileBuilder;
    ///
    /// let captured = CapturedMethod::new(0, MethodProfileBuilder::new("parse").build());
    /// assert_eq!(
    ///     captured.profile.name(),
    ///     "parse",
    ///     "the capture keeps the method name"
    /// );
    /// ```
    #[must_use]
    pub const fn new(cognitive_complexity: usize, profile: MethodProfile) -> Self {
        Self {
            cognitive_complexity,
            profile,
        }
    }
}

/// The adapter side of phase two: capture one method's deep data.
///
/// The trait is infallible on purpose. An adapter that cannot fetch a method's
/// body returns the declaration-only capture (zero complexity, no accesses)
/// rather than an error, so the method count phase two reports can never
/// diverge from the count phase one recorded (VP-R). The adapter is not called
/// for associated types or constants, nor for generated items, and the core
/// forces a required method's complexity contribution to zero regardless of
/// what the adapter returns.
///
/// # Examples
///
/// ```
/// use brain_trait::policy::{CapturedMethod, DeepCapture, PhaseOneItem};
/// use whitaker_common::{
///     brain_type_metrics::ForeignReferenceSet,
///     decomposition_advice::MethodProfileBuilder,
/// };
///
/// struct Bodyless;
///
/// impl DeepCapture<u32> for Bodyless {
///     fn capture_method(
///         &mut self,
///         _subject: &u32,
///         item: &PhaseOneItem,
///         _foreign: &mut ForeignReferenceSet,
///     ) -> CapturedMethod {
///         CapturedMethod::new(0, MethodProfileBuilder::new(item.name.clone()).build())
///     }
/// }
///
/// let mut capture = Bodyless;
/// let item = PhaseOneItem::required_method(0, "parse");
/// let captured = capture.capture_method(&1, &item, &mut ForeignReferenceSet::new());
/// assert_eq!(
///     captured.cognitive_complexity, 0,
///     "a declaration-only capture charges nothing"
/// );
/// ```
pub trait DeepCapture<H> {
    /// Capture one method of `subject`, recording foreign references into `foreign`.
    fn capture_method(
        &mut self,
        subject: &H,
        item: &PhaseOneItem,
        foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod;
}
