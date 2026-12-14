//! HIR attribute fixtures for the test-ancestry tests.

use rustc_ast::{
    ast::DelimArgs,
    token::{Delimiter, IdentKind, TokenKind},
    tokenstream::{DelimSpan, TokenStream, TokenTree},
};
use rustc_attr_ir::{AttrArgs, AttrItem, AttrPath, Attribute as HirAttribute};
use rustc_lint_defs::{Reflectiveness, ToolOptions};
use rustc_span::DUMMY_SP;
use whitaker_common::AttributePath;

use super::{AttributeFixture, PATH_TEST, PathSegments};

pub(super) fn hir_attribute_from_segments(segments: PathSegments) -> HirAttribute {
    let path_segments = segments
        .as_ref()
        .iter()
        .map(|segment| rustc_span::Symbol::intern(segment))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let attr_item = AttrItem {
        path: AttrPath {
            segments: path_segments,
            span: DUMMY_SP,
        },
        args: AttrArgs::Empty,
        style: rustc_ast::AttrStyle::Outer,
        span: DUMMY_SP,
    };

    HirAttribute::Tool {
        item: Box::new(attr_item),
        opts: ToolOptions {
            reflectiveness: Reflectiveness::NonReflective,
        },
    }
}

fn hir_cfg_test_attribute() -> HirAttribute {
    let attr_item = AttrItem {
        path: AttrPath {
            segments: vec![rustc_span::Symbol::intern("cfg")].into_boxed_slice(),
            span: DUMMY_SP,
        },
        args: AttrArgs::Delimited(DelimArgs {
            dspan: DelimSpan::from_single(DUMMY_SP),
            delim: Delimiter::Parenthesis,
            tokens: TokenStream::new(vec![TokenTree::token_alone(
                TokenKind::Ident(rustc_span::sym::test, IdentKind::Normal),
                DUMMY_SP,
            )]),
        }),
        style: rustc_ast::AttrStyle::Outer,
        span: DUMMY_SP,
    };

    HirAttribute::Tool {
        item: Box::new(attr_item),
        opts: ToolOptions {
            reflectiveness: Reflectiveness::NonReflective,
        },
    }
}

pub(super) fn build_test_attrs(fixture: AttributeFixture) -> Vec<HirAttribute> {
    match fixture {
        AttributeFixture::None => Vec::new(),
        AttributeFixture::Allow => {
            vec![hir_attribute_from_segments(PathSegments::new(&["allow"]))]
        }
        AttributeFixture::CfgTest => vec![hir_cfg_test_attribute()],
        AttributeFixture::BuiltInTest => vec![hir_attribute_from_segments(PATH_TEST)],
        AttributeFixture::CustomTest => vec![hir_attribute_from_segments(PathSegments::new(&[
            "my_framework",
            "test",
        ]))],
        AttributeFixture::CfgAndBuiltInTest => {
            vec![
                hir_cfg_test_attribute(),
                hir_attribute_from_segments(PATH_TEST),
            ]
        }
    }
}

pub(super) fn build_additional_test_attributes(include_custom: bool) -> Vec<AttributePath> {
    if include_custom {
        vec![AttributePath::from("my_framework::test")]
    } else {
        Vec::new()
    }
}
