//! The driven port phase two implements.
//!
//! Phase one records only cheap scalars per method. Phase two re-walks exactly
//! the subjects the gate admits, and for each method it needs the cognitive
//! complexity, the LCOM4 metadata and the decomposition profile. The policy
//! core owns the traversal decision; the adapter owns the compiler.
//!
//! The port is per-method so the core keeps LCOM4 and reportability. A port
//! that returned whole-subject captures would move both decisions into the
//! adapter, where they cannot be tested without linking rustc.

use whitaker_common::{
    brain_type_metrics::ForeignReferenceSet,
    decomposition_advice::MethodProfile,
    lcom4::MethodInfo,
};

/// What phase one recorded about one method.
///
/// `line_count` is measured in phase one and reused in phase two so the gate's
/// input and the evaluation's cannot drift (D-3). Carrying it also means the
/// adapter never measures a span twice.
///
/// # Examples
///
/// ```
/// use brain_type::policy::PhaseOneMethod;
///
/// let method = PhaseOneMethod::new(7, "parse_all", 96, true);
/// assert_eq!(method.def_index, 7, "the record keeps the definition index");
/// assert_eq!(
///     method.line_count, 96,
///     "the record keeps the phase-one line count"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhaseOneMethod {
    /// The method's local definition index, which orders capture.
    pub def_index: u32,
    /// The method's declared name.
    pub name: String,
    /// The physical line count measured in phase one.
    pub line_count: usize,
    /// Whether the method takes a `self`-like receiver.
    pub has_self_receiver: bool,
}

impl PhaseOneMethod {
    /// Build a phase-one method record.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::PhaseOneMethod;
    ///
    /// let method = PhaseOneMethod::new(0, "reset", 3, false);
    /// assert!(
    ///     !method.has_self_receiver,
    ///     "a record built without a receiver reports none"
    /// );
    /// ```
    #[must_use]
    pub fn new(
        def_index: u32,
        name: impl Into<String>,
        line_count: usize,
        has_self_receiver: bool,
    ) -> Self {
        Self {
            def_index,
            name: name.into(),
            line_count,
            has_self_receiver,
        }
    }
}

/// Everything one method contributes to a subject's deep capture.
///
/// # Examples
///
/// ```
/// use brain_type::policy::CapturedMethod;
/// use whitaker_common::{decomposition_advice::MethodProfileBuilder, lcom4::MethodInfo};
///
/// let captured = CapturedMethod::new(
///     3,
///     MethodInfo::new(
///         "reset",
///         std::collections::BTreeSet::new(),
///         std::collections::BTreeSet::new(),
///     ),
///     MethodProfileBuilder::new("reset").build(),
/// );
/// assert_eq!(
///     captured.cognitive_complexity, 3,
///     "the capture keeps its complexity"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedMethod {
    /// The Sonar cognitive complexity of the method body.
    pub cognitive_complexity: usize,
    /// The LCOM4 metadata: field accesses and direct calls.
    pub info: MethodInfo,
    /// The decomposition profile: signature, local and domain features.
    pub profile: MethodProfile,
}

impl CapturedMethod {
    /// Build a capture from its three sinks.
    ///
    /// # Examples
    ///
    /// ```
    /// use brain_type::policy::CapturedMethod;
    /// use whitaker_common::{decomposition_advice::MethodProfileBuilder, lcom4::MethodInfo};
    ///
    /// let captured = CapturedMethod::new(
    ///     0,
    ///     MethodInfo::new(
    ///         "read",
    ///         std::collections::BTreeSet::new(),
    ///         std::collections::BTreeSet::new(),
    ///     ),
    ///     MethodProfileBuilder::new("read").build(),
    /// );
    /// assert_eq!(
    ///     captured.info.name(),
    ///     "read",
    ///     "the capture keeps the method name"
    /// );
    /// ```
    #[must_use]
    pub const fn new(
        cognitive_complexity: usize,
        info: MethodInfo,
        profile: MethodProfile,
    ) -> Self {
        Self {
            cognitive_complexity,
            info,
            profile,
        }
    }
}

/// The adapter side of phase two: capture one method's deep data.
///
/// The trait is infallible on purpose. An adapter that cannot fetch a method's
/// body returns the declaration-only capture (zero complexity, no accesses)
/// rather than an error, so the method count phase two reports can never
/// diverge from the count phase one recorded (VP-R).
///
/// # Examples
///
/// ```
/// use brain_type::policy::{CapturedMethod, DeepCapture, PhaseOneMethod};
/// use whitaker_common::{
///     brain_type_metrics::ForeignReferenceSet,
///     decomposition_advice::MethodProfileBuilder,
///     lcom4::MethodInfo,
/// };
///
/// struct Bodyless;
///
/// impl DeepCapture<u32> for Bodyless {
///     fn capture_method(
///         &mut self,
///         _subject: &u32,
///         method: &PhaseOneMethod,
///         _foreign: &mut ForeignReferenceSet,
///     ) -> CapturedMethod {
///         CapturedMethod::new(
///             0,
///             MethodInfo::new(
///                 method.name.clone(),
///                 std::collections::BTreeSet::new(),
///                 std::collections::BTreeSet::new(),
///             ),
///             MethodProfileBuilder::new(method.name.clone()).build(),
///         )
///     }
/// }
///
/// let mut capture = Bodyless;
/// let method = PhaseOneMethod::new(0, "declared", 1, true);
/// let captured = capture.capture_method(&1, &method, &mut ForeignReferenceSet::new());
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
        method: &PhaseOneMethod,
        foreign: &mut ForeignReferenceSet,
    ) -> CapturedMethod;
}
