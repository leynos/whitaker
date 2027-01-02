//! A compiler-free shape for written type annotations.
//!
//! The adapter lowers a written `hir::Ty` (or a `let` binding's written type)
//! into [`TypeShape`]; the pure [`flatten`] then records the last segment of
//! every named node. Lowering the type once, in a compiler-free form, keeps the
//! lint policies testable and keeps the adapter to a mechanical translation.

/// A written type annotation reduced to the shape decomposition advice needs.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::decomposition::TypeShape;
///
/// let shape = TypeShape::Reference(Box::new(TypeShape::Named {
///     segment: String::from("PathBuf"),
///     args: Vec::new(),
/// }));
/// assert_eq!(
///     shape,
///     TypeShape::Reference(Box::new(TypeShape::Named {
///         segment: String::from("PathBuf"),
///         args: Vec::new(),
///     })),
///     "a reference keeps its inner named type"
/// );
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeShape {
    /// A named type, such as `TokenStream` or `Vec<u8>`.
    Named {
        /// The last path segment, which is the name a reader recognizes.
        segment: String,
        /// The written generic arguments.
        args: Vec<Self>,
    },
    /// A primitive such as `u32`, which names no reusable type.
    Primitive,
    /// The `Self` keyword.
    SelfType,
    /// A generic parameter such as `T`.
    Param,
    /// A shared or mutable reference.
    Reference(Box<Self>),
    /// A slice.
    Slice(Box<Self>),
    /// An array.
    Array(Box<Self>),
    /// A tuple.
    Tuple(Vec<Self>),
    /// Any other written type: function pointers, inferred types, macros.
    Other,
}

/// Record the name of every named type in `shape` into `names`.
///
/// `Primitive`, `SelfType`, `Param` and `Other` record nothing: none of them
/// names a type a reader could reuse, and recording a parameter would cluster
/// unrelated methods together on `T` alone.
///
/// # Examples
///
/// ```
/// use whitaker_lint_core::decomposition::{TypeShape, flatten};
///
/// let shape = TypeShape::Tuple(vec![
///     TypeShape::Named {
///         segment: String::from("Token"),
///         args: Vec::new(),
///     },
///     TypeShape::Param,
///     TypeShape::Primitive,
/// ]);
/// let mut names = Vec::new();
/// flatten(&shape, &mut names);
/// assert_eq!(
///     names,
///     vec![String::from("Token")],
///     "only the named variant contributes a name"
/// );
/// ```
pub fn flatten(shape: &TypeShape, names: &mut Vec<String>) {
    match shape {
        TypeShape::Named { segment, args } => {
            if !segment.is_empty() {
                names.push(segment.clone());
            }
            for arg in args {
                flatten(arg, names);
            }
        }
        TypeShape::Reference(inner) | TypeShape::Slice(inner) | TypeShape::Array(inner) => {
            flatten(inner, names);
        }
        TypeShape::Tuple(items) => {
            for item in items {
                flatten(item, names);
            }
        }
        TypeShape::Primitive | TypeShape::SelfType | TypeShape::Param | TypeShape::Other => {}
    }
}

#[cfg(test)]
#[path = "tests/type_shape.rs"]
mod tests;
