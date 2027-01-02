// force-host
// no-prefer-dynamic
//! Attribute macro that rebuilds a function body, as `#[rstest]` does.
#![crate_type = "proc-macro"]

extern crate proc_macro;

use proc_macro::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream, TokenTree};

/// Re-emit the item with its statements kept and its body braces rebuilt.
#[proc_macro_attribute]
pub fn rewrap_body(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut tokens: Vec<TokenTree> = item.into_iter().collect();
    if let Some(TokenTree::Group(body)) = tokens.pop() {
        tokens.push(Group::new(Delimiter::Brace, body.stream()).into());
    }
    tokens.into_iter().collect()
}

/// Nest a `fn name() {..}` inside a new function of the same name and call it,
/// as `#[rstest]` without cases does.
#[proc_macro_attribute]
pub fn nest_function(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = item.into_iter().collect();
    let start = tokens
        .iter()
        .position(|token| token.to_string() == "fn")
        .unwrap_or(tokens.len());
    let Some([_, name, arguments, body]) = tokens.get(start..) else {
        return r#"compile_error!("nest_function expects `fn name() {..}`");"#
            .parse()
            .unwrap_or_default();
    };
    let rebuilt = Group::new(Delimiter::Brace, TokenStream::from(body.clone()));
    let mut nested: Vec<TokenTree> = tokens[..=start + 2].to_vec();
    nested.push(rebuilt.into());
    nested.push(name.clone());
    nested.push(arguments.clone());
    let mut outer: Vec<TokenTree> = vec![Ident::new("fn", Span::call_site()).into()];
    outer.push(name.clone());
    outer.push(arguments.clone());
    outer.push(Group::new(Delimiter::Brace, nested.into_iter().collect()).into());
    outer.into_iter().collect()
}

/// Add `let _added: &str = <the attribute's literal>;` to the function's body.
///
/// The literal keeps the user's token, so only the statement around it is the
/// macro's own, and it must stay unreported.
#[proc_macro_attribute]
pub fn add_statement(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut tokens: Vec<TokenTree> = item.into_iter().collect();
    if let Some(TokenTree::Group(body)) = tokens.pop() {
        let mut statements: TokenStream = "let _added: &str =".parse().unwrap_or_default();
        statements.extend(attribute);
        statements.extend([TokenTree::Punct(Punct::new(';', Spacing::Alone))]);
        statements.extend(body.stream());
        tokens.push(Group::new(Delimiter::Brace, statements).into());
    }
    tokens.into_iter().collect()
}
