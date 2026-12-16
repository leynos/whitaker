//! Tests for `TypeShape` and `flatten`.

use proptest::prelude::*;
use rstest::rstest;

use super::{TypeShape, flatten};

/// Build a named type with no generic arguments.
fn named(segment: &str) -> TypeShape {
    TypeShape::Named {
        segment: segment.to_owned(),
        args: Vec::new(),
    }
}

/// Flatten `shape` into the names it records.
fn flatten_names(shape: &TypeShape) -> Vec<String> {
    let mut names = Vec::new();
    flatten(shape, &mut names);
    names
}

/// Check `flatten` records named segments and ignores the rest.
#[rstest]
#[case::named(named("TokenStream"), vec!["TokenStream"])]
#[case::empty_segment_with_child(
    TypeShape::Named {
        segment: String::new(),
        args: vec![named("Token")],
    },
    vec!["Token"],
)]
#[case::primitive(TypeShape::Primitive, vec![])]
#[case::self_type(TypeShape::SelfType, vec![])]
#[case::param(TypeShape::Param, vec![])]
#[case::other(TypeShape::Other, vec![])]
#[case::reference(TypeShape::Reference(Box::new(named("PathBuf"))), vec!["PathBuf"])]
#[case::slice(TypeShape::Slice(Box::new(named("u8"))), vec!["u8"])]
#[case::array(TypeShape::Array(Box::new(named("Item"))), vec!["Item"])]
#[case::tuple(
    TypeShape::Tuple(vec![named("Token"), TypeShape::Param, TypeShape::Primitive]),
    vec!["Token"],
)]
#[case::generic_args(
    TypeShape::Named {
        segment: String::from("Vec"),
        args: vec![named("Token")],
    },
    vec!["Vec", "Token"],
)]
#[case::nested_generics(
    TypeShape::Reference(Box::new(TypeShape::Named {
        segment: String::from("Option"),
        args: vec![TypeShape::Named {
            segment: String::from("PathBuf"),
            args: Vec::new(),
        }],
    })),
    vec!["Option", "PathBuf"],
)]
fn flatten_records_named_segments_only(#[case] shape: TypeShape, #[case] expected: Vec<&str>) {
    assert_eq!(
        flatten_names(&shape),
        expected,
        "flatten({shape:?}) should record {expected:?}"
    );
}

/// Check an empty segment is not recorded.
#[test]
fn an_empty_segment_is_not_recorded() {
    assert!(
        flatten_names(&named("")).is_empty(),
        "an empty name would cluster unrelated methods on nothing"
    );
}

/// Generate an arbitrary type shape.
fn arb_shape() -> impl Strategy<Value = TypeShape> {
    let leaf = prop_oneof![
        Just(TypeShape::Primitive),
        Just(TypeShape::SelfType),
        Just(TypeShape::Param),
        Just(TypeShape::Other),
        "[A-Z][a-z]{0,6}".prop_map(|segment| named(&segment)),
    ];
    leaf.prop_recursive(4, 32, 4, |inner| {
        prop_oneof![
            inner
                .clone()
                .prop_map(|s| TypeShape::Reference(Box::new(s))),
            inner.clone().prop_map(|s| TypeShape::Slice(Box::new(s))),
            inner.clone().prop_map(|s| TypeShape::Array(Box::new(s))),
            prop::collection::vec(inner.clone(), 0..=3).prop_map(TypeShape::Tuple),
            ("[A-Z][a-z]{0,6}", prop::collection::vec(inner, 0..=3),)
                .prop_map(|(segment, args)| TypeShape::Named { segment, args }),
        ]
    })
}

proptest! {
    /// No recorded name comes from a non-naming variant.
    ///
    /// `Primitive`, `SelfType`, `Param` and `Other` contribute nothing at all,
    /// so a shape built only from those must flatten to an empty list. This is
    /// the contract that keeps unrelated methods from clustering on `T`, stated
    /// over the variants rather than over generated spellings — an earlier
    /// version asserted no name *equalled* `Self` or `T`, which the generator
    /// could produce legitimately as a `Named` segment.
    #[test]
    fn non_naming_variants_record_nothing(
        items in prop::collection::vec(
            prop_oneof![
                Just(TypeShape::Primitive),
                Just(TypeShape::SelfType),
                Just(TypeShape::Param),
                Just(TypeShape::Other),
            ],
            0..=6,
        ),
    ) {
        let shape = TypeShape::Tuple(items);
        prop_assert!(
            flatten_names(&shape).is_empty(),
            "non-naming variants must record nothing, got {:?}",
            flatten_names(&shape),
        );
    }

    /// Check every recorded name appears in the shape's own segment list.
    #[test]
    fn recorded_names_come_from_the_shape(shape in arb_shape()) {
        /// Collect every segment of `shape` into `out`.
        fn segments(shape: &TypeShape, out: &mut Vec<String>) {
            match shape {
                TypeShape::Named { segment, args } => {
                    out.push(segment.clone());
                    for arg in args {
                        segments(arg, out);
                    }
                }
                TypeShape::Reference(inner)
                | TypeShape::Slice(inner)
                | TypeShape::Array(inner) => segments(inner, out),
                TypeShape::Tuple(items) => {
                    for item in items {
                        segments(item, out);
                    }
                }
                TypeShape::Primitive
                | TypeShape::SelfType
                | TypeShape::Param
                | TypeShape::Other => {}
            }
        }

        let mut expected = Vec::new();
        segments(&shape, &mut expected);
        let filtered: Vec<String> = expected.into_iter().filter(|s| !s.is_empty()).collect();
        prop_assert_eq!(
            flatten_names(&shape),
            filtered,
            "flattening must match the filtered segment list",
        );
    }
}
