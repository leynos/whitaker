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

/// Return whether `filter` selects `identity`.
///
/// # Errors
///
/// Returns a message when the expression uses a construct this reader does not
/// model, rather than answering `false` for a filter that was never evaluated.
pub(crate) fn selects(filter: &str, identity: Identity<'_>) -> Result<bool, String> {
    evaluate(filter, identity)
}

/// Evaluates one expression term against an identity.
fn evaluate(expression: &str, identity: Identity<'_>) -> Result<bool, String> {
    let bare = strip_wrapping_parens(expression.trim());

    if let Some(alternatives) = disjunction(bare) {
        return alternatives.iter().try_fold(false, |held, alternative| {
            Ok(held || evaluate(alternative, identity)?)
        });
    }

    if let Some(conjuncts) = conjunction(bare) {
        return conjuncts.iter().try_fold(true, |held, conjunct| {
            Ok(held && evaluate(conjunct, identity)?)
        });
    }

    if let Some(negated) = bare.strip_prefix("not ") {
        return Ok(!evaluate(negated, identity)?);
    }

    leaf(bare, identity)
}

/// Return the top-level `|` alternatives when the term is a disjunction.
fn disjunction(expression: &str) -> Option<Vec<&str>> {
    let parts = split_top_level(expression, '|');
    (parts.len() > 1).then_some(parts)
}

/// Return the top-level `&` conjuncts when the term is a conjunction.
fn conjunction(expression: &str) -> Option<Vec<&str>> {
    let parts = split_top_level(expression, '&');
    (parts.len() > 1).then_some(parts)
}

/// Evaluates one `operator(argument)` leaf.
fn leaf(term: &str, identity: Identity<'_>) -> Result<bool, String> {
    let Some(open) = term.find('(') else {
        return Err(format!(
            "unsupported nextest filter term {term:?}: expected `operator(argument)`"
        ));
    };
    let operator = term.get(..open).unwrap_or_default().trim();
    let argument = term
        .get(open + 1..)
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or_else(|| format!("unsupported nextest filter term {term:?}: missing `)`"))?;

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
fn exact_name(argument: &str) -> Result<&str, String> {
    if argument.starts_with(['~', '#', '/']) || argument.contains(['*', '?', '[', '{']) {
        return Err(format!(
            "unsupported nextest matcher {argument:?}; only exact names are modelled"
        ));
    }
    Ok(argument.strip_prefix('=').unwrap_or(argument))
}

/// Match a binary argument, supporting an anchored literal prefix regex.
fn binary_matches(argument: &str, binary: &str) -> Result<bool, String> {
    if let Some(pattern) = argument
        .strip_prefix('/')
        .and_then(|rest| rest.strip_suffix('/'))
    {
        let Some(literal) = pattern.strip_prefix('^') else {
            return Err(format!(
                "unsupported nextest regex {argument:?}; only an anchored literal prefix such as \
                 `/^slow_/` is modelled"
            ));
        };
        if literal.contains(['.', '*', '+', '?', '[', ']', '(', ')', '{', '}', '|', '\\']) {
            return Err(format!(
                "unsupported nextest regex {argument:?}; the anchored prefix must be literal"
            ));
        }
        return Ok(binary.starts_with(literal));
    }
    Ok(binary == exact_name(argument)?)
}

/// Split `expression` on `separator` outside parentheses and regex literals.
fn split_top_level(expression: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth: usize = 0;
    let mut in_regex = false;
    let mut start: usize = 0;

    for (index, character) in expression.char_indices() {
        match character {
            '/' => in_regex = !in_regex,
            '(' if !in_regex => depth += 1,
            ')' if !in_regex => depth = depth.saturating_sub(1),
            _ if is_separator(character, separator, depth, in_regex) => {
                parts.push(expression.get(start..index).unwrap_or_default().trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }

    parts.push(expression.get(start..).unwrap_or_default().trim());
    parts
}

/// Return whether `character` separates terms at this nesting level.
const fn is_separator(character: char, separator: char, depth: usize, in_regex: bool) -> bool {
    character == separator && depth == 0 && !in_regex
}

/// Remove parentheses that enclose the whole term.
fn strip_wrapping_parens(mut term: &str) -> &str {
    while let Some(inner) = term
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let inner_trimmed = inner.trim();
        if has_unbalanced_close(inner_trimmed) {
            return term;
        }
        term = inner_trimmed;
    }
    term
}

/// Return whether `inner` closes the wrapper parenthesis before its end.
fn has_unbalanced_close(inner: &str) -> bool {
    let mut depth: usize = 0;
    let mut in_regex = false;
    for character in inner.chars() {
        match character {
            '/' => in_regex = !in_regex,
            '(' if !in_regex => depth += 1,
            ')' if !in_regex => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    depth != 0
}
