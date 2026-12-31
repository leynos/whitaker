// force-host
// no-prefer-dynamic
// edition:2024
//! Attribute and derive macros that rewrite functions as real test macros do.
//!
//! Each reproduces one shape measured with `rstest`, `rstest-bdd` and
//! `tracing`, without the registry: the authored name and body keep their
//! spans, while the tokens the macro writes carry its own call site.
#![crate_type = "proc-macro"]

extern crate proc_macro;

use proc_macro::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

/// Re-emits the function with macro-written `async` and `fn` keywords, which
/// gives the item a generated span. `#[fixture]` and `#[given]` do this.
#[proc_macro_attribute]
pub fn reemit(_attr: TokenStream, item: TokenStream) -> TokenStream { rewrite_keywords(item) }

/// Emits the function and one `#[test]` wrapper per case in a module, both
/// named with the authored span, as `#[rstest]` does with `#[case]`.
#[proc_macro_attribute]
pub fn cases(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let name = function_name(&item);
    let mut wrappers = TokenStream::new();
    for case in ["case_1", "case_2", "case_3"] {
        wrappers.extend(parse("#[test]"));
        wrappers.extend(function(
            Ident::new(case, name.span()),
            false,
            parse(&format!("super::{name}();")),
        ));
    }
    let mut output = rewrite_keywords(item);
    output.extend(parse("mod"));
    output.extend([TokenTree::Ident(name)]);
    output.extend([TokenTree::Group(Group::new(Delimiter::Brace, wrappers))]);
    output
}

/// Moves the function inside a macro-written function of the same name, as
/// `#[rstest]` does without `#[case]`.
#[proc_macro_attribute]
pub fn nested(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let name = function_name(&item);
    let is_async = item
        .clone()
        .into_iter()
        .any(|token| is_keyword(&token, "async"));
    let call = if is_async {
        format!("{name}().await;")
    } else {
        format!("{name}();")
    };
    let mut body = rewrite_keywords(item);
    body.extend(parse(&call));
    let mut output = if is_async {
        TokenStream::new()
    } else {
        parse("#[test]")
    };
    output.extend(function(name, is_async, body));
    output
}

/// Derives functions the author did not write. One is named at the macro's
/// call site and one borrows the first field's name, and both branch.
#[proc_macro_derive(Branching)]
pub fn branching(item: TokenStream) -> TokenStream {
    let mut tokens = item.into_iter();
    let type_name = tokens
        .by_ref()
        .skip_while(|token| !is_keyword(token, "struct"))
        .nth(1)
        .expect("a struct name");
    let field = tokens
        .find_map(|token| match token {
            TokenTree::Group(group) => group.stream().into_iter().next(),
            _ => None,
        })
        .expect("a named field");
    let TokenTree::Ident(field) = field else {
        panic!("the first field must be a bare identifier");
    };

    let mut methods = TokenStream::new();
    for name in [Ident::new("derived", Span::call_site()), field] {
        methods.extend(function(name, false, parse("if true {}")));
    }
    let mut output = parse("impl");
    output.extend([type_name]);
    output.extend([TokenTree::Group(Group::new(Delimiter::Brace, methods))]);
    output
}

/// Builds `fn name() { body }` with every token but the name and body at the
/// call site.
fn function(name: Ident, is_async: bool, body: TokenStream) -> TokenStream {
    let mut output = parse(if is_async { "async fn" } else { "fn" });
    output.extend([
        TokenTree::Ident(name),
        TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenStream::new())),
        TokenTree::Group(Group::new(Delimiter::Brace, body)),
    ]);
    output
}

fn rewrite_keywords(item: TokenStream) -> TokenStream {
    item.into_iter()
        .map(|token| match &token {
            TokenTree::Ident(ident) if ["async", "fn"].contains(&ident.to_string().as_str()) => {
                TokenTree::Ident(Ident::new(&ident.to_string(), Span::call_site()))
            }
            _ => token,
        })
        .collect()
}

fn function_name(item: &TokenStream) -> Ident {
    let token = item
        .clone()
        .into_iter()
        .skip_while(|token| !is_keyword(token, "fn"))
        .nth(1);
    match token {
        Some(TokenTree::Ident(name)) => name,
        _ => panic!("expected a function"),
    }
}

fn is_keyword(token: &TokenTree, keyword: &str) -> bool {
    matches!(token, TokenTree::Ident(ident) if ident.to_string() == keyword)
}

fn parse(source: &str) -> TokenStream { source.parse().expect("valid tokens") }
