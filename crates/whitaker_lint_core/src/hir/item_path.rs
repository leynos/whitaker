//! Crate-anchored def-path rendering shared across Whitaker lints.
//!
//! `TyCtxt::def_path_str` renders the local crate root as the keyword `crate`
//! rather than the crate name, and constructing trimmed paths without emitting
//! a diagnostic is an internal compiler error at session end. Configuration
//! entries such as `excluded_paths` are written against the crate's real name,
//! so the path is assembled here from `crate_name` plus the named def-path
//! segments. Unnamed segments (such as `impl` blocks or closures) carry no
//! module identity and are skipped.

use rustc_hir::def_id::DefId;
use rustc_lint::LateContext;
use whitaker_common::SimplePath;

/// Resolve the crate-anchored path of `def_id`.
///
/// The result is anchored at the crate identifier (for example
/// `my_app::legacy_io::reader`), matching the convention used by
/// `excluded_paths` entries. No trimmed path is constructed, so no diagnostic
/// is required and none is emitted.
///
/// # Examples
///
/// ```ignore
/// // Inside a late lint pass, for the enclosing item of a detected usage:
/// let path = crate_anchored_path(cx, cx.tcx.hir_get_parent_item(hir_id).to_def_id());
/// assert!(path.segments().first().is_some_and(|name| !name.is_empty()));
/// ```
#[must_use]
pub fn crate_anchored_path(cx: &LateContext<'_>, def_id: DefId) -> SimplePath {
    let def_path = cx.tcx.def_path(def_id);
    let mut segments = Vec::with_capacity(def_path.data.len() + 1);
    segments.push(cx.tcx.crate_name(def_id.krate).to_string());
    segments.extend(
        def_path
            .data
            .iter()
            .filter_map(|segment| segment.data.get_opt_name())
            .map(|name| name.to_string()),
    );
    SimplePath::new(segments)
}
