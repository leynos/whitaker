//! Evaluate the pinned nextest default filter against concrete identities.
//!
//! The guard must show that the scoped clause excludes slow installer tests
//! while leaving an unrelated `slow_*` target in another package eligible.
//! Running `cargo nextest list` for that would compile the workspace, which the
//! workflow contracts deliberately avoid. This reader evaluates the small
//! grammar the pinned filter uses and fails loudly on anything else, so a new
//! construct cannot slip through as an unnoticed `false`.
//!
//! Only `package`, `binary` and `kind` leaves, the `not` prefix, and the `&`
//! and `|` operators are modelled. `binary` accepts an exact name or an
//! anchored literal prefix such as `/^slow_/`; a general regular expression is
//! reported as unsupported rather than guessed at.

/// One test identity as nextest's filter predicates see it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Identity<'a> {
    /// The Cargo package that owns the test.
    pub(crate) package: &'a str,
    /// The test binary name.
    pub(crate) binary: &'a str,
    /// The binary kind, such as `test` or `example`.
    pub(crate) kind: &'a str,
}

/// A filter expression or term.
///
/// A distinct type keeps the parser's helpers from passing bare strings
/// through every signature and lets each helper shorten the text once.
#[derive(Clone, Copy, Debug)]
struct Text<'a>(&'a str);

impl<'a> Text<'a> {
    /// Wrap a filter expression.
    const fn new(text: &'a str) -> Self { Self(text) }

    /// Return the text with surrounding whitespace removed.
    fn trimmed(self) -> Self { Self(self.0.trim()) }

    /// Return the wrapped text.
    const fn as_str(self) -> &'a str { self.0 }
}

/// Return whether `filter` selects `identity`.
///
/// # Errors
///
/// Returns a message when the expression uses a construct this reader does not
/// model, rather than answering `false` for a filter that was never evaluated.
pub(crate) fn selects(filter: &str, identity: Identity<'_>) -> Result<bool, String> {
    evaluate(Text::new(filter), identity)
}

/// Evaluates one expression term against an identity.
fn evaluate(expression: Text<'_>, identity: Identity<'_>) -> Result<bool, String> {
    let bare = strip_wrapping_parens(expression.trimmed());

    if let Some(alternatives) = disjunction(bare) {
        return alternatives.iter().try_fold(false, |held, alternative| {
            Ok(held || evaluate(*alternative, identity)?)
        });
    }

    if let Some(conjuncts) = conjunction(bare) {
        return conjuncts.iter().try_fold(true, |held, conjunct| {
            Ok(held && evaluate(*conjunct, identity)?)
        });
    }

    if let Some(negated) = bare.as_str().strip_prefix("not ") {
        return Ok(!evaluate(Text::new(negated), identity)?);
    }

    leaf(bare, identity)
}

/// Return the top-level `|` alternatives when the term is a disjunction.
fn disjunction(expression: Text<'_>) -> Option<Vec<Text<'_>>> {
    let parts = split_top_level(expression, '|');
    (parts.len() > 1).then_some(parts)
}

/// Return the top-level `&` conjuncts when the term is a conjunction.
fn conjunction(expression: Text<'_>) -> Option<Vec<Text<'_>>> {
    let parts = split_top_level(expression, '&');
    (parts.len() > 1).then_some(parts)
}

/// Evaluates one `operator(argument)` leaf.
fn leaf(term: Text<'_>, identity: Identity<'_>) -> Result<bool, String> {
    let text = term.as_str();
    let Some(open) = text.find('(') else {
        return Err(format!(
            "unsupported nextest filter term {text:?}: expected `operator(argument)`"
        ));
    };
    let operator = text.get(..open).unwrap_or_default().trim();
    let argument = text
        .get(open + 1..)
        .and_then(|rest| rest.strip_suffix(')'))
        .map(Text::new)
        .ok_or_else(|| format!("unsupported nextest filter term {text:?}: missing `)`"))?;

    match operator {
        "package" => Ok(identity.package == exact_name(argument)?),
        "kind" => Ok(identity.kind == exact_name(argument)?),
        "binary" => binary_matches(argument, identity.binary),
        "not" | "and" | "or" => Err(format!(
            "unsupported nextest filter operator {operator:?}; use `not `, `&`, or `|`"
        )),
        other => Err(format!("unsupported nextest filter operator {other:?}")),
    }
}

/// Return the exact name an argument denotes, rejecting matcher prefixes.
fn exact_name(argument: Text<'_>) -> Result<&str, String> {
    let text = argument.as_str();
    if text.starts_with(['~', '#', '/']) || text.contains(['*', '?', '[', '{']) {
        return Err(format!(
            "unsupported nextest matcher {text:?}; only exact names are modelled"
        ));
    }
    Ok(text.strip_prefix('=').unwrap_or(text))
}

/// Match a binary argument, supporting an anchored literal prefix regex.
fn binary_matches(argument: Text<'_>, binary: &str) -> Result<bool, String> {
    let text = argument.as_str();
    if let Some(pattern) = text
        .strip_prefix('/')
        .and_then(|rest| rest.strip_suffix('/'))
    {
        let Some(literal) = pattern.strip_prefix('^') else {
            return Err(format!(
                "unsupported nextest regex {text:?}; only an anchored literal prefix such as \
                 `/^slow_/` is modelled"
            ));
        };
        if literal.contains(['.', '*', '+', '?', '[', ']', '(', ')', '{', '}', '|', '\\']) {
            return Err(format!(
                "unsupported nextest regex {text:?}; the anchored prefix must be literal"
            ));
        }
        return Ok(binary.starts_with(literal));
    }
    Ok(binary == exact_name(argument)?)
}

/// Split `expression` on `separator` outside parentheses and regex literals.
fn split_top_level(expression: Text<'_>, separator: char) -> Vec<Text<'_>> {
    let text = expression.as_str();
    let mut parts = Vec::new();
    let mut depth: usize = 0;
    let mut in_regex = false;
    let mut start: usize = 0;

    for (index, character) in text.char_indices() {
        match character {
            '/' => in_regex = !in_regex,
            '(' if !in_regex => depth += 1,
            ')' if !in_regex => depth = depth.saturating_sub(1),
            _ if is_separator(character, separator, depth, in_regex) => {
                parts.push(Text::new(text.get(start..index).unwrap_or_default()).trimmed());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }

    parts.push(Text::new(text.get(start..).unwrap_or_default()).trimmed());
    parts
}

/// Return whether `character` separates terms at this nesting level.
const fn is_separator(character: char, separator: char, depth: usize, in_regex: bool) -> bool {
    character == separator && depth == 0 && !in_regex
}

/// Remove parentheses that enclose the whole term.
fn strip_wrapping_parens(mut term: Text<'_>) -> Text<'_> {
    while let Some(wrapped) = term
        .as_str()
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let inner = Text::new(wrapped).trimmed();
        if has_unbalanced_close(inner) {
            return term;
        }
        term = inner;
    }
    term
}

/// Return whether `inner` closes the wrapper parenthesis before its end.
fn has_unbalanced_close(inner: Text<'_>) -> bool {
    let mut depth: usize = 0;
    let mut in_regex = false;

    for character in inner.as_str().chars() {
        match character {
            _ if in_regex => in_regex = character != '/',
            '/' => in_regex = true,
            '(' => depth += 1,
            ')' if depth == 0 => return true,
            ')' => depth -= 1,
            _ => {}
        }
    }

    depth != 0
}
