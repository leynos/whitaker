// force-host
// no-prefer-dynamic
//! Attribute macro that rebuilds a function body, as `#[rstest]` does.
#![crate_type = "proc-macro"]

extern crate proc_macro;

use proc_macro::{Delimiter, Group, TokenStream, TokenTree};

/// Re-emit the item with its statements kept and its body braces rebuilt.
#[proc_macro_attribute]
pub fn rewrap_body(_attribute: TokenStream, item: TokenStream) -> TokenStream {
    let mut tokens: Vec<TokenTree> = item.into_iter().collect();
    if let Some(TokenTree::Group(body)) = tokens.pop() {
        tokens.push(Group::new(Delimiter::Brace, body.stream()).into());
    }
    tokens.into_iter().collect()
}
