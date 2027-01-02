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

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

/// Re-emit the function with macro-written `async` and `fn` keywords, which
/// gives the item a generated span. `#[fixture]` and `#[given]` do this.
///
/// ```ignore
/// #[reemit]
/// fn scored_at_its_authored_name() {}
/// ```
#[proc_macro_attribute]
pub fn reemit(_attr: TokenStream, item: TokenStream) -> TokenStream { rewrite_keywords(item) }

/// Emit the function and three `#[test]` wrappers in a module, all named with
/// the authored span, as `#[rstest]` does with `#[case]`.
///
/// ```ignore
/// #[cases]
/// fn reported_once_however_many_cases() {}
/// ```
#[proc_macro_attribute]
pub fn cases(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(with_case_wrappers(item))
}

/// Move the function inside a macro-written function of the same name, as
/// `#[rstest]` does without `#[case]`.
///
/// ```ignore
/// #[nested]
/// fn the_inner_function_reports_and_the_wrapper_does_not() {}
/// ```
#[proc_macro_attribute]
pub fn nested(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(inside_a_wrapper(item))
}

/// Replace the braces round the body with macro-written ones, keeping the
/// authored statements, as a macro that rebuilds a function body does.
///
/// ```ignore
/// #[rebrace]
/// fn still_reports_its_authored_branch() {}
/// ```
#[proc_macro_attribute]
pub fn rebrace(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(with_generated_braces(item, true))
}

/// Replace the whole body with an empty macro-written one, which leaves the
/// authored name and nothing the author wrote to charge.
///
/// ```ignore
/// #[hollow]
/// fn stays_silent() {}
/// ```
#[proc_macro_attribute]
pub fn hollow(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(with_generated_braces(item, false))
}

/// Box the body of an `async fn` into a plain function, spanning everything
/// the macro writes at the `async` keyword, as `#[async_trait]` does.
///
/// ```ignore
/// #[boxed]
/// async fn its_block_adds_no_depth() {}
/// ```
#[proc_macro_attribute]
pub fn boxed(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(wrapped_body(item, Wrapper::Boxed))
}

/// Keep the `async fn` and await its body inside a block spanned at the body's
/// braces, as `#[tracing::instrument]` does.
///
/// ```ignore
/// #[instrumented]
/// async fn its_block_adds_no_depth() {}
/// ```
#[proc_macro_attribute]
pub fn instrumented(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(wrapped_body(item, Wrapper::Instrumented))
}

/// Bind the body of an `async fn` to a block the macro writes inside a plain
/// function, as `#[tokio::test]` does.
///
/// ```ignore
/// #[blocked]
/// async fn its_block_adds_no_depth() {}
/// ```
#[proc_macro_attribute]
pub fn blocked(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(wrapped_body(item, Wrapper::Blocked))
}

/// Call the body of a function through a closure spanned at its braces, as
/// `#[tracing::instrument(err)]` does on a plain function.
///
/// ```ignore
/// #[enclosed]
/// fn its_closure_adds_no_depth() {}
/// ```
#[proc_macro_attribute]
pub fn enclosed(_attr: TokenStream, item: TokenStream) -> TokenStream {
    or_compile_error(wrapped_body(item, Wrapper::Enclosed))
}

/// The shape a wrapper gives a function's body.
#[derive(Clone, Copy)]
enum Wrapper {
    Boxed,
    Instrumented,
    Blocked,
    Enclosed,
}

/// Rewrite `item`, a function taking only `bool`s and returning `()`, in the
/// shape `wrapper` names.
///
/// ```ignore
/// let output = wrapped_body(item, Wrapper::Boxed)?;
/// ```
fn wrapped_body(item: TokenStream, wrapper: Wrapper) -> Result<TokenStream, String> {
    let mut tokens: Vec<TokenTree> = item.into_iter().collect();
    let Some(TokenTree::Group(body)) = tokens.pop() else {
        return Err("expected a function body".to_owned());
    };
    let keyword = tokens
        .iter()
        .position(|token| is_keyword(token, "async"))
        .map(|index| tokens.remove(index).span());
    let missing = || "expected an `async fn`".to_owned();
    // `head` and `tail` go either side of the body. A `path` then takes the
    // whole of it in parentheses, and `call` follows.
    let (path, head, tail, span) = match wrapper {
        Wrapper::Boxed => (
            Some("::std::boxed::Box::pin"),
            "async move",
            "",
            keyword.ok_or_else(|| "expected an `async fn`".to_owned())?,
        ),
        Wrapper::Instrumented => (None, "let traced = async move", "; traced.await", body.span()),
        Wrapper::Blocked => (None, "let body = async", "; let _ = body;", Span::call_site()),
        Wrapper::Enclosed => (Some(""), "move ||", "", body.span()),
    };
    let mut fake_return = TokenStream::new();
    // `#[tracing::instrument]` also writes a branch at the function's name.
    if matches!(wrapper, Wrapper::Instrumented) {
        fake_return.extend(respanned(
            parse("if false { let _never: () = loop {}; }")?,
            function_name(&tokens.iter().cloned().collect())?.span(),
        ));
    }
    let mut written = fake_return;
    written.extend(respanned(parse(head)?, span));
    // `#[async_trait]` writes braces of its own round the authored body.
    let body = match wrapper {
        Wrapper::Boxed => {
            let mut braced = Group::new(Delimiter::Brace, TokenStream::from(TokenTree::Group(body)));
            braced.set_span(span);
            braced
        }
        _ => body,
    };
    written.extend([TokenTree::Group(body)]);
    written.extend(respanned(parse(tail)?, span));
    if let Some(path) = path {
        let mut argument = Group::new(Delimiter::Parenthesis, written);
        argument.set_span(span);
        written = respanned(parse(path)?, span);
        written.extend([TokenTree::Group(argument)]);
        if matches!(wrapper, Wrapper::Enclosed) {
            written.extend(respanned(parse("()")?, span));
        }
    }
    let mut output: TokenStream = tokens.into_iter().collect();
    if matches!(wrapper, Wrapper::Boxed) {
        output.extend(parse(
            "-> ::std::pin::Pin<::std::boxed::Box<dyn ::std::future::Future<Output = ()>>>",
        )?);
    }
    if matches!(wrapper, Wrapper::Instrumented) {
        output = with_async_before_fn(output)?;
    }
    output.extend([TokenTree::Group(Group::new(Delimiter::Brace, written))]);
    Ok(output)
}

/// Put `async` back before the `fn` keyword, after any attributes.
///
/// ```ignore
/// let signature = with_async_before_fn(parse("fn name()")?)?;
/// ```
fn with_async_before_fn(stream: TokenStream) -> Result<TokenStream, String> {
    let mut tokens: Vec<TokenTree> = stream.into_iter().collect();
    let index = tokens
        .iter()
        .position(|token| is_keyword(token, "fn"))
        .ok_or_else(|| "expected a `fn`".to_owned())?;
    tokens.insert(index, TokenTree::Ident(Ident::new("async", Span::call_site())));
    Ok(tokens.into_iter().collect())
}

/// Give every token of `stream` the span `span`.
///
/// ```ignore
/// let moved = respanned(parse("async move")?, body.span());
/// ```
fn respanned(stream: TokenStream, span: Span) -> TokenStream {
    stream
        .into_iter()
        .map(|mut token| {
            if let TokenTree::Group(group) = &token {
                token = TokenTree::Group(Group::new(group.delimiter(), respanned(group.stream(), span)));
            }
            token.set_span(span);
            token
        })
        .collect()
}

/// Derive two functions the author did not write: one named at the macro's
/// call site and one borrowing the first field's name. Both branch.
///
/// ```ignore
/// #[derive(Branching)]
/// struct Silent {
///     field: u8,
/// }
/// ```
#[proc_macro_derive(Branching)]
pub fn branching(item: TokenStream) -> TokenStream { or_compile_error(derived_methods(item)) }

/// Build the output of [`cases`] from one function item.
///
/// ```ignore
/// let output = with_case_wrappers(item)?;
/// ```
fn with_case_wrappers(item: TokenStream) -> Result<TokenStream, String> {
    let name = function_name(&item)?;
    let mut wrappers = TokenStream::new();
    for case in ["case_1", "case_2", "case_3"] {
        wrappers.extend(parse("#[test]")?);
        wrappers.extend(function(
            Ident::new(case, name.span()),
            false,
            parse(&format!("super::{name}();"))?,
        )?);
    }
    let mut output = rewrite_keywords(item);
    output.extend(parse("mod")?);
    output.extend([TokenTree::Ident(name)]);
    output.extend([TokenTree::Group(Group::new(Delimiter::Brace, wrappers))]);
    Ok(output)
}

/// Build the output of [`nested`] from one function item.
///
/// ```ignore
/// let output = inside_a_wrapper(item)?;
/// ```
fn inside_a_wrapper(item: TokenStream) -> Result<TokenStream, String> {
    let name = function_name(&item)?;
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
    body.extend(parse(&call)?);
    let mut output = if is_async {
        TokenStream::new()
    } else {
        parse("#[test]")?
    };
    output.extend(function(name, is_async, body)?);
    Ok(output)
}

/// Rewrite the function's body block at the call site, keeping its statements
/// only when `keep_statements` is set. The body must be the item's last token.
///
/// ```ignore
/// let rebraced = with_generated_braces(item, true)?;
/// ```
fn with_generated_braces(item: TokenStream, keep_statements: bool) -> Result<TokenStream, String> {
    let mut tokens: Vec<TokenTree> = rewrite_keywords(item).into_iter().collect();
    let Some(TokenTree::Group(body)) = tokens.pop() else {
        return Err(String::from("expected a function body"));
    };
    let statements = if keep_statements {
        body.stream()
    } else {
        TokenStream::new()
    };
    tokens.push(TokenTree::Group(Group::new(Delimiter::Brace, statements)));
    Ok(tokens.into_iter().collect())
}

/// Build the output of the `Branching` derive from a struct with a named
/// first field.
///
/// ```ignore
/// let methods = derived_methods(item)?;
/// ```
fn derived_methods(item: TokenStream) -> Result<TokenStream, String> {
    let mut tokens = item.into_iter();
    let type_name = tokens
        .by_ref()
        .skip_while(|token| !is_keyword(token, "struct"))
        .nth(1)
        .ok_or_else(|| String::from("expected a struct"))?;
    let field = tokens.find_map(|token| match token {
        TokenTree::Group(group) => group.stream().into_iter().next(),
        _ => None,
    });
    let Some(TokenTree::Ident(field)) = field else {
        return Err(String::from("expected a bare first field"));
    };

    let mut methods = TokenStream::new();
    for name in [Ident::new("derived", Span::call_site()), field] {
        methods.extend(function(name, false, parse("if true {}")?)?);
    }
    let mut output = parse("impl")?;
    output.extend([type_name]);
    output.extend([TokenTree::Group(Group::new(Delimiter::Brace, methods))]);
    Ok(output)
}

/// Build `fn name() { body }` with every token but the name and body at the
/// call site.
///
/// ```ignore
/// let wrapper = function(name, false, body)?;
/// ```
fn function(name: Ident, is_async: bool, body: TokenStream) -> Result<TokenStream, String> {
    let mut output = parse(if is_async { "async fn" } else { "fn" })?;
    output.extend([
        TokenTree::Ident(name),
        TokenTree::Group(Group::new(Delimiter::Parenthesis, TokenStream::new())),
        TokenTree::Group(Group::new(Delimiter::Brace, body)),
    ]);
    Ok(output)
}

/// Re-create the `async` and `fn` keywords at the call site and keep every
/// other token's span: the fixtures depend on the name and body staying
/// authored.
///
/// ```ignore
/// let generated_span_item = rewrite_keywords(item);
/// ```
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

/// Return the identifier after `fn`, assuming the input is one function item.
///
/// ```ignore
/// let name = function_name(&item)?;
/// ```
fn function_name(item: &TokenStream) -> Result<Ident, String> {
    let token = item
        .clone()
        .into_iter()
        .skip_while(|token| !is_keyword(token, "fn"))
        .nth(1);
    match token {
        Some(TokenTree::Ident(name)) => Ok(name),
        _ => Err(String::from("expected a function")),
    }
}

/// Report whether the token is the named keyword.
///
/// ```ignore
/// assert!(is_keyword(&fn_token, "fn"), "`fn` is a keyword token");
/// ```
fn is_keyword(token: &TokenTree, keyword: &str) -> bool {
    matches!(token, TokenTree::Ident(ident) if ident.to_string() == keyword)
}

/// Tokenize source at the macro's call site.
///
/// ```ignore
/// let keyword = parse("fn")?;
/// ```
fn parse(source: &str) -> Result<TokenStream, String> {
    source
        .parse()
        .map_err(|error| format!("cannot tokenize `{source}`: {error}"))
}

/// Turn a helper's error into a `compile_error!` at the macro boundary.
///
/// ```ignore
/// let output = or_compile_error(with_case_wrappers(item));
/// ```
fn or_compile_error(output: Result<TokenStream, String>) -> TokenStream {
    output.unwrap_or_else(|message| {
        let mut error: TokenStream = [TokenTree::Ident(Ident::new(
            "compile_error",
            Span::call_site(),
        ))]
        .into_iter()
        .collect();
        error.extend([
            TokenTree::Punct(Punct::new('!', Spacing::Alone)),
            TokenTree::Group(Group::new(
                Delimiter::Brace,
                [TokenTree::Literal(Literal::string(&message))]
                    .into_iter()
                    .collect(),
            )),
        ]);
        error
    })
}
