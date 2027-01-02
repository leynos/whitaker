//! Written-type lowering and foreign-key rendering.
//!
//! The brain-trust lints lower a written `hir::Ty` into the compiler-free
//! [`TypeShape`] and flatten it, so the policy owns which names matter, and
//! render a foreign reference's key from the def path plus crate name rather
//! than from `def_path_str` (see [`crate_anchored_path`]). The lowering here is
//! shared by the `brain_type` driver (6.2.4) and the `brain_trait` driver
//! (6.3.3); no lint policy may depend on this module, because it links
//! `rustc_private`.

use rustc_hir as hir;
use rustc_hir::def_id::DefId;
use rustc_lint::LateContext;
use whitaker_common::SimplePath;

use super::crate_anchored_path;
use crate::decomposition::{TypeShape, flatten};

/// Lower a written `hir::Ty` into the compiler-free shape.
///
/// Only written annotations are lowered: an inferred type would need typeck
/// results, which ADR 0015 capture rule 4 keeps out of the profile.
///
/// # Examples
///
/// ```ignore
/// // Inside a late lint pass over a method declaration:
/// let types = signature_type_names(sig.decl);
/// ```
#[must_use]
pub fn lower_ty(ty: &hir::Ty<'_>) -> TypeShape { lower_ty_kind(&ty.kind) }

/// Lower one written type kind into the compiler-free shape.
///
/// This is the adapter seam the unit tests drive: a `TyKind` needs no HIR
/// session of its own, so the lowering rules can be checked without compiling
/// a fixture.
fn lower_ty_kind(kind: &hir::TyKind<'_>) -> TypeShape {
    match kind {
        hir::TyKind::Path(qpath) => lower_qpath(qpath),
        hir::TyKind::Ref(_, mut_ty) => TypeShape::Reference(Box::new(lower_ty(mut_ty.ty))),
        hir::TyKind::Slice(inner) => TypeShape::Slice(Box::new(lower_ty(inner))),
        hir::TyKind::Array(inner, _) => TypeShape::Array(Box::new(lower_ty(inner))),
        hir::TyKind::Tup(items) => TypeShape::Tuple(items.iter().map(lower_ty).collect()),
        // `!` names no reusable type (VP-T): lowering it as a primitive keeps
        // two diverging methods from being linked solely by their return type.
        hir::TyKind::Never => TypeShape::Primitive,
        _ => TypeShape::Other,
    }
}

/// Lower a written path into a named, parameter, or `Self` shape.
fn lower_qpath(qpath: &hir::QPath<'_>) -> TypeShape {
    match qpath {
        hir::QPath::Resolved(_, path) => lower_resolved(path),
        hir::QPath::TypeRelative(_, segment) => TypeShape::Named {
            segment: segment.ident.name.to_string(),
            args: lower_args(segment.args),
        },
    }
}

/// Lower a resolved path, distinguishing `Self`, type parameters and named
/// types by the resolution the compiler recorded.
fn lower_resolved(path: &hir::Path<'_>) -> TypeShape {
    match path.res {
        hir::def::Res::SelfTyParam { .. } | hir::def::Res::SelfTyAlias { .. } => {
            TypeShape::SelfType
        }
        hir::def::Res::Def(hir::def::DefKind::TyParam, _) => TypeShape::Param,
        hir::def::Res::PrimTy(_) => TypeShape::Primitive,
        _ => {
            let Some(segment) = path.segments.last() else {
                return TypeShape::Other;
            };
            TypeShape::Named {
                segment: segment.ident.name.to_string(),
                args: lower_args(segment.args),
            }
        }
    }
}

/// Lower the written type arguments of a path, skipping lifetimes, const
/// arguments and inferred arguments.
fn lower_args(written: Option<&hir::GenericArgs<'_>>) -> Vec<TypeShape> {
    let Some(args) = written else {
        return Vec::new();
    };
    args.args
        .iter()
        .filter_map(|arg| match arg {
            // A generic argument is written in an ambiguous position, so its
            // `Ty` carries the `AmbigArg` parameter. rustc's own accessor
            // converts it, which is what `lower_ty` needs.
            hir::GenericArg::Type(ty) => Some(lower_ty(ty.as_unambig_ty())),
            hir::GenericArg::Lifetime(_)
            | hir::GenericArg::Const(_)
            | hir::GenericArg::Infer(_) => None,
        })
        .collect()
}

/// Flatten a written type into the names the profile records.
///
/// # Examples
///
/// ```ignore
/// // Inside a late lint pass, for a `let` binding's written annotation:
/// let names = flatten_written_type(annotation);
/// ```
#[must_use]
pub fn flatten_written_type(ty: &hir::Ty<'_>) -> Vec<String> {
    let mut names = Vec::new();
    flatten(&lower_ty(ty), &mut names);
    names
}

/// Collect the flattened parameter and written return types of a declaration.
///
/// `FnRetTy::DefaultReturn` is `()`, which names nothing, so it records nothing.
/// Every method, bodied or not, takes its signature features from here (ADR
/// 0015 capture rule 4), so a required trait method's profile is reached by
/// the same path a default method's is.
///
/// # Examples
///
/// ```ignore
/// // Inside a late lint pass, for a trait item's or impl item's declaration:
/// let declaration = MethodDeclaration::new(name, has_body, signature_type_names(sig.decl));
/// ```
#[must_use]
pub fn signature_type_names(decl: &hir::FnDecl<'_>) -> Vec<String> {
    let mut names = Vec::new();
    for input in decl.inputs {
        flatten(&lower_ty(input), &mut names);
    }
    if let hir::FnRetTy::Return(return_ty) = decl.output {
        flatten(&lower_ty(return_ty), &mut names);
    }
    names
}

/// Render a def id's crate-anchored key for foreign-reach accounting.
///
/// The key is the joined segments of [`crate_anchored_path`], so a reference in
/// another crate is never rendered through `def_path_str` with a local `crate`
/// root.
///
/// # Examples
///
/// ```ignore
/// // Inside a late lint pass, for a resolved foreign item:
/// let key = anchored_key(cx, def_id);
/// ```
#[must_use]
pub fn anchored_key(cx: &LateContext<'_>, def_id: DefId) -> String {
    let path: SimplePath = crate_anchored_path(cx, def_id);
    path.segments().join("::")
}

#[cfg(test)]
mod tests {
    //! Unit tests for the written-type lowering rules.

    use rustc_hir as hir;

    use super::lower_ty_kind;
    use crate::decomposition::{TypeShape, flatten};

    /// Check the never type lowers to a primitive and records no name.
    #[test]
    fn never_type_is_primitive_and_names_nothing() {
        let shape = lower_ty_kind(&hir::TyKind::Never);
        assert_eq!(
            shape,
            TypeShape::Primitive,
            "`!` must lower to a primitive so it is not a decomposition feature"
        );
        let mut names = Vec::new();
        flatten(&shape, &mut names);
        assert!(
            names.is_empty(),
            "`!` must contribute no feature name, got {names:?}"
        );
    }
}
