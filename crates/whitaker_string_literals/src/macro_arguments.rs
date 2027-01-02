//! Finds whether a source position was written as a macro argument.
//!
//! A `macro_rules!` matcher such as `$l:literal` accepts a literal and rejects
//! `concat!()`. Once the macro has expanded, nothing in the syntax tree records
//! that the literal passed through it, so the source text is the evidence.

use rustc_lexer::{TokenKind, tokenize};

/// Words that may precede `!` without naming a macro, as in `return !(x)`.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "trait", "type", "unsafe", "use", "where", "while", "yield",
];

/// Report whether byte `offset` of `source` lies between the delimiters of a
/// `name!` invocation, at any depth.
///
/// # Examples
///
/// ```
/// use whitaker_string_literals::macro_arguments::is_macro_argument;
///
/// let source = r#"only!(("a")); let b = !("b");"#;
/// assert!(
///     is_macro_argument(source, 7),
///     "a nested argument is detected"
/// );
/// assert!(
///     !is_macro_argument(source, 24),
///     "a negated group is not an invocation"
/// );
/// ```
#[must_use]
pub fn is_macro_argument(source: &str, offset: usize) -> bool {
    let mut groups: Vec<bool> = Vec::new();
    // The two significant tokens before the current one, oldest first.
    let mut previous: [Option<(TokenKind, &str)>; 2] = [None, None];
    let mut start = 0_usize;

    for token in tokenize(source) {
        if start >= offset {
            break;
        }
        let end = start.saturating_add(token.len);
        let text = source.get(start..end).unwrap_or_default();
        start = end;
        match token.kind {
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment { .. } => {
                continue;
            }
            TokenKind::OpenParen | TokenKind::OpenBrace | TokenKind::OpenBracket => {
                groups.push(opens_invocation(previous));
            }
            TokenKind::CloseParen | TokenKind::CloseBrace | TokenKind::CloseBracket => {
                groups.pop();
            }
            _ => {}
        }
        previous = [previous[1], Some((token.kind, text))];
    }
    groups.contains(&true)
}

/// Report whether the two preceding tokens are a macro name and its `!`.
///
/// Before the `(` of `name !(x)` the answer is `true`; before that of
/// `return !(x)` it is `false`, because `return` names no macro.
fn opens_invocation(previous: [Option<(TokenKind, &str)>; 2]) -> bool {
    let [Some((name_kind, name)), Some((TokenKind::Not, _))] = previous else {
        return false;
    };
    match name_kind {
        TokenKind::Ident => !KEYWORDS.contains(&name),
        TokenKind::RawIdent => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "macro_arguments_tests.rs"]
mod tests;
