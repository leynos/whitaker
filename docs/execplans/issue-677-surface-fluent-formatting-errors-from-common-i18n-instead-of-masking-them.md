# Surface Fluent formatting errors from `common::i18n`

This ExecPlan is a living document. Keep `Constraints`, `Tolerances`, `Risks`,
`Progress`, `Surprises & Discoveries`, `Decision Log`, and
`Outcomes & Retrospective` current as work proceeds.

Status: IMPLEMENTATION COMPLETE; REMEDIATION IN PROGRESS (2026-12-13).
Milestones M1-M3 are implemented in pull request
[#717](https://github.com/leynos/whitaker/pull/717). Hosted `linux-full`,
`coverage-check`, `windows-compat`, Kani/Verus, CodeScene, Gecko and packaging
checks passed on the previous head. The original-issue and ExecPlan assessments
found production observability and parity-guard gaps, which this revision
repairs. The repository baseline is `c0336f10f3f000c99d78ce98a4c7358b7eeb4d08`.

Issue: [leynos/whitaker#677](https://github.com/leynos/whitaker/issues/677)

Lody session:
<https://lody.ai/leynos/sessions/c572adbd-8235-4463-beeb-dc7775cdef22>

## Purpose / big picture

`common::i18n::Localizer` currently hides Fluent formatting failures. A broken
translation that refers to an argument the caller did not supply either falls
through to the next locale and finally `en-GB`, so the user silently receives
English, or, when every locale fails, the lookup returns `None` and
`I18nError::MissingMessage` claims the key does not exist though it does.

After this change, a formatting failure is a first-class outcome. Callers can
distinguish an absent key from a key whose arguments do not fit it, the error
names the offending variable, and a formatting failure in a requested or
secondary locale is observable through a warning and, for the safe helpers,
through the caller-supplied bug reporter even when the `en-GB` fallback
produces usable text.

## Conformance basis

- Issue: [leynos/whitaker#677](https://github.com/leynos/whitaker/issues/677).
- The issue's CodeRabbit coding plan, tasks 1-3, reproduced in the pull
  request description.
- `fluent-templates` 0.15.1, `src/loader/shared.rs` and
  `src/loader/static_loader.rs`, as resolved in `Cargo.lock`.
- `fluent-bundle` 0.16.0, the release `fluent-templates` 0.15.1 embeds.
- [ADR 0015](../adrs/adr-0015-brain-trust-lint-driver-interfaces.md), which
  records that `log` is inert inside a Dylint cdylib.
- [Whitaker Dylint suite design](../whitaker-dylint-suite-design.md) and
  [translator's guide](../translators-guide.md).
- Repository baseline commit
  `c0336f10f3f000c99d78ce98a4c7358b7eeb4d08`.

## Context and orientation

`whitaker-common` owns the embedded Fluent catalogues under
`common/locales/<tag>/<lint>.ftl`. Before this change, `common/src/i18n/mod.rs`
declared a static loader; `loader.rs` mapped lookups onto `fluent-templates`;
`locales.rs` enumerated the bundles; and `helpers.rs` wraps resolution with
deterministic fallbacks and a bug reporter.

The replaced `static_loader!` used `try_lookup_complete`, which discarded each
locale's `LookupError` and returned `None` only when every locale failed. That
single `Option` erased both the locale that failed and the
`fluent_bundle::FluentError` list that named the variable.

The replacement is a project-owned registry of resource-owning concurrent
`FluentBundle`s generated from a build-time manifest. It keeps the public
`Localizer` signatures and clean-path output unchanged, adds an error-aware
lookup with an observer, and leaves `fluent-templates` as a dev-dependency for
the parity suite's independent reference loader.

## Constraints

- Public `Localizer` method signatures and clean-path output must not change.
- `MissingMessage` keeps its fields and display text; it means the key is
  absent from every attempted locale.
- The four public message and attribute methods must return the new
  `I18nError::Format` when formatting fails and no candidate is clean.
- A formatting failure in a secondary locale must be observable even when
  `en-GB` succeeds.
- The safe helpers must call the `FnOnce` reporter at most once.
- No argument values may appear in warnings or reports.
- The loader remains distribution-safe: no patched or forked dependency.
- No source file exceeds 400 lines.
- All comments and documentation use en-GB-oxendict spelling.
- `fluent-templates` may become a dev-dependency only if no non-test code uses
  it after the conversion.

## Tolerances (exception triggers)

- Stop and escalate if `fluent-bundle` 0.16 cannot provide a `Sync` bundle that
  reproduces the static loader's output byte for byte.
- Stop and escalate if the build script cannot model the shipped locale layout
  without excluding a real directory or file.
- Stop and escalate if the differential parity test shows a rendering
  difference that is not explained by a documented exception.
- Stop and escalate if the safe-helper observer requires a change to the
  `BundleLookup` trait or to `diagnostics.rs` signatures.
- The implementation is expected to stay below 2,100 net lines across code,
  configuration, and documentation, excluding this ExecPlan. The estimate rose
  from 1,200 to 1,800 when the survey showed that the 400-line file cap and the
  required regression, parity, and packaging suites force several new module
  files. It rose again to 2,100 when the assessment required every production
  lint driver to route reports to a rustc-warning adapter: that one seam
  touches the twelve catalogue-backed drivers, each with a tested
  `report_bug` closure, and cannot
  be reduced without abandoning the observability the issue asks for.

## Risks

- **Registry synchronization.** `FluentBundle::new_concurrent` must be `Sync`;
  otherwise the static registry cannot be shared. Verify at compile time and by
  running the parallel test suite.
- **Lifecycle change.** Malformed FTL now panics when the registry first
  initializes instead of being silently dropped at build time. The translator's
  guide must say so, and the parity suite must keep failing before that point.
- **Byte-for-byte drift.** The new lookup tries only the selected locale and
  `en-GB`, whereas `fluent-templates` negotiates. The differential test must
  prove the shipped tags need no wider chain.
- **Hidden logging.** ADR 0015 records that `log` is inert inside a Dylint
  cdylib. A warning alone cannot be the only observability path; the safe
  helpers must also forward masked failures to `report_bug`.
- **File budgets.** `helpers.rs`, `localizer_helpers.rs`, and the parity
  modules are already close to 400 lines. New tests may need new module files.

## Milestones

### M1: Error-aware registry and lookup

End state: `common/build.rs` generates a sorted locale manifest and rejects
unmodelled layouts. `common/src/i18n/registry.rs` owns a `LazyLock` registry of
concurrent bundles. `I18nError::Format` exists. The private lookup classifies
each attempt as absent, clean, or formatting failure, tries the selected locale
then `en-GB`, and reports the first formatting failure when nothing is clean.
`available_locales` and `supports_locale` read the registry.

Acceptance evidence: `cargo test -p whitaker-common --lib` passes; the new unit
tests cover an omitted argument and a masked secondary-locale failure;
`cargo check -p whitaker-common` is warning-free.

### M2: Safe helpers and caller migration

End state: `safe_resolve_message_set` and `safe_resolve_label` use observed
lookups, report masked failures once, and keep the existing fallback behaviour.
`common/src/i18n/testing.rs` exposes a no-fallback render helper. The three
exhaustive `I18nError` matches gain a failing `Format` arm.

Acceptance evidence: the updated `localizer_helpers` feature passes; the
`RecordingEmitter` masked-failure test observes exactly one report; every
workspace crate still compiles.

### M3: Parity guards, packaging, and documentation

End state: the catalogue parity suite compares every message and attribute
against a test-only `static_loader!`, the shipped tags cannot range-match each
other, the no-fallback rendering gate fails on `Format`, and the package
listing contains every checkout `.ftl` file. The design, translator, developer,
and publishing guides record the new contract.

Acceptance evidence: `make check-fmt`, `make lint`, `make test`,
`make markdownlint`, and `make nixie` pass; a deliberately broken fixture makes
each new gate fail for the intended reason.

## Progress

- [x] Survey the loader, helpers, tests, and documentation.
- [x] Write this ExecPlan.
- [x] Draft M1: Generate the locale manifest and replace the static loader.
- [x] Draft M1: Add `I18nError::Format` and the observed lookup.
- [x] Draft M1: Add omitted-argument and masked-failure unit tests.
- [x] Draft M2: Forward masked failures through the safe helpers.
- [x] Draft M2: Add the no-fallback test helper and migrate exhaustive matches.
- [x] Draft M3: Add the differential parity and locale-range guards.
- [x] Draft M3: Extend the package test and update the documentation.
- [x] Compile `whitaker-common` with every target; the check finished clean.
- [x] Run the focused `whitaker-common` tests: 765 passed, 0 failed, including
  the differential parity, no-fallback rendering, packaging, fixture, and
  helper scenarios. The final trybuild `public_api_contract` test was stopped
  after it spent minutes queued behind more than 400 compile-admission
  requests; it exercises unchanged public-API fixtures and is covered by the
  full test gate.
- [x] Run focused `cargo check --lib`, rustdoc, and Clippy. The production lib
  check and rustdoc pass, and Clippy is clean after fixing the `unic-langid`
  feature gap, shadowed bindings, wildcard matches, excessive nesting, and a
  panic in a `Result`-returning test.
- [x] Clear CodeScene findings: every new or refactored file now scores 10.00
  under `cs check`, and `cs delta origin/main` reports no issues. A delta
  against the local `main` ref is misleading because that ref carries unrelated
  unmerged work.
- [x] Re-run the focused tests against the refactored source: 765 passed, 0
  failed, including every new formatting, parity, packaging, and helper test.
  The final trybuild `public_api_contract` test was starved behind more than
  200 queued compilations and is deferred to the full test gate, which owns its
  120-minute allowance.
- [x] Run the full commit gates. The first local `make lint` reached the
  Dylint step and failed because Cargo build scripts compile as the synthetic
  `build_script_build` crate; the exclusion and reason are now in
  `dylint.toml`. The hosted `linux-full` gate then passed on the corrected
  head, and Kani/Verus, CodeScene, Gecko and packaging checks passed.
- [x] Request a CodeRabbit agent review. It reported one finding: a terminal
  error discarded formatting failures collected before it. The report now
  combines both causes, with a fixture regression.
- [x] Confirm the fix with a second CodeRabbit review: zero findings. The
  hosted Dylint pass also rejected the nested `lookup_single` matches, which
  the flattened selection and separate optional binding fixed.
- [x] Re-run the focused lib tests on the final source: 535 passed, 0 failed,
  including the combined terminal-and-masked report regression.
- [x] Confirm the hosted gates: `linux-full` passed in 17m33s,
  `coverage-check` in 42m22s, and `windows-compat` in 1h36m; Kani/Verus,
  CodeScene, Gecko and packaging checks also passed.
- [x] Request the original-issue and ExecPlan assessments. Both returned
  "not yet complete" with three shared findings: the safe helpers' collector
  did not emit the planned warning, the differential compared normalized
  strings, and the range guard checked one direction. The ExecPlan assessment
  added the incorrect baseline SHA and missing seeded-defect tests.
- [x] Rebase onto main at `339e3136`.
- [x] Make the safe helpers' collecting observer log each failure, and give
  production lint drivers a rustc-warning reporter
  (`whitaker_lint_core::report_internal_warning`).
- [x] Compare raw differential output, check both range-match directions, and
  correct the baseline SHA.
- [x] Add seeded-defect tests for the differential, range, no-fallback and
  packaging gates.
- [ ] Re-run the commit gates and re-request both assessments on the new head.
- [ ] Complete the readiness and merge lifecycle.

## Surprises & discoveries

- 2026-12-04: Every locale directory carries the same thirteen `.ftl` files,
  including `common.ftl` and one file per lint crate. The build manifest can
  therefore be a flat `(locale, file, source)` list.
- 2026-12-04: `common/Cargo.toml` already has `fluent-syntax` and
  `fluent-langneg` as dev-dependencies for the parity suite, so the reference
  `static_loader!` fits the existing test-only dependency boundary.
- 2026-12-04: `Localizer` currently stores only the resolved language and tag.
  Tests that need an in-memory registry will require a test-only constructor
  that carries a `'static` registry reference.
- 2026-12-04: A reference to the `const FALLBACK_LANGUAGE` cannot outlive the
  lookup because the constant is not promoted to a static place. The candidate
  iterator therefore receives a cloned fallback from the calling function.
- 2026-12-04: Collision detection must tolerate several files in the same
  locale directory. It compares the directory tag stored for each canonical
  identifier rather than treating every repeated identifier as a collision.
- 2026-12-04: The gate run was delayed by another workspace `cargo check`
  holding the worktree's build-directory lock. The check was left running
  rather than killed, per the host's shared-agent rules.
- 2026-12-04: A previous session's orphaned nextest run survived the session
  teardown and held the worktree's build-directory lock. It was terminated
  after confirming it belonged to this task, not another agent.
- 2026-12-04: Compile admission swung between four heavily held slots and more
  than 400 waiting requests. Focused gates therefore ran in stages, with the
  full repository gates reserved for the final tree.
- 2026-12-04: Moving `fluent-templates` to a dev-dependency removed the
  transitive `unic-langid` `macros` feature that `langid!` needs. The focused
  `cargo doc` caught the broken production build because the all-targets check
  had silently enabled dev-dependency features; `common` now enables `macros`
  explicitly.
- 2026-12-04: CodeScene flagged five-argument lookup and registry helpers. The
  lookup now carries a `LookupContext` and `LookupTarget`, and the registry
  carries a `RegistryEntry`, keeping every helper at four arguments or fewer.
- 2026-12-05: The Dylint `no_std_fs_operations` lint checks Cargo build scripts
  as the synthetic `build_script_build` crate, so `whitaker_common`'s exemption
  does not cover `common/build.rs`. Build scripts receive ambient
  `CARGO_MANIFEST_DIR` and `OUT_DIR` paths from Cargo, so the capability policy
  cannot apply; the crate name is excluded with that rationale.
- 2026-12-05: CodeRabbit found that a terminal resolution error discarded
  formatting failures already observed. The terminal report now includes both
  causes, and a fixture test pins it.
- 2026-12-13: The assessment reviews found that the safe helpers replaced the
  logging observer with a collector, so a production caller passing
  `noop_reporter` saw no signal at all. The collector now logs each failure,
  and every catalogue-backed lint driver passes
  `whitaker_lint_core::report_internal_warning` so the report becomes a rustc
  warning, the only path ADR 0015 leaves observable.
- 2026-12-13: `missing_docs_in_test_functions` is the one exception. It ships
  no Fluent catalogue: its wording is a hard-coded English fallback, so every
  lookup is an expected `MissingMessage`, and routing that to a warning turned
  each diagnostic into a spurious `Localization error`. It keeps
  `noop_reporter`. The shared collector still logs a masked *formatting*
  failure, so a real regression in a future catalogue would surface; if that
  lint gains a catalogue, its reporter must switch to `report_internal_warning`
  because `log` is inert in the Dylint cdylib.
- 2026-12-13: `unic_langid`'s `matches` is directional. `en-US` range-matches
  `en-Latn-US` but not the reverse, so the original one-direction guard could
  miss a conflict that the replaced loader's negotiation would have acted on.

## Decision log

- 2026-12-04: Follow the issue's coding plan rather than patching
  `fluent-templates`. The project-owned registry needs no dependency fork and
  keeps the published `whitaker-common` boundary intact.
- 2026-12-04: Keep `Localizer`'s public signatures and add crate-private
  observed variants. The observer is a closure so production can log and tests
  can collect without a global logger.
- 2026-12-04: Try the selected locale then `en-GB` only. `Localizer::new`
  already accepts whole supported tags only, so `fluent-templates`' negotiation
  has no additional candidate to contribute for shipped tags.
- 2026-12-04: Move `fluent-templates` to dev-dependencies once the loader is
  gone; `fluent-bundle` becomes the normal dependency.
- 2026-12-04: Split the error-aware lookup into `lookup.rs` and the masked
  failure collector into `reporting.rs` because `loader.rs` and `helpers.rs`
  would otherwise exceed the 400-line file budget.
- 2026-12-04: Revise the size tolerance from 1,200 to 1,800 net lines. The
  issue's task list requires both real-catalogue and in-memory fixture
  regression suites, and the 400-line cap makes separate module files
  necessary; the growth is test and module scaffolding, not scope creep.
- 2026-12-13: Revise the size tolerance to 2,100 net lines. The assessment
  required a production reporting seam (`report_internal_warning`) wired
  through every lint driver, which the plan's own observability requirement
  implies; the 291-line increase over 1,800 is that wiring and its tests, not
  new scope.

## Verification plan

- **Invariant: classification is total.** Every lookup attempt yields absent,
  clean, or formatting failure. Unit tests exercise a missing message, a
  missing bare value, a missing attribute, a clean pattern, and a pattern with a
  `ReferenceError`.
- **Invariant: terminal precedence.** The first clean attempt wins. If none is
  clean, the first formatting failure wins over absence, and universal absence
  yields `MissingMessage`. Fixture tests cover both locales formatting, a
  formatting failure beside an absent fallback, and absence everywhere.
- **Invariant: masked failures are observable.** A formatting failure in `cy`
  followed by a clean `en-GB` returns the English text and notifies the
  observer once. A clean `cy` notifies nobody. The safe-helper test asserts one
  report and no more.
- **Invariant: clean-path parity.** Every message and attribute of every
  shipped locale renders byte for byte as the test-only `static_loader!`
  renders it, for the sample inputs in `inputs.rs`. The shipped-tag guard
  proves no two tags range-match each other.
- **Invariant: no silent fallback in the rendering gate.** Every non-exception
  key renders in its own locale with the documented sample arguments.
- **Invariant: packaging completeness.** Every `.ftl` file in the checkout
  appears in the `cargo package` listing.
- **Non-vacuity.** Each new gate is exercised with a seeded defect: the
  omitted-argument test uses a real message, the masked-failure test uses a
  deliberate Welsh typo, and the parity tests retain their existing injected
  renderer to prove the checks fire.

## Outcomes & retrospective

The implementation replaces the error-suppressing static loader with a
generated, project-owned registry and makes every Fluent formatting failure a
first-class outcome. `I18nError::Format` names the key, locale, and variable;
the safe helpers report masked failures once; the no-fallback helper and the
catalogue parity suite keep the shipped translations honest.

Lessons:

- The build-time manifest is simpler to reason about than a macro that scans
  the tree, and it lets the runtime panic name the exact locale and file.
- Moving `fluent-templates` to dev-dependencies is safe only after checking
  the features it enabled transitively. `langid!` needed the `unic-langid`
  `macros` feature to be stated explicitly.
- The repository's Clippy policy is stricter than `cargo check`: shadowing and
  `if`-then-`panic!` patterns only surfaced in the Clippy gate.
- CodeScene's argument-heavy-function rule pointed at the same helpers the
  workspace lint thresholds would have flagged; grouping them into request
  structs improved the public-facing code shape.
- The Dylint suite lints Cargo build scripts as the synthetic
  `build_script_build` crate. Their ambient `CARGO_MANIFEST_DIR` and `OUT_DIR`
  paths cannot satisfy the capability policy, so the crate name is excluded
  with that reason rather than contorting the build script.
- The `bumpy_road_function` and `shadow_reuse` lints rejected the first
  flattened `lookup_single` shape; selecting the bare value first and naming
  the optional result separately satisfied both.

Hosted checks passed on the pre-remediation head `41f90b97`: `linux-full`,
`coverage-check`, `windows-compat`, Kani/Verus, CodeScene, Gecko and packaging.
On the current head, `windows-compat` fails during its `Setup Rust` step
because the shared-actions `cargo-binstall` installer cannot run `unzip` on the
Windows runner; the same step fails on `main` at `339e3136`, so the failure is
a prerequisite defect rather than a localization regression. The CodeRabbit
agent review reported one valid finding, which was fixed and confirmed by a
second review with zero findings.

## Revision note

Initial draft, 2026-12-04: created from the issue, the CodeRabbit coding plan,
and the baseline survey.

Revised 2026-12-05: recorded the build-script lint exemption, the CodeRabbit
finding and its fix, the final focused and hosted evidence, and the shifted
size tolerance. The remaining work is the assessment, readiness and merge
lifecycle.

Revised 2026-12-13: rebased onto main at `339e3136` and recorded the assessment
findings and their repairs: production observability, raw differential parity,
bidirectional range matching, the corrected baseline SHA, and seeded-defect
coverage for the new gates. Raised the size tolerance to 2,100 net lines for
the production reporting seam the observability requirement needs.
