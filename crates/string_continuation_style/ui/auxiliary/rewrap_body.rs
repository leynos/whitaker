// force-host
// no-prefer-dynamic
//! Attribute macro that rebuilds a function body, as `#[rstest]` does.
#![crate_type = "proc-macro"]

extern crate proc_macro;

use proc_macro::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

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
        .expect("the attribute decorates a function");
    let [_, name, arguments, body] = &tokens[start..] else {
        panic!("the fixture function has no return type or generics");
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
