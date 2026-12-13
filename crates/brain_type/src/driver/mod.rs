//! rustc-backed driver for the `brain_type` lint.
//!
//! The driver has two phases (ADR 0015 capture rule 3). Phase one runs during
//! `check_item` and records only cheap scalars. `check_crate_post` then
//! finalizes: the policy's gate selects the subjects worth capturing, the
//! adapter walks their bodies, and the policy decides reportability and advice.
//! Every decision lives in [`crate::policy`]; this module is the adapter.

use std::collections::BTreeMap;

use rustc_hir as hir;
use rustc_hir::def_id::LocalDefId;
use rustc_lint::{LateContext, LateLintPass};
use tracing::warn;
use whitaker_common::{Localizer, get_localizer_for_lint};
use whitaker_lint_core::{SharedConfig, path_exclusion::bounded_entry};

use crate::policy::{BrainTypeConfig, BrainTypeSettings, SubjectAccumulator};

mod emit;
mod paths;
mod phase_one;
mod walker;

/// Lint name used for `dylint.toml` lookups and log targets.
pub(crate) const LINT_NAME: &str = crate::policy::LINT_NAME;

mod declaration {
    //! Provides the public Dylint registration for this lint.
    //!
    //! `dylint_linting::impl_late_lint!` expands to undocumented public
    //! registration items, so its expansion is scoped to this private module
    //! and only the documented lint static is re-exported.
    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no documentable source location"
    )]

    use super::BrainType;

    dylint_linting::impl_late_lint! {
        /// Reports a type whose aggregate method complexity, brain method, and
        /// cohesion signals show it has accreted too much behaviour.
        pub BRAIN_TYPE,
        Warn,
        "types should not accrete unrelated behaviour across their methods",
        BrainType::default()
    }
}

pub use declaration::BRAIN_TYPE;

/// Lint pass enforcing the `brain_type` policy.
#[derive(Default)]
pub struct BrainType {
    accumulator: SubjectAccumulator<hir::HirId>,
    declarations: BTreeMap<u32, LocalDefId>,
    settings: Option<BrainTypeSettings>,
    localizer: Option<Localizer>,
}

impl BrainType {
    /// Resolve the run's configuration and localizer.
    fn prepare(&mut self) {
        let settings = load_configuration().into_settings();
        for entry in &settings.exclusions.rejected {
            warn_rejected_path(entry);
        }
        let shared = SharedConfig::load();
        self.localizer = Some(get_localizer_for_lint(LINT_NAME, shared.locale()));
        self.settings = Some(settings);
    }
}

/// Read the `[brain_type]` table, falling back to the defaults.
///
/// A parse failure is reported and the defaults are used, matching every other
/// shipped Whitaker lint. Falling back rather than panicking keeps a typo in a
/// consumer's `dylint.toml` from turning into a compiler error, but the warning
/// must be visible: silently replacing a rejected table with defaults can
/// change which findings the lint reports without any diagnostic to the user.
fn load_configuration() -> BrainTypeConfig {
    match dylint_linting::config::<BrainTypeConfig>(LINT_NAME) {
        Ok(Some(config)) => config,
        Ok(None) => BrainTypeConfig::default(),
        Err(error) => {
            warn!(
                target: LINT_NAME,
                error = %error,
                "failed to parse configuration; using defaults"
            );
            BrainTypeConfig::default()
        }
    }
}

/// Surface a malformed `excluded_paths` entry under this lint's log target.
fn warn_rejected_path(entry: &str) {
    warn!(
        target: LINT_NAME,
        entry = %bounded_entry(entry),
        "ignoring malformed `excluded_paths` entry"
    );
}

impl<'tcx> LateLintPass<'tcx> for BrainType {
    /// Start each crate from clean state and resolve this run's configuration.
    fn check_crate(&mut self, _cx: &LateContext<'tcx>) {
        // Lifecycle rule 4: every callback starts from clean state.
        self.accumulator = SubjectAccumulator::new();
        self.declarations.clear();
        self.prepare();
    }

    /// Record the declaration's cheap scalars and keep its handle for phase two.
    fn check_item(&mut self, cx: &LateContext<'tcx>, item: &'tcx hir::Item<'tcx>) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let mut phase_one = phase_one::PhaseOne {
            accumulator: &mut self.accumulator,
            settings,
            crate_name: cx
                .tcx
                .crate_name(rustc_hir::def_id::LOCAL_CRATE)
                .to_string(),
        };
        phase_one.visit_item(cx, item);
        self.declarations.extend(declarations_of(item));
    }

    /// Finalize: capture each admitted subject and emit the policy's findings.
    fn check_crate_post(&mut self, cx: &LateContext<'tcx>) {
        let (Some(settings), Some(localizer)) = (self.settings.take(), self.localizer.take())
        else {
            return;
        };
        let accumulator = std::mem::take(&mut self.accumulator);
        let mut capture = walker::HirDeepCapture {
            cx,
            declarations: &self.declarations,
        };
        let findings = accumulator.finalize(&settings, &mut capture);
        for finding in findings.findings() {
            emit::emit(cx, finding, &localizer);
        }
        self.declarations.clear();
    }
}

/// Collect the `LocalDefId` phase two needs for each item phase one recorded.
///
/// Recording them beside the accumulator keeps the phase-one scalars free of
/// compiler handles while still satisfying capture rule 3's retrieval clause by
/// recorded identity.
fn declarations_of(item: &hir::Item<'_>) -> impl Iterator<Item = (u32, LocalDefId)> {
    let declaration = match item.kind {
        hir::ItemKind::Struct(..) | hir::ItemKind::Enum(..) | hir::ItemKind::Union(..) => {
            Some(item.owner_id.def_id)
        }
        _ => None,
    };
    let methods = match item.kind {
        hir::ItemKind::Impl(impl_block) => impl_block
            .items
            .iter()
            .map(|item_ref| item_ref.owner_id.def_id)
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    declaration
        .into_iter()
        .chain(methods)
        .map(|def_id| (def_id.local_def_index.as_u32(), def_id))
}
