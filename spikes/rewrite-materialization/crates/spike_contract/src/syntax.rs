//! The syntactic units a recipe may claim a capture denotes.
//!
//! The vocabulary is defined in Rust Reference grammar terms, not in terms of
//! either candidate library's node kinds. That is deliberate: if the contract
//! said "a tree-sitter `let_declaration`", the shared interface would already
//! have chosen one backend. The extent rules — exactly which bytes a captured
//! unit covers — live in the spike README, because they are the part reviewers
//! and fixture authors actually need to apply.

use serde::{Deserialize, Serialize};

/// A syntactic unit a capture may denote.
///
/// Extents follow the Rust Reference's grammar. A statement owns its leading
/// indentation and its trailing newline so that deleting it leaves no orphaned
/// whitespace; an expression owns no surrounding trivia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedSyntax {
    /// A `let` statement, including its semicolon and trailing newline.
    LetStatement,
    /// An expression statement, including its semicolon and trailing newline.
    ExpressionStatement,
    /// The value expression at the end of a block, without a semicolon.
    TailExpression,
    /// A path expression such as `config.name`.
    PathExpression,
    /// A method-call expression such as `config.name.clone()`.
    MethodCallExpression,
    /// A field-access expression such as `config.name`.
    FieldExpression,
    /// One argument of a call expression, without the surrounding commas.
    CallArgument,
    /// The type of one function parameter, without the parameter's name.
    FunctionParameterType,
    /// Any expression, used where the recipe does not need a narrower claim.
    Expression,
}

impl ExpectedSyntax {
    /// Return the wire spelling used in manifests and diagnostics.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::LetStatement => "let_statement",
            Self::ExpressionStatement => "expression_statement",
            Self::TailExpression => "tail_expression",
            Self::PathExpression => "path_expression",
            Self::MethodCallExpression => "method_call_expression",
            Self::FieldExpression => "field_expression",
            Self::CallArgument => "call_argument",
            Self::FunctionParameterType => "function_parameter_type",
            Self::Expression => "expression",
        }
    }

    /// Return whether this unit is a statement and so owns its newline.
    #[must_use]
    pub const fn is_statement(&self) -> bool {
        matches!(self, Self::LetStatement | Self::ExpressionStatement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unit_has_a_distinct_wire_name() {
        let units = [
            ExpectedSyntax::LetStatement,
            ExpectedSyntax::ExpressionStatement,
            ExpectedSyntax::TailExpression,
            ExpectedSyntax::PathExpression,
            ExpectedSyntax::MethodCallExpression,
            ExpectedSyntax::FieldExpression,
            ExpectedSyntax::CallArgument,
            ExpectedSyntax::FunctionParameterType,
            ExpectedSyntax::Expression,
        ];
        let mut names: Vec<&str> = units.iter().map(ExpectedSyntax::as_str).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            units.len(),
            "every unit must have its own wire name, got {names:?}"
        );
    }

    #[test]
    fn only_statements_own_a_newline() {
        assert!(
            ExpectedSyntax::LetStatement.is_statement(),
            "a let statement owns its newline"
        );
        assert!(
            ExpectedSyntax::ExpressionStatement.is_statement(),
            "an expression statement owns its newline"
        );
        assert!(
            !ExpectedSyntax::TailExpression.is_statement(),
            "a tail expression is not terminated by a semicolon"
        );
        assert!(
            !ExpectedSyntax::CallArgument.is_statement(),
            "a call argument owns no trailing newline"
        );
    }
}
