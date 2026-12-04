# Surface Fluent formatting errors from `common::i18n`

This ExecPlan is a living document. Keep `Constraints`, `Tolerances`, `Risks`,
`Progress`, `Surprises & Discoveries`, `Decision Log`, and
`Outcomes & Retrospective` current as work proceeds.

Status: IN PROGRESS. Milestones M1-M3 are defined; implementation begins from
the repository baseline at commit `c0336f10a44f6ac9b60f9c107ec1271aa54a55b6`.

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
  `c0336f10a44f6ac9b60f9c107ec1271aa54a55b6`.

## Context and orientation

`whitaker-common` owns the embedded Fluent catalogues under
`common/locales/<tag>/<lint>.ftl`. `common/src/i18n/mod.rs` declares the static
loader; `loader.rs` maps lookups onto `fluent-templates`; `locales.rs`
enumerates the bundles; and `helpers.rs` wraps resolution with deterministic
fallbacks and a bug reporter.

The current `static_loader!` uses `try_lookup_complete`, which discards each
locale's `LookupError` and returns `None` only when every locale fails. That
single `Option` erases both the locale that failed and the
`fluent_bundle::FluentError` list that names the variable.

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
- The implementation is expected to stay below 1,200 net lines across code,
  configuration, and documentation, excluding this ExecPlan.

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
- [ ] M1: Generate the locale manifest and replace the static loader.
- [ ] M1: Add `I18nError::Format` and the observed lookup.
- [ ] M1: Add omitted-argument and masked-failure unit tests.
- [ ] M2: Forward masked failures through the safe helpers.
- [ ] M2: Add the no-fallback test helper and migrate exhaustive matches.
- [ ] M3: Add the differential parity and locale-range guards.
- [ ] M3: Extend the package test and update the documentation.
- [ ] Run the full commit gates and request CodeRabbit reviews.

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

Pending implementation.

## Revision note

Initial draft, 2026-12-04: created from the issue, the CodeRabbit coding plan,
and the baseline survey.
