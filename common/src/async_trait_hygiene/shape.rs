//! Value types describing the shapes the async-trait lints classify.
//!
//! These types record what an extractor observed; they do not classify
//! anything themselves. Every variant is deliberately exhaustive, so a lint
//! that matches on a shape must decide what a new shape means instead of
//! silently ignoring it (design decision D-8).

use std::collections::BTreeSet;

/// Reports whether a future carries a `Send` bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SendBound {
    /// The future is `Send`.
    Send,
    /// The future is not `Send`.
    NotSend,
}

impl SendBound {
    /// Reports whether the future is `Send`.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::SendBound;
    ///
    /// assert!(SendBound::Send.is_send());
    /// assert!(!SendBound::NotSend.is_send());
    /// ```
    #[must_use]
    pub const fn is_send(self) -> bool { matches!(self, Self::Send) }
}

/// Records how a future's lifetime bound is spelled.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LifetimeBound {
    /// No lifetime bound is written.
    Absent,
    /// The elided anonymous lifetime, `'_`.
    Elided,
    /// A named lifetime parameter.
    Named(String),
    /// The `'static` lifetime.
    Static,
}

impl LifetimeBound {
    /// Returns the named lifetime, if the bound names one.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::LifetimeBound;
    ///
    /// assert_eq!(LifetimeBound::Named("a".to_owned()).name(), Some("a"));
    /// assert_eq!(LifetimeBound::Elided.name(), None);
    /// ```
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::Absent | Self::Elided | Self::Static => None,
        }
    }
}

/// Identifies a boxed-future alias a trait method returns.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AliasRef<K> {
    /// A local alias, keyed by its item.
    Local(K),
    /// A foreign alias, identified by its diagnostic path.
    ///
    /// Design §4.1 allows a foreign alias such as `futures::future::BoxFuture`
    /// by configuration, so it must be representable.
    Foreign {
        /// The alias's diagnostic path.
        def_path: String,
    },
}

/// Records the return type of a trait method.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReturnShape<K> {
    /// A boxed-future alias, local or foreign.
    BoxedFutureAlias {
        /// The alias the method returns.
        alias: AliasRef<K>,
        /// Whether the aliased future is `Send`.
        send: SendBound,
        /// How the alias's lifetime bound is spelled.
        lifetime: LifetimeBound,
    },
    /// A spelled-out `Pin<Box<dyn Future<..>>>` return.
    RawBoxedFuture {
        /// Whether the boxed future is `Send`.
        send: SendBound,
        /// How the future's lifetime bound is spelled.
        lifetime: LifetimeBound,
    },
    /// A native `impl Future` return.
    ImplFuture {
        /// Whether the future is `Send`.
        send: SendBound,
        /// How the future's lifetime bound is spelled.
        lifetime: LifetimeBound,
    },
    /// An `async fn` return.
    AsyncFn,
    /// A return type that is not a future.
    NotAsync,
}

impl<K> ReturnShape<K> {
    /// Reports whether the return type is a future of any kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::ReturnShape;
    ///
    /// assert!(ReturnShape::<u32>::AsyncFn.is_async());
    /// assert!(!ReturnShape::<u32>::NotAsync.is_async());
    /// ```
    #[must_use]
    pub const fn is_async(&self) -> bool { !matches!(self, Self::NotAsync) }

    /// Reports whether the future is boxed.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::ReturnShape;
    ///
    /// assert!(ReturnShape::<u32>::AsyncFn.is_async());
    /// assert!(!ReturnShape::<u32>::AsyncFn.is_boxed());
    /// ```
    #[must_use]
    pub const fn is_boxed(&self) -> bool {
        matches!(
            self,
            Self::BoxedFutureAlias { .. } | Self::RawBoxedFuture { .. }
        )
    }
}

/// Records the self type of an impl.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelfTyKind<K> {
    /// A type parameter, with the trait keys its bounds name.
    TypeParam {
        /// The trait keys the type parameter is bounded by.
        bounds: BTreeSet<K>,
    },
    /// A concrete type, identified by its diagnostic path.
    Concrete {
        /// The concrete type's diagnostic path.
        path: String,
    },
    /// Any other self type, such as a reference or a tuple.
    Other,
}

impl<K> SelfTyKind<K> {
    /// Reports whether the self type is a type parameter bounded by `key`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    ///
    /// use whitaker_common::async_trait_hygiene::SelfTyKind;
    ///
    /// let kind = SelfTyKind::<u32>::TypeParam {
    ///     bounds: BTreeSet::from([7]),
    /// };
    /// assert!(kind.is_type_param_bounded_by(&7));
    /// assert!(!kind.is_type_param_bounded_by(&8));
    /// ```
    #[must_use]
    pub fn is_type_param_bounded_by(&self, key: &K) -> bool
    where
        K: Ord,
    {
        match self {
            Self::TypeParam { bounds } => bounds.contains(key),
            Self::Concrete { .. } | Self::Other => false,
        }
    }

    /// Returns the type parameter's bounds, if the self type is a type parameter.
    ///
    /// # Examples
    ///
    /// ```
    /// use whitaker_common::async_trait_hygiene::SelfTyKind;
    ///
    /// assert!(SelfTyKind::<u32>::Other.type_param_bounds().is_none());
    /// ```
    #[must_use]
    pub const fn type_param_bounds(&self) -> Option<&BTreeSet<K>> {
        match self {
            Self::TypeParam { bounds } => Some(bounds),
            Self::Concrete { .. } | Self::Other => None,
        }
    }
}
