//! Cases for telling a macro argument from other delimited source.

use rstest::rstest;

use super::is_macro_argument;

/// Check macro-argument detection at the position each case marks with `@`.
#[rstest]
#[case::parentheses(r#"m!(@"a")"#, true)]
#[case::brackets(r#"m![@"a"]"#, true)]
#[case::braces(r#"m! { @"a" }"#, true)]
#[case::path(r#"a::b::m!(@"a")"#, true)]
#[case::raw_name(r#"r#try!(@"a")"#, true)]
#[case::nested_group(r#"m!(f(x, [@"a"]))"#, true)]
#[case::comment_between(r#"m! /* why */ (@"a")"#, true)]
#[case::call(r#"f(@"a")"#, false)]
#[case::after_invocation(r#"m!("b"); f(@"a")"#, false)]
#[case::negated_group(r#"x = !(@"a" == y)"#, false)]
#[case::keyword_negation(r#"return !(@"a" == y)"#, false)]
#[case::inequality(r#"x != (@"a")"#, false)]
#[case::inner_attribute(r#"#![doc(@"a")]"#, false)]
#[case::definition_body(r#"macro_rules! m { () => { @"a" } }"#, false)]
#[case::bang_in_a_string(r#"f("m!(", @"a")"#, false)]
fn reports_macro_arguments(#[case] marked: &str, #[case] expected: bool) {
    let offset = marked.find('@').expect("each case marks a position");
    let source = marked.replacen('@', "", 1);
    assert_eq!(is_macro_argument(&source, offset), expected, "{marked}");
}
