//! Value types recording the syntactic facts a caller supplies.
//!
//! A fact is an observation, not a verdict: "trait 3 is named `Tool` and lives
//! in module 1", "impl 9 implements trait 3 for a type parameter bounded by
//! trait 4". Malformed *fact sets* are rejected by the builder, but no fact
//! records a judgement about whether the code is well designed. The
//! classifications that produce these values belong to roadmap item 10.1.2.

use super::shape::{ReturnShape, SelfTyKind, SendBound};

/// Metadata recorded for one trait.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::TraitInfo;
///
/// let info = TraitInfo::new("Tool", "crate::tools::Tool", 1_u32, false);
/// assert_eq!(info.name(), "Tool");
/// assert_eq!(info.parent(), &1);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraitInfo<K> {
    name: String,
    def_path: String,
    parent: K,
    is_from_expansion: bool,
}

impl<K> TraitInfo<K> {
    /// Creates trait metadata from an extractor's observations.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        def_path: impl Into<String>,
        parent: K,
        is_from_expansion: bool,
    ) -> Self {
        Self {
            name: name.into(),
            def_path: def_path.into(),
            parent,
            is_from_expansion,
        }
    }

    /// Returns the trait's name without its module path.
    #[must_use]
    pub fn name(&self) -> &str { &self.name }

    /// Returns the trait's diagnostic path.
    #[must_use]
    pub fn def_path(&self) -> &str { &self.def_path }

    /// Returns the key of the module the trait is declared in.
    #[must_use]
    pub const fn parent(&self) -> &K { &self.parent }

    /// Reports whether the trait came from a macro expansion.
    #[must_use]
    pub const fn is_from_expansion(&self) -> bool { self.is_from_expansion }
}

/// Identifies one method of one trait.
///
/// Keying by trait and method together keeps the same method name in two
/// traits distinct without relying on `Symbol` ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MethodKey<K> {
    trait_key: K,
    method_key: K,
}

impl<K> MethodKey<K> {
    /// Creates a method key from its trait key and method-item key.
    #[must_use]
    pub const fn new(trait_key: K, method_key: K) -> Self {
        Self {
            trait_key,
            method_key,
        }
    }

    /// Returns the key of the trait that declares the method.
    #[must_use]
    pub const fn trait_key(&self) -> &K { &self.trait_key }

    /// Returns the key of the method item.
    #[must_use]
    pub const fn method_key(&self) -> &K { &self.method_key }
}

/// Records a trait method's dispatch and lifetime facts.
///
/// These three observations travel together: they decide whether a method can
/// appear behind `dyn` and which lifetime lints apply to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodDispatch {
    is_dispatchable: bool,
    borrowed_input_count: usize,
    has_async_trait_lifetime: bool,
}

impl MethodDispatch {
    /// Creates the dispatch and lifetime facts of a trait method.
    ///
    /// `is_dispatchable` is false when the method has `where Self: Sized`.
    /// `borrowed_input_count` counts inputs whose type carries an elided or
    /// anonymous lifetime, including `&self`, `Foo<'_>`, and `Cow<'_, _>`.
    #[must_use]
    pub const fn new(
        is_dispatchable: bool,
        borrowed_input_count: usize,
        has_async_trait_lifetime: bool,
    ) -> Self {
        Self {
            is_dispatchable,
            borrowed_input_count,
            has_async_trait_lifetime,
        }
    }

    /// Reports whether the method can be called through `dyn`.
    #[must_use]
    pub const fn is_dispatchable(self) -> bool { self.is_dispatchable }

    /// Returns how many inputs carry an elided or anonymous lifetime.
    #[must_use]
    pub const fn borrowed_input_count(self) -> usize { self.borrowed_input_count }

    /// Reports whether the method carries an `async-trait` lifetime marker.
    #[must_use]
    pub const fn has_async_trait_lifetime(self) -> bool { self.has_async_trait_lifetime }
}

/// Records one trait method's observed shape.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{AsyncMethodShape, MethodDispatch, ReturnShape};
///
/// let shape = AsyncMethodShape::new(
///     "run",
///     ReturnShape::<u32>::AsyncFn,
///     11_u32,
///     MethodDispatch::new(true, 1, false),
/// );
/// assert_eq!(shape.name(), "run");
/// assert_eq!(shape.return_site(), &11);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncMethodShape<K, S> {
    name: String,
    return_shape: ReturnShape<K>,
    return_site: S,
    dispatch: MethodDispatch,
}

impl<K, S> AsyncMethodShape<K, S> {
    /// Creates a method shape from its observations.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        return_shape: ReturnShape<K>,
        return_site: S,
        dispatch: MethodDispatch,
    ) -> Self {
        Self {
            name: name.into(),
            return_shape,
            return_site,
            dispatch,
        }
    }

    /// Returns the method's name.
    #[must_use]
    pub fn name(&self) -> &str { &self.name }

    /// Returns the method's classified return shape.
    #[must_use]
    pub const fn return_shape(&self) -> &ReturnShape<K> { &self.return_shape }

    /// Returns the site of the method's return type.
    ///
    /// Diagnostics point at the return type, so that is the site recorded.
    #[must_use]
    pub const fn return_site(&self) -> &S { &self.return_site }

    /// Returns the method's dispatch and lifetime facts.
    #[must_use]
    pub const fn dispatch(&self) -> MethodDispatch { self.dispatch }
}

/// Metadata recorded for one boxed-future alias.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{BoxedFutureAliasInfo, SendBound};
///
/// let info = BoxedFutureAliasInfo::new("BoxFuture", "crate::BoxFuture", SendBound::Send, true);
/// assert_eq!(info.name(), "BoxFuture");
/// assert!(info.has_lifetime_param());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxedFutureAliasInfo {
    name: String,
    def_path: String,
    send: SendBound,
    has_lifetime_param: bool,
}

impl BoxedFutureAliasInfo {
    /// Creates alias metadata from an extractor's observations.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        def_path: impl Into<String>,
        send: SendBound,
        has_lifetime_param: bool,
    ) -> Self {
        Self {
            name: name.into(),
            def_path: def_path.into(),
            send,
            has_lifetime_param,
        }
    }

    /// Returns the alias's name without its module path.
    #[must_use]
    pub fn name(&self) -> &str { &self.name }

    /// Returns the alias's diagnostic path.
    #[must_use]
    pub fn def_path(&self) -> &str { &self.def_path }

    /// Returns whether the aliased future is `Send`.
    #[must_use]
    pub const fn send(&self) -> SendBound { self.send }

    /// Reports whether the alias takes a lifetime parameter.
    #[must_use]
    pub const fn has_lifetime_param(&self) -> bool { self.has_lifetime_param }
}

/// Metadata recorded for one impl.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::{ImplInfo, SelfTyKind};
///
/// let info = ImplInfo::new(3_u32, SelfTyKind::Other, "crate::impls", false);
/// assert_eq!(info.trait_key(), &3);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImplInfo<K> {
    trait_key: K,
    self_ty: SelfTyKind<K>,
    def_path: String,
    is_from_expansion: bool,
}

impl<K> ImplInfo<K> {
    /// Creates impl metadata from an extractor's observations.
    #[must_use]
    pub fn new(
        trait_key: K,
        self_ty: SelfTyKind<K>,
        def_path: impl Into<String>,
        is_from_expansion: bool,
    ) -> Self {
        Self {
            trait_key,
            self_ty,
            def_path: def_path.into(),
            is_from_expansion,
        }
    }

    /// Returns the key of the trait the impl implements.
    #[must_use]
    pub const fn trait_key(&self) -> &K { &self.trait_key }

    /// Returns the impl's self type.
    #[must_use]
    pub const fn self_ty(&self) -> &SelfTyKind<K> { &self.self_ty }

    /// Returns the impl's diagnostic path.
    #[must_use]
    pub fn def_path(&self) -> &str { &self.def_path }

    /// Reports whether the impl came from a macro expansion.
    #[must_use]
    pub const fn is_from_expansion(&self) -> bool { self.is_from_expansion }
}

/// Counts one trait's impls by self-type kind.
///
/// # Examples
///
/// ```
/// use whitaker_common::async_trait_hygiene::ImplCounts;
///
/// let counts = ImplCounts::new(2, 1, 0);
/// assert_eq!(counts.type_param(), 2);
/// assert_eq!(counts.total(), 3);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImplCounts {
    type_param: usize,
    concrete: usize,
    other: usize,
}

impl ImplCounts {
    /// Creates a count triple.
    #[must_use]
    pub const fn new(type_param: usize, concrete: usize, other: usize) -> Self {
        Self {
            type_param,
            concrete,
            other,
        }
    }

    /// Returns how many impls are for a type parameter.
    #[must_use]
    pub const fn type_param(self) -> usize { self.type_param }

    /// Returns how many impls are for a concrete type.
    #[must_use]
    pub const fn concrete(self) -> usize { self.concrete }

    /// Returns how many impls have some other self type.
    #[must_use]
    pub const fn other(self) -> usize { self.other }

    /// Returns the total number of impls counted.
    #[must_use]
    pub const fn total(self) -> usize { self.type_param + self.concrete + self.other }

    /// Records one more impl of the given self-type kind.
    pub(crate) const fn record<K>(&mut self, self_ty: &SelfTyKind<K>) {
        match self_ty {
            SelfTyKind::TypeParam { .. } => self.type_param += 1,
            SelfTyKind::Concrete { .. } => self.concrete += 1,
            SelfTyKind::Other => self.other += 1,
        }
    }
}
