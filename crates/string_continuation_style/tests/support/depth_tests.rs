//! Tests that nested expansion depth is restored after each walk.

use rustc_ast::ast::{
    self,
    BlockCheckMode,
    CaptureBy,
    ExprKind,
    GenBlockKind,
    LocalKind,
    StmtKind,
};
use rustc_span::{DUMMY_SP, Ident, Symbol, create_default_session_globals_then};
use whitaker_lint_core::path_exclusion::PathExclusions;

use super::{WrapperDepth, holds_moved_body, is_async_block};

#[rstest::rstest]
#[case::source_containers(&[false, false], &[Some(0), Some(0)])]
#[case::one_expansion(&[true, false], &[Some(1), Some(1)])]
#[case::nested_expansion(&[true, true, false], &[Some(1), Some(2), Some(2)])]
fn expansion_depth_tracks_synthetic_wrapper_sequences(
    #[case] sequence: &[bool],
    #[case] expected: &[Option<usize>],
) {
    let exclusions = PathExclusions::default();
    let mut visitor = WrapperDepth::new("sample", &exclusions);
    let mut observed = Vec::new();

    observe_sequence(&mut visitor, sequence, &mut observed);

    assert_eq!(observed, expected);
    assert_eq!(visitor.expansion_depth, Some(0));
}

fn observe_sequence(
    visitor: &mut WrapperDepth<'_>,
    sequence: &[bool],
    observed: &mut Vec<Option<usize>>,
) {
    let Some((&is_expansion, nested)) = sequence.split_first() else {
        return;
    };
    visitor.with_expansion(is_expansion, |nested_visitor| {
        observed.push(nested_visitor.expansion_depth);
        observe_sequence(nested_visitor, nested, observed);
    });
}

#[test]
fn depth_overflow_fails_closed_until_the_container_exits() {
    let exclusions = PathExclusions::default();
    let mut visitor = WrapperDepth::new("sample", &exclusions);
    visitor.expansion_depth = Some(usize::MAX);
    let mut observed = None;

    visitor.with_expansion(true, |nested| observed = nested.expansion_depth);

    assert_eq!(observed, None);
    assert_eq!(visitor.expansion_depth, Some(usize::MAX));
}

/// Shapes a statement can take around a function body.
#[derive(Clone, Copy, Debug)]
enum Shape {
    LetAsync,
    LetValue,
    LetNothing,
    AsyncExpression,
    Empty,
    Item,
}

/// Build an expression of `kind` at a source span.
fn expression(kind: ExprKind) -> ast::Expr {
    ast::Expr {
        id: ast::DUMMY_NODE_ID,
        kind,
        span: DUMMY_SP,
        attrs: ast::AttrVec::new(),
        tokens: None,
    }
}

/// Build an empty `async` block.
fn async_block() -> ast::Expr {
    let block = ast::Block {
        stmts: std::iter::empty().collect(),
        id: ast::DUMMY_NODE_ID,
        rules: BlockCheckMode::Default,
        span: DUMMY_SP,
        tokens: None,
    };
    expression(ExprKind::Gen(
        CaptureBy::Ref,
        Box::new(block),
        GenBlockKind::Async,
        DUMMY_SP,
    ))
}

/// Build a statement declaring an `extern crate` item.
fn item_statement() -> StmtKind {
    let name = Ident::new(Symbol::intern("sample"), DUMMY_SP);
    StmtKind::Item(Box::new(ast::Item {
        attrs: ast::AttrVec::new(),
        id: ast::DUMMY_NODE_ID,
        span: DUMMY_SP,
        vis: ast::Visibility {
            kind: ast::VisibilityKind::Inherited,
            span: DUMMY_SP,
            tokens: None,
        },
        kind: ast::ItemKind::ExternCrate(None, name),
        tokens: None,
    }))
}

/// Build a `let _` statement with the initialiser `kind` describes.
fn let_statement(kind: LocalKind) -> StmtKind {
    StmtKind::Let(Box::new(ast::Local {
        id: ast::DUMMY_NODE_ID,
        super_: None,
        pat: Box::new(ast::Pat {
            id: ast::DUMMY_NODE_ID,
            kind: ast::PatKind::Wild,
            span: DUMMY_SP,
            tokens: None,
        }),
        ty: None,
        kind,
        span: DUMMY_SP,
        colon_sp: None,
        attrs: ast::AttrVec::new(),
        tokens: None,
    }))
}

/// An item, or a `let` bound to an `async` block, holds a moved body.
#[rstest::rstest]
#[case::let_async(Shape::LetAsync, true)]
#[case::let_value(Shape::LetValue, false)]
#[case::let_nothing(Shape::LetNothing, false)]
#[case::async_expression(Shape::AsyncExpression, false)]
#[case::empty(Shape::Empty, false)]
#[case::item(Shape::Item, true)]
fn statements_that_hold_a_moved_body(#[case] shape: Shape, #[case] expected: bool) {
    create_default_session_globals_then(|| {
        let kind = match shape {
            Shape::LetAsync => let_statement(LocalKind::Init(Box::new(async_block()))),
            Shape::LetValue => {
                let_statement(LocalKind::Init(Box::new(expression(ExprKind::Underscore))))
            }
            Shape::LetNothing => let_statement(LocalKind::Decl),
            Shape::AsyncExpression => StmtKind::Semi(Box::new(async_block())),
            Shape::Empty => StmtKind::Empty,
            Shape::Item => item_statement(),
        };
        let statement = ast::Stmt {
            id: ast::DUMMY_NODE_ID,
            kind,
            span: DUMMY_SP,
        };
        assert_eq!(holds_moved_body(&statement), expected, "{shape:?}");
        assert!(
            is_async_block(&async_block()),
            "an async block is recognized"
        );
    });
}
