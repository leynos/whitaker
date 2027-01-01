//! Fixtures for the crate-wide built-in macro binding survey.
//!
//! Every case builds the smallest syntax tree that reaches one detector arm, so
//! a regression names the arm it broke rather than a whole-crate silence. The
//! renames matter: a rename changes the name a `use` binds, and only the bound
//! name can shadow a built-in.
//!
//! Symbol interning needs the compiler's session globals, so the crate is built
//! inside `create_default_session_globals_then`. The builder closes over the
//! fixture rather than taking finished items, keeping interning inside the
//! session it requires.

use rustc_ast::{
    ast::{
        self,
        AttrStyle,
        AttrVec,
        DUMMY_NODE_ID,
        DelimArgs,
        Inline,
        ItemKind,
        MacroDef,
        ModKind,
        ModSpans,
        Path,
        PathSegment,
        Safety,
        UseTree,
        UseTreeKind,
        Visibility,
        VisibilityKind,
    },
    attr::{self, AttrIdGenerator},
    token::Delimiter,
    tokenstream::{DelimSpan, TokenStream},
};
use rustc_span::{
    BytePos,
    DUMMY_SP,
    Ident,
    Span,
    Symbol,
    create_default_session_globals_then,
    sym,
};

use super::survey_macro_bindings;

#[path = "glob_binding_tests.rs"]
mod glob_binding;

/// Report whether the fixture built by `build` definitely shadows a name.
fn detects_shadowing(build: impl FnOnce() -> Vec<ast::Item>) -> bool {
    create_default_session_globals_then(|| {
        survey_macro_bindings(&krate(build())).shadows_builtins()
    })
}

fn empty_attrs() -> AttrVec { AttrVec::new() }

fn item(kind: ItemKind) -> ast::Item {
    ast::Item {
        attrs: empty_attrs(),
        id: DUMMY_NODE_ID,
        span: DUMMY_SP,
        vis: Visibility {
            kind: VisibilityKind::Inherited,
            span: DUMMY_SP,
            tokens: None,
        },
        kind,
        tokens: None,
    }
}

/// Wraps fixture items in the crate root.
///
/// The fixtures stay unboxed so the builders read as plain lists; the
/// `ThinVec<Box<Item>>` the AST actually stores is formed here.
fn krate(items: Vec<ast::Item>) -> ast::Crate {
    ast::Crate {
        id: DUMMY_NODE_ID,
        attrs: empty_attrs(),
        items: items.into_iter().map(Box::new).collect::<Vec<_>>().into(),
        spans: ModSpans::default(),
        is_placeholder: false,
    }
}

/// A macro or module name a fixture mentions.
///
/// The builders take this rather than `&str` so a raw string is accepted at
/// exactly one place — the interning boundary — and every name reaching the
/// syntax tree is one the test meant to write as an identifier.
#[derive(Clone, Copy)]
struct Name(&'static str);

impl Name {
    fn ident(self) -> Ident { Ident::with_dummy_span(Symbol::intern(self.0)) }
}

impl From<&'static str> for Name {
    fn from(name: &'static str) -> Self { Self(name) }
}

fn path(name: Name) -> Path {
    let segments = name
        .0
        .split("::")
        .map(|segment| PathSegment::from_ident(Name::from(segment).ident()))
        .collect::<Vec<_>>();
    Path {
        span: DUMMY_SP,
        segments: segments.into(),
        tokens: None,
    }
}

/// Builds a use tree whose glob carries a real source location.
///
/// The detector ignores a glob with no location, because that is how the
/// compiler injects every crate's `std` prelude. A fixture standing for a
/// source-written `use module::*` therefore needs a span with a real `lo`.
fn source_glob(module: Name) -> UseTree {
    let mut glob_path = path(module);
    glob_path.span = source_span();
    UseTree {
        prefix: glob_path,
        kind: UseTreeKind::Glob(source_span()),
    }
}

/// Return a span with a real location, distinct from `DUMMY_SP`.
fn source_span() -> Span { Span::with_root_ctxt(BytePos(1), BytePos(2)) }

fn macro_def(name: Name) -> ItemKind { macro_item(name, true) }

/// Build a `macro_rules!` item, or a `macro` item when `is_macro_rules` is off.
fn macro_item(name: Name, is_macro_rules: bool) -> ItemKind {
    ItemKind::MacroDef(
        name.ident(),
        MacroDef {
            body: Box::new(DelimArgs {
                dspan: DelimSpan::from_single(DUMMY_SP),
                delim: Delimiter::Brace,
                tokens: TokenStream::new(Vec::new()),
            }),
            macro_rules: is_macro_rules,
            eii_declaration: None,
        },
    )
}

fn use_tree(prefix: Name, kind: UseTreeKind) -> ItemKind {
    ItemKind::Use(UseTree {
        prefix: path(prefix),
        kind,
    })
}

fn tree(prefix: Name, kind: UseTreeKind) -> UseTree {
    UseTree {
        prefix: path(prefix),
        kind,
    }
}

fn simple(rename: Option<Name>) -> UseTreeKind { UseTreeKind::Simple(rename.map(Name::ident)) }

fn nested(trees: Vec<UseTree>) -> UseTreeKind {
    let items = trees
        .into_iter()
        .map(|tree| (tree, DUMMY_NODE_ID))
        .collect::<Vec<_>>();
    UseTreeKind::Nested {
        items: items.into(),
        span: DUMMY_SP,
    }
}

fn extern_crate(name: Name, has_macro_use: bool) -> ast::Item {
    let mut crate_item = item(ItemKind::ExternCrate(None, name.ident()));
    if has_macro_use {
        crate_item.attrs.push(word_attribute(sym::macro_use));
    }
    crate_item
}

/// Build the bare word attribute `#[name]`.
fn word_attribute(name: Symbol) -> ast::Attribute {
    let generator = AttrIdGenerator::new();
    attr::mk_attr_word(
        &generator,
        AttrStyle::Outer,
        Safety::Default,
        name,
        DUMMY_SP,
    )
}

fn inline_module(name: Name, inner: ast::Item) -> ast::Item {
    let items = vec![Box::new(inner)].into();
    item(ItemKind::Mod(
        Safety::Default,
        name.ident(),
        ModKind::Loaded(items, Inline::Yes, ModSpans::default()),
    ))
}

#[test]
fn an_ordinary_crate_is_not_shadowed() {
    let is_shadowed = detects_shadowing(|| {
        let leaf = item(ItemKind::Mod(
            Safety::Default,
            Name::from("leaf").ident(),
            ModKind::Unloaded,
        ));
        vec![inline_module("inner".into(), leaf)]
    });
    assert!(!is_shadowed);
}

#[test]
fn a_macro_rules_definition_of_a_builtin_name_shadows() {
    assert!(detects_shadowing(|| vec![item(macro_def(
        "println".into()
    ))]));
}

#[test]
fn a_definition_reaching_concat_shadows() {
    assert!(detects_shadowing(|| vec![item(macro_def("concat".into()))]));
}

/// Check that a `macro` item named `concat` counts as shadowing.
#[test]
fn a_macro_item_of_a_builtin_name_shadows() {
    assert!(
        detects_shadowing(|| vec![item(macro_item("concat".into(), false))]),
        "a declarative macro named concat must count as definite shadowing"
    );
}

#[test]
fn a_definition_of_an_unlisted_name_does_not_shadow() {
    assert!(!detects_shadowing(|| vec![item(macro_def("shout".into()))]));
}

#[test]
fn a_use_binding_a_builtin_name_shadows() {
    assert!(detects_shadowing(|| vec![item(use_tree(
        "helpers::println".into(),
        simple(None)
    ))]));
}

#[test]
fn a_rename_onto_a_builtin_name_shadows() {
    assert!(detects_shadowing(|| vec![item(use_tree(
        "helpers::shout".into(),
        simple(Some("format_args".into()))
    ))]));
}

#[test]
fn a_rename_away_from_a_builtin_name_does_not_shadow() {
    // `use helpers::println as shout` binds `shout`; the segment it was
    // imported under can no longer reach `println!`.
    assert!(!detects_shadowing(|| vec![item(use_tree(
        "helpers::println".into(),
        simple(Some("shout".into()))
    ))]));
}

#[test]
fn a_nested_use_tree_is_searched() {
    let is_shadowed = detects_shadowing(|| {
        let branches = nested(vec![
            tree("helpers::print".into(), simple(None)),
            tree("helpers::shout".into(), simple(None)),
        ]);
        vec![item(use_tree("helpers".into(), branches))]
    });
    assert!(is_shadowed);
}

#[test]
fn an_extern_crate_with_macro_use_shadows() {
    assert!(detects_shadowing(|| vec![extern_crate(
        "helpers".into(),
        true
    )]));
}

#[test]
fn an_extern_crate_without_macro_use_does_not_shadow() {
    assert!(!detects_shadowing(|| vec![extern_crate(
        "helpers".into(),
        false
    )]));
}

#[test]
fn a_definition_nested_in_a_module_is_seen() {
    let is_shadowed = detects_shadowing(|| {
        vec![inline_module(
            "inner".into(),
            item(macro_def("assert_eq".into())),
        )]
    });
    assert!(is_shadowed);
}
