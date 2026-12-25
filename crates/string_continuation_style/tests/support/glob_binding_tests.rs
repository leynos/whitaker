//! Fixtures for what a glob import changes: the spelling, not the silence.

use rstest::rstest;
use rustc_ast::ast::{self, ItemKind, UseTreeKind};
use rustc_span::{DUMMY_SP, Symbol, create_default_session_globals_then, edition::Edition, sym};
use whitaker_string_literals::rewrite::ConcatPath;

use super::{
    super::{MacroBindings, survey_macro_bindings},
    inline_module,
    item,
    krate,
    nested,
    source_glob,
    use_tree,
    word_attribute,
};

/// Surveys the fixture crate after applying `attributes` to its root.
fn survey(attributes: &[Symbol], build: impl FnOnce() -> Vec<ast::Item>) -> MacroBindings {
    let mut fixture = krate(build());
    fixture
        .attrs
        .extend(attributes.iter().map(|&name| word_attribute(name)));
    survey_macro_bindings(&fixture)
}

/// Builds one source-written `use helpers::*;`.
fn glob_item() -> ast::Item { item(ItemKind::Use(source_glob("helpers".into()))) }

#[rstest]
#[case::root(false)]
#[case::nested_tree(true)]
fn a_source_glob_qualifies_the_suggestion_without_silencing(#[case] is_nested: bool) {
    create_default_session_globals_then(|| {
        let bindings = survey(&[], || {
            if is_nested {
                let tree = nested(vec![source_glob("inner".into())]);
                vec![item(use_tree("helpers".into(), tree))]
            } else {
                vec![glob_item()]
            }
        });
        assert!(!bindings.shadows_builtins(), "a glob is not a definition");
        assert_eq!(
            bindings.concat_path(Edition::Edition2021),
            ConcatPath::Core,
            "a glob may bind concat, so the call must be qualified"
        );
    });
}

#[test]
fn the_injected_prelude_glob_keeps_the_bare_spelling() {
    // The compiler prepends `use std::prelude::rust_20xx::*;` to every crate
    // with a no-location span. Counting it would requalify every suggestion.
    create_default_session_globals_then(|| {
        let bindings = survey(&[], || {
            vec![item(use_tree(
                "std::prelude::rust_2024".into(),
                UseTreeKind::Glob(DUMMY_SP),
            ))]
        });
        assert_eq!(
            bindings.concat_path(Edition::Edition2024),
            ConcatPath::Bare,
            "the injected prelude is not a source glob"
        );
    });
}

#[rstest]
#[case::std_2015(Edition::Edition2015, false, ConcatPath::Std)]
#[case::no_std_2015(Edition::Edition2015, true, ConcatPath::Core)]
#[case::std_2018(Edition::Edition2018, false, ConcatPath::Core)]
#[case::std_2024(Edition::Edition2024, false, ConcatPath::Core)]
#[case::no_std_2024(Edition::Edition2024, true, ConcatPath::Core)]
fn the_qualified_path_resolves_in_each_edition(
    #[case] edition: Edition,
    #[case] is_no_std: bool,
    #[case] expected: ConcatPath,
) {
    create_default_session_globals_then(|| {
        let attributes: &[Symbol] = if is_no_std { &[sym::no_std] } else { &[] };
        let bindings = survey(attributes, || vec![glob_item()]);
        assert_eq!(
            bindings.concat_path(edition),
            expected,
            "edition {edition}, no_std {is_no_std}"
        );
    });
}

#[rstest]
#[case::std_with_glob(None, true, true)]
#[case::no_std_without_glob(Some("no_std"), false, true)]
#[case::no_std_with_glob(Some("no_std"), true, false)]
#[case::no_core_with_glob(Some("no_core"), true, false)]
#[case::no_implicit_prelude_with_glob(Some("no_implicit_prelude"), true, false)]
fn format_strings_need_the_prelude_to_contest_a_glob(
    #[case] attribute: Option<&str>,
    #[case] has_glob: bool,
    #[case] is_admitted: bool,
) {
    create_default_session_globals_then(|| {
        let attributes: Vec<Symbol> = attribute.map(Symbol::intern).into_iter().collect();
        let bindings = survey(&attributes, || {
            if has_glob {
                vec![glob_item()]
            } else {
                Vec::new()
            }
        });
        assert_eq!(
            bindings.admits_format_strings(),
            is_admitted,
            "attribute {attribute:?}, glob {has_glob}"
        );
    });
}

#[test]
fn a_module_without_an_implicit_prelude_withholds_format_strings() {
    create_default_session_globals_then(|| {
        let bindings = survey(&[], || {
            let mut module = inline_module("inner".into(), glob_item());
            module.attrs.push(word_attribute(sym::no_implicit_prelude));
            vec![module]
        });
        assert!(
            !bindings.admits_format_strings(),
            "the module's glob has no prelude binding to be ambiguous with"
        );
    });
}
