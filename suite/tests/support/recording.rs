//! A suite registry that records what the suite asked it to register.
//!
//! rustc keeps `LintStore`'s pass lists private, so a test cannot count the
//! passes in a store. The suite registers through `SuiteRegistry`, and this
//! registry both forwards each call to a real store and records it.
//!
//! The store keys its lints by interned symbols, so every call into it runs
//! inside the registry's own `SessionGlobals`. They live as long as the
//! registry does, which keeps a symbol the store holds valid across the
//! separate steps of a scenario.

use std::ops::Deref;

use rustc_lint::{Lint, LintStore};
use rustc_span::{SessionGlobals, edition::DEFAULT_EDITION, set_session_globals_then};
use whitaker_suite::{ExperimentalPass, PassKind, SuiteRegistry};

/// One experimental pass the suite registered.
pub struct RecordedPass {
    pub kind: PassKind,
    /// The lints the pass declares, from a default instance of its type.
    pub declared_lints: Vec<String>,
}

/// A real store plus a record of the registrations made through it.
pub struct RecordingRegistry {
    globals: SessionGlobals,
    store: LintStore,
    fused_passes: usize,
    experimental: Vec<RecordedPass>,
}

impl RecordingRegistry {
    pub fn new() -> Self {
        Self {
            globals: SessionGlobals::new(DEFAULT_EDITION, &[], None),
            store: LintStore::new(),
            fused_passes: 0,
            experimental: Vec::new(),
        }
    }

    /// How many passes of `kind` were registered, the fused pass included.
    pub fn pass_count(&self, kind: PassKind) -> usize {
        let fused = if kind == PassKind::Late {
            self.fused_passes
        } else {
            0
        };
        fused + self.experimental_of(kind).count()
    }

    /// The lints declared by the experimental passes of `kind`.
    pub fn declared_by(&self, kind: PassKind) -> Vec<String> {
        self.experimental_of(kind)
            .flat_map(|pass| pass.declared_lints.iter().cloned())
            .collect()
    }

    fn experimental_of(&self, kind: PassKind) -> impl Iterator<Item = &RecordedPass> {
        self.experimental
            .iter()
            .filter(move |pass| pass.kind == kind)
    }
}

impl Deref for RecordingRegistry {
    type Target = LintStore;

    fn deref(&self) -> &LintStore { &self.store }
}

impl SuiteRegistry for RecordingRegistry {
    fn declare_lints(&mut self, lints: &[&'static Lint]) {
        let Self { globals, store, .. } = self;
        set_session_globals_then(globals, || store.declare_lints(lints));
    }

    fn register_fused_pass(&mut self) {
        self.fused_passes += 1;
        let Self { globals, store, .. } = self;
        set_session_globals_then(globals, || store.register_fused_pass());
    }

    fn register_experimental(&mut self, pass: &ExperimentalPass) {
        self.experimental.push(RecordedPass {
            kind: pass.kind,
            declared_lints: (pass.declared_lints)(),
        });
        let Self { globals, store, .. } = self;
        set_session_globals_then(globals, || store.register_experimental(pass));
    }
}
