//! Surveys how a crate binds the compiler built-in macro names.
//!
//! The lint names built-in macros without a module qualifier: the format
//! family whose invocation position proves a literal sits in expression
//! position, and `concat!` in the replacement it suggests. A bare name is only
//! sound to report when the crate cannot substitute its own macro for it, and
//! a post-expansion early pass has no name resolution to consult. The survey
//! is therefore syntactic, crate-wide, and deliberately blunt, and it keeps two
//! facts apart:
//!
//! - *definite shadowing*: a matching `macro_rules!`/`macro` definition, a `use` that binds a
//!   matching name, or a `#[macro_use] extern crate` silences the lint for the whole crate;
//! - *a glob import*, which may bind `concat` but cannot quietly replace a format macro that the
//!   standard prelude also supplies (rustc reports E0659). It only changes how the suggested call
//!   is spelled.
//!
//! The exception is a crate, or module, that the standard prelude does not
//! reach (`#![no_std]`, `#![no_core]`, `#[no_implicit_prelude]`). There a
//! glob-bound format macro wins its name silently, so a glob also withholds
//! format strings.
//!
//! The survey does not model textual or module scope. A definition that could
//! not shadow a given call site still silences the crate. The bias is
//! deliberate: a false negative is invisible, while a false positive rewrites
//! working code into a call to something else.

use rustc_ast::{
    ast::{self, ItemKind, UseTreeKind},
    visit::{self, Visitor},
};
use rustc_span::{Symbol, edition::Edition, sym};
use whitaker_string_literals::rewrite::ConcatPath;

/// Format macros whose invocation position proves a literal is in expression
/// position.
///
/// The set is the RFC's fixed list. It must not grow to cover `concat`: a
/// format-string literal reached through a user `concat!` is not in format
/// position, and [`is_builtin_macro_name`] adds that name only for the
/// shadowing check.
pub(crate) const FORMAT_MACRO_NAMES: [&str; 18] = [
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "eprint",
    "eprintln",
    "format",
    "format_args",
    "panic",
    "print",
    "println",
    "todo",
    "unimplemented",
    "unreachable",
    "write",
    "writeln",
];

/// Report whether `name` is one of the RFC's format-macro names.
pub(crate) fn is_format_macro_name(name: &str) -> bool { FORMAT_MACRO_NAMES.contains(&name) }

/// Survey `krate` for every binding fact the lint depends on.
pub(crate) fn survey_macro_bindings(krate: &ast::Crate) -> MacroBindings {
    let mut survey = BindingSurvey::default();
    survey.record_prelude_attributes(&krate.attrs);
    survey.visit_crate(krate);
    survey.bindings
}

/// What a crate's syntax says about the macro names the lint spells bare.
#[derive(Clone, Copy, Default)]
pub(crate) struct MacroBindings {
    is_shadowed: bool,
    has_glob: bool,
    /// Another crate is bound as `core` or `std`.
    is_root_taken: bool,
    prelude: PreludeGaps,
}

/// The places the standard prelude fails to reach.
#[derive(Clone, Copy, Default)]
struct PreludeGaps {
    /// The crate has no `std`, so no `std` prelude and no `::std` path.
    is_no_std: bool,
    /// The crate has `#![no_core]`, so `::core` need not resolve.
    is_no_core: bool,
    /// The crate or one of its modules opts out of the implicit prelude.
    is_suppressed: bool,
}

impl MacroBindings {
    /// Record a `core` or `std` crate named on the command line.
    ///
    /// A renamed Cargo dependency arrives as `--extern core=...`, which leaves
    /// no item in the source for the survey to see.
    pub(crate) fn note_command_line_externs(&mut self, is_named: impl Fn(&str) -> bool) {
        self.is_root_taken |= ["core", "std"].into_iter().any(is_named);
    }

    /// Report whether the crate certainly substitutes a built-in name.
    pub(crate) const fn shadows_builtins(self) -> bool { self.is_shadowed }

    /// Choose a spelling of `concat!` that the crate's globs cannot contest.
    ///
    /// `::core` is not a path in edition 2015 unless the crate is `no_std`, so
    /// that edition reaches the macro through `::std` instead.
    pub(crate) fn concat_path(self, edition: Edition) -> ConcatPath {
        if !self.has_glob {
            ConcatPath::Bare
        } else if edition == Edition::Edition2015 && !self.prelude.is_no_std {
            ConcatPath::Std
        } else {
            ConcatPath::Core
        }
    }

    /// Report whether the spelling `concat_path` chooses is sure to resolve.
    ///
    /// Only a glob forces a qualified call, and that call needs `core` (or
    /// `std`) to still name the built-in crate.
    pub(crate) const fn admits_rewrites(self) -> bool {
        !(self.has_glob && (self.prelude.is_no_core || self.is_root_taken))
    }

    /// Report whether a format macro's name can still be trusted.
    ///
    /// A glob beside a prelude binding is an E0659 error, so a crate that
    /// compiles uses the built-in. Without that second binding the glob wins.
    pub(crate) const fn admits_format_strings(self) -> bool {
        !(self.has_glob && (self.prelude.is_no_std || self.prelude.is_suppressed))
    }
}

/// Report whether `name` is one the lint spells without a module qualifier.
///
/// This is the format-macro set plus `concat`, which the suggested
/// replacement itself names. The shadowing check must cover `concat` even
/// though the format-position check must not.
pub(crate) fn is_builtin_macro_name(name: &str) -> bool {
    name == "concat" || is_format_macro_name(name)
}

#[derive(Default)]
struct BindingSurvey {
    bindings: MacroBindings,
}

impl BindingSurvey {
    /// Record a name the crate binds, if it is one the lint spells bare.
    fn record_name(&mut self, name: Symbol) {
        self.bindings.is_shadowed |= is_builtin_macro_name(name.as_str());
    }

    /// Record the attributes that take the standard prelude out of reach.
    fn record_prelude_attributes(&mut self, attributes: &[ast::Attribute]) {
        for attribute in attributes {
            self.bindings.prelude.is_no_std |=
                attribute.has_name(sym::no_std) || attribute.has_name(sym::no_core);
            self.bindings.prelude.is_no_core |= attribute.has_name(sym::no_core);
            self.bindings.prelude.is_suppressed |= attribute.has_name(sym::no_implicit_prelude);
        }
    }

    /// Record an `extern crate` as shadowing when it carries `#[macro_use]`.
    ///
    /// Only `#[macro_use]` imports that crate's macro namespace into the
    /// crate root; a plain `extern crate` binds the crate name alone.
    fn record_extern_crate(&mut self, item: &ast::Item) {
        // `extern crate alternate as core;` takes over the qualified path.
        if let ItemKind::ExternCrate(Some(original), bound) = &item.kind {
            self.bindings.is_root_taken |=
                *original != bound.name && matches!(bound.name.as_str(), "core" | "std");
        }
        self.bindings.is_shadowed |= item
            .attrs
            .iter()
            .any(|attribute| attribute.has_name(sym::macro_use));
    }

    /// Record a source glob, ignoring the one the compiler injected.
    ///
    /// Every crate is handed `use std::prelude::rust_20xx::*;` before the
    /// user's items, and that injection is built on `DUMMY_SP`. A glob that
    /// appears in source, whether written directly or produced by a macro, has
    /// a real location.
    fn record_glob(&mut self, tree: &ast::UseTree) {
        self.bindings.has_glob |= !tree.span().is_dummy();
    }

    /// Record the name a `use` tree actually binds, recursing into nesting.
    fn record_use_tree(&mut self, tree: &ast::UseTree) {
        match &tree.kind {
            // A rename makes the source segment irrelevant: `use p::println as
            // shout` binds `shout` and can never shadow `println!`. The name
            // the tree actually binds is the rename when there is one.
            UseTreeKind::Simple(rename) => {
                let bound = rename.unwrap_or_else(|| tree.ident());
                self.record_name(bound.name);
            }
            UseTreeKind::Nested { items, .. } => {
                for (nested, _) in items {
                    self.record_use_tree(nested);
                }
            }
            // `use module::*` has no segment to inspect and can bind
            // `concat`. That makes the bare name ambiguous rather than
            // replaced, so it is recorded apart from definite shadowing.
            UseTreeKind::Glob(_) => self.record_glob(tree),
        }
    }
}

impl<'ast> Visitor<'ast> for BindingSurvey {
    /// Record macro definitions and `#[macro_use] extern crate` items.
    fn visit_item(&mut self, item: &'ast ast::Item) {
        self.record_prelude_attributes(&item.attrs);
        match &item.kind {
            ItemKind::MacroDef(ident, _) => self.record_name(ident.name),
            ItemKind::ExternCrate(..) => self.record_extern_crate(item),
            _ => {}
        }
        visit::walk_item(self, item);
    }

    /// Record every name bound by a `use` declaration.
    fn visit_use_tree(&mut self, tree: &'ast ast::UseTree) { self.record_use_tree(tree); }
}

#[cfg(test)]
#[path = "../../tests/support/macro_name_tests.rs"]
mod name_tests;

#[cfg(test)]
#[path = "../../tests/support/shadow_tests.rs"]
mod tests;
