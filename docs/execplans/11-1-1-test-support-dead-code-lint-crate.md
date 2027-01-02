# Create the `test_support_dead_code` lint crate (11.1.1)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: APPROVED 2027-01-02. The user approved the plan as a whole, including
the three decisions flagged for attention: `DEC-004` (scope, including
harness-root suppressions that dominate support modules), `DEC-006` (`warnings`
is left out of v1), and `DEC-009` (ship all 35 locale catalogues).
Implementation has begun on branch `11-1-1-test-support-dead-code-impl`,
tracking the PR head `origin/11-1-1-test-support-dead-code-lint-crate`.

Roadmap item: 11.1.1 in `docs/roadmap.md`. Requires 1.1.1, which is done.

Implementation must not begin until the user approves this plan. Three
decisions are flagged for the user's attention at approval: `DEC-004` (scope,
including harness-root suppressions that dominate support modules), `DEC-006`
(`warnings` is left out of v1), and `DEC-009` (ship all 35 locale catalogues).

## Purpose / big picture

Cargo compiles every integration test, meaning every `tests/*.rs` file and every
`tests/<name>/main.rs` file, as its own crate. A helper module such as
`tests/common/mod.rs` is therefore compiled once per importing test crate, and
rustc's `dead_code` lint judges it separately in each one. Projects respond by
putting `#![allow(dead_code)]` at the top of the support file, or
`#[expect(dead_code)]` on each helper. Either way the compiler stops reporting
helpers that are dead in every importer, and nobody notices when a "shared"
helper has quietly become local to one test.

After this change, a Whitaker user who lists `test_support_dead_code` under
`[whitaker] experimental` in `dylint.toml`, and who lints their test targets
(`whitaker check --tests` or `--all-targets`), sees a warning on every
dead-code suppression that governs an integration-test support module. A
typical case is `tests/support/metrics.rs` starting with
`#![allow(dead_code)]`, which now produces:

```plaintext
warning: `allow(dead_code)` hides dead code in integration-test support module `tests/support/metrics.rs`
 --> tests/support/metrics.rs:1:1
  |
1 | #![allow(dead_code)]
  | ^^^^^^^^^^^^^^^^^^^^
  |
  = note: Cargo builds each integration test as a separate crate, so `dead_code` is judged per importing
          test; this suppression hides helpers that every importer leaves unused as well as helpers
          only one importer uses.
  = help: Remove the suppression and resolve the `dead_code` warnings each test target reports; move
          single-target helpers next to the test that uses them.
```

The exact wording is settled in `EP-M2` and pinned by snapshots. This is the
"fast detector" from §3 of the technical design. It runs inside Dylint and
looks at one crate at a time. The workspace-wide inventory, which says which
helpers are dead, single-target, or shared, is later work (11.1.3, 11.2, and
11.3). The detector exists now so that the suppressions are visible.

Observable success:

1. `make test` runs new UI tests in which an integration-test-shaped fixture
   with a support module produces the warning above, and fixtures for
   harness-local suppressions, unit-test crates, `warn(dead_code)`, and
   macro-generated attributes produce nothing.
2. A suite built from this branch runs the lint only when a repository lists
   `test_support_dead_code` under `[whitaker] experimental`. It is silent
   otherwise. Suite registration tests show this.
3. `make verus-lexical-path` and `make kani-lexical-path` discharge the proof
   obligations listed in `Verification plan`, and `make verus` and `make kani`
   (the targets CI runs) include them.

## Constraints

- Lint attributes must be read from the post-expansion abstract syntax tree
  (AST) through an `EarlyLintPass`, not from the High-level Intermediate
  Representation (HIR). See `DEC-001`.
- The new lint ships as an **experimental** lint under ADR 0014
  (`docs/adrs/adr-0014-per-lint-experimental-opt-in.md`). It is always compiled
  into the suite and gated at run time by `[whitaker] experimental`. It must
  **not** get a per-lint Cargo feature (`docs/developers-guide.md` §"Adding a
  new lint": "Do not add a per-lint feature flag"). It must not be added to
  `LINT_CRATES` in `installer/src/resolution.rs`, `LINT_CRATES` in the
  `Makefile`, `env.LINT_CRATES` in `.github/workflows/rolling-release.yml`, or
  `PINNED_INSTALLER_LINT_CRATES` in `installer/src/bin/package_lints.rs`.
- The detector must never rewrite user source, never offer a
  machine-applicable suggestion, and never recommend replacing
  `allow(dead_code)` with `expect(dead_code)`. This follows §7 of the technical
  design.
- Pure decision logic lives in `whitaker-common` (crate directory `common/`)
  and must not depend on any `rustc_*` crate. Compiler-facing code stays in
  `crates/test_support_dead_code`. `common/src/node_origin` (policy) with
  `crates/whitaker_lint_core/src/hir/node_origin` (adapter) is the precedent.
- No new third-party dependency. Development dependencies may use only crates
  already pinned in `[workspace.dependencies]`.
- Every new or changed code file stays at or under 400 lines (`AGENTS.md`).
- Every module starts with a `//!` comment. Every function, public or private,
  has a `///` comment. Function attributes come after doc comments.
- Production code and shared fixtures must not use `.expect()` or `.unwrap()`.
  Tests use `.expect(...)` with a message.
- Tests must not mutate the process environment or working directory.
  `clippy.toml` denies `std::env::set_var` and `set_current_dir`. The lint
  reads environment-dependent facts once, at the compiler boundary in
  `check_crate`, and passes them to pure functions as values. UI tests that
  need a locale run through
  `whitaker_lint_core::testing::ui::run_in_locale_child`.
- A lint library's `log` and `tracing` output is discarded (ADR 0015), so the
  lint reports only through compiler diagnostics. It must not call
  `span_delayed_bug` on data-dependent paths.
- Verus proofs must not use `assume`, `admit`, `external_body`,
  `assume_specification`, `external_fn_specification`, or any other trusted
  shortcut.
- Comments and documentation use en-GB Oxford spelling (`-ize`, `-yse`,
  `-our`).

## Tolerances (exception triggers)

- Scope: stop and escalate if implementation needs more than 70 non-ExecPlan
  files, or more than 4,000 net added lines of code and documentation. UI
  fixture trees and their `.stderr` expectations, insta `.snap` files, the 35
  locale catalogues, and this ExecPlan do not count towards either limit.
- Interface: stop and escalate if any existing public item in
  `whitaker-common`, `whitaker_lint_core`, `whitaker_suite`, or
  `whitaker-installer` must change signature. Adding items is allowed.
  Promoting the private `absolute_path` helper out of
  `crates/string_continuation_style` is allowed (`DEC-005`).
- Dependencies: stop and escalate if any crate not already in
  `[workspace.dependencies]` is needed.
- Upstream design: stop and set the plan to `BLOCKED` if the Stage A probe
  shows that an early pass cannot see inner attributes of file-backed modules,
  or that a diagnostic emitted from `check_attribute` is not governed by the
  owning node's lint levels.
- Iterations: stop and escalate if a focused test or proof still fails after
  five fix attempts with distinct hypotheses.
- Proof effort: stop and escalate if a Verus lemma is still unproved after
  eight distinct proof attempts, or if a Kani harness at the planned bound
  exceeds the 8 GiB / 10 minute limit in `scripts/run-kani-limited.sh` twice.
  Do not drop the obligation; propose a re-scoped one in `Decision log`.
- Ambiguity: stop and present options if the Stage A probe shows that
  `DEC-003`, `DEC-004`, or `DEC-007` is wrong.

## Risks

- Risk: the proofs consume the schedule before a working lint exists.
  Severity: medium. Likelihood: medium. Mitigation: the proof sketch shapes the
  kernel's interface in `EP-M1`, but the lemmas are discharged in their own
  plateau (`EP-M4`), after the lint works and is registered. The lint depends
  only on `IntegrationTestRoot::classify`, so a proof-driven change to the
  normalizer's internals does not reach it.

- Risk: 35 locale catalogues fail the parity, quality, or spelling gates late.
  Severity: medium. Likelihood: medium. Mitigation: land the `en-GB` catalogue
  and the other 34 in one early commit of `EP-M2`, gated by
  `cargo nextest run -p whitaker-common` (the `i18n_catalogue_parity` and
  `i18n_quality` suites) and `make spelling`, before the UI work. Follow
  `docs/translators-guide.md` and the localization glossary. Keep sentences
  short and literal.

- Risk: registration drift fails only in CI (nextest filters, mutation scope,
  doctest excludes, proof-runner contracts, hard-coded counts). Severity:
  medium. Likelihood: high. Mitigation: `EP-M3` starts with
  `rg -n missing_docs_in_test_functions` and `rg -n string_continuation_style`
  over the repository (excluding `target/`, `docs/execplans/`, and
  `Cargo.lock`). Mirror every hit that applies, using the checklist in `EP-M3`,
  then run `make test-workflow-contracts`, `make test-nextest-filter`, and
  `NEXTEST_PROFILE=ci make test`.

- Risk: the crate-root path reported by rustc is relative under Cargo and
  absolute under compiletest. Severity: low. Likelihood: certain. Mitigation:
  anchor at `source_map().working_dir()`, normalize lexically, and match the
  shape by trailing components. The classifier returns `None` (no findings)
  when the root has no local path or is not UTF-8.

- Risk: the path-pattern rule for "integration-test root" misses
  `[[test]] path = "elsewhere.rs"` targets, and matches a non-test crate whose
  root happens to sit in a directory called `tests`. Severity: low. Likelihood:
  low. Mitigation: record both as v1 limitations in the users' guide. 11.1.3
  introduces `cargo metadata` target kinds for the workspace analysis.

- Risk: the Kani harness over the real normalizer does not finish within the
  sandbox limit. Three of the four `Vec`-based harnesses in `common` are
  already inconclusive. Severity: medium. Likelihood: medium. Mitigation: the
  normalizer core is generic over the name type and never inspects names, so
  the harness instantiates it with `u8` names over a fixed-size array with a
  symbolic length. If it still exhausts its limit at length 4, record
  INCONCLUSIVE, keep the proptest differential test, and escalate as described
  in `Tolerances`.

- Risk: expectation fixtures emit rustc's own `unfulfilled_lint_expectations`.
  Severity: low. Likelihood: medium. Mitigation: compiletest's UI mode passes
  `-A unused`, which keeps `dead_code` quiet, so an `#[expect(dead_code)]` in a
  fixture may be reported as unfulfilled. The Stage A probe records the real
  output, and the fixture's `.stderr` pins whatever rustc emits.

## Progress

- [x] (2026-11-11) Branch renamed to `11-1-1-test-support-dead-code-lint-crate`.
- [x] (2026-11-11) Reconnaissance and first draft.
- [x] (2026-12-13) Branch rebased onto `origin/main` at `339e3136` (70 commits
  ahead of the draft's base). Second reconnaissance over the new tree.
- [x] (2026-12-13) Expert design review completed (compiler internals,
  verification strategy, architecture and delivery) and plan revised.
- [x] (2027-01-02) Plan approved by the user, including `DEC-004`, `DEC-006`,
  and `DEC-009`.
- [x] (2027-01-02) Stage A: prototype and confirm compiler facts. Both
  go/no-go items pass. Recorded under `Surprises & discoveries` and
  `Artefacts and notes`. The throwaway probe branch `11-1-1-probe` and its
  `crates/zz_attribute_probe` crate were deleted; nothing from them reached
  this branch.
- [x] (2027-01-02) `EP-M1`: shared kernels, promoted normalizer, Verus model
  and witnesses. Commits `ff27389e3` (normalizer promotion), `4515f7e0f` (Verus
  model and witnesses, `make verus-lexical-path` → 6 verified, 0 errors), and
  `c4383bbfa` (kernels and scope feature). Evidence: 97 kernel tests and 12
  behaviour scenarios pass; `string_continuation_style` suites pass unchanged
  (96/96);
  `cargo clippy -p whitaker-common --all-targets --all-features -- -D warnings`
  clean. Milestone gates on `9f335728b`: `make check-fmt` and `make lint` exit
  0; `make test` passed.
- [ ] `EP-M2`: locale catalogues, lint crate, UI tests, and diagnostics.
  In progress. Locale catalogues (35 tags), the translator-guide row, and the
  `every_locale_renders_the_lint_messages` sample file are committed
  (`64bb9dce4`, `9f335728b`). Decisions recorded in the decision log (`DEC-010`
  to `DEC-013`).
- [ ] `EP-M3`: experimental registration.
- [ ] `EP-M4`: Verus lemmas and Kani bridge.
- [ ] `EP-M5`: documentation, ADR, refactor review, full gates, roadmap tick.

## Surprises & discoveries

- Observation: rustc on `nightly-2026-05-28` has no parsed `AttributeKind`
  variant for `allow`, `expect`, `warn`, `deny`, or `forbid`. Evidence: no
  lint-level variant in `rustc_hir/src/attrs/data_structures.rs`. Impact: HIR
  exposes them as unparsed attributes today, but built-ins move to parsed forms
  nightly by nightly. That supports `DEC-001`.

- Observation: the early lint walker pushes a node's lint levels before it
  visits that node's attributes, and passes registered with
  `register_early_pass` run after expansion. Evidence:
  `rustc_lint/src/early.rs:50-63, 79-85, 230-233, 285-295, 335` in the pinned
  `rustc-src` component. Impact: a diagnostic emitted from `check_attribute`
  honours `#[allow(test_support_dead_code)]` on the same node.

- Observation: the inner attributes of an out-of-line module are merged into
  the `mod` item's attribute list. Evidence:
  `rustc_expand/src/module.rs:79-81`. Impact: an
  `allow(test_support_dead_code)` written on the declaration or at the top of
  the file governs both. One AST walk over `mod` items sees both kinds.

- Observation: a `Warn`-level lint takes the level of the `warnings` group
  when that group is `allow` or `expect`. Evidence:
  `rustc_middle/src/lint.rs:156-181`. Impact: a warning emitted at
  `#![allow(warnings)]` is swallowed by that same attribute, and at
  `#[expect(warnings)]` it would fulfil the expectation. This is why `DEC-006`
  leaves `warnings` out of v1.

- Observation: built-in derives clone `allow`, `warn`, `deny`, and `forbid`
  attributes onto each generated impl, keeping the same `AttrId` and span.
  Evidence: `rustc_builtin_macros/src/deriving/generic/mod.rs:536-552`. Impact:
  `#[allow(dead_code)] #[derive(Debug, Clone)] struct S;` reaches
  `check_attribute` three times. The adapter must deduplicate (`AD-1`).

- Observation: `cfg_attr` expansion gives the expanded attribute a fresh
  `AttrId` and a span that is not from an expansion, and leaves a
  `cfg_attr_trace` attribute in the AST for which `meta_item_list()` returns
  `None`. Evidence: `rustc_expand/src/config.rs:266-268, 308-361`. Impact:
  `#![cfg_attr(test, allow(dead_code))]` is reported, and the trace attribute
  is ignored safely.

- Observation: the crate root's module directory is the root file's parent.
  Evidence: `rustc_expand/src/expand.rs:453-464`. Impact: `mod support;` in
  `<tmp>/tests/probe.rs` resolves to `<tmp>/tests/support.rs` or
  `<tmp>/tests/support/mod.rs`. The shared `copy_fixture` helper copies only
  `<stem>.rs`, `<stem>.stderr`, and `<stem>/`, so it cannot stage that layout.
  The first draft's fixture layout would have hit E0583 on every ordinary `mod`
  edge. The UI runner in `EP-M2` stages whole trees instead.

- Observation: compiletest recurses into every subdirectory of the source
  base except `auxiliary/` and any directory containing a
  `compiletest-ignore-dir` file. It rewrites the source base in messages to
  `$DIR`. Evidence: `compiletest_rs-0.11.2/src/lib.rs:172-240` and
  `src/runtest.rs:2857-2858`. Impact: support directories in staged fixtures
  need the marker file, and `.stderr` files show `$DIR/…` paths.

- Observation: `string_continuation_style` contains a private lexical path
  normalizer, `absolute_path` in
  `crates/string_continuation_style/src/driver/edit_policy.rs:92`. Its `..`
  handling drops a leading `..` on an empty buffer, which is only correct
  because production always anchors at an absolute directory. No shared
  normalizer exists in `common/` or `whitaker_lint_core`. Impact: promote and
  tighten it (`DEC-005`).

- Observation: Cargo passes `--test` to rustc only when `harness = true`, and
  sets `CARGO_TARGET_TMPDIR` for integration tests and benchmarks. Evidence:
  the Cargo Book, "Cargo Targets" and "Environment Variables" (fetched
  2026-11-11). Impact: neither identifies integration tests. `DEC-003` uses the
  root-path shape.

- Observation: `main` moved 70 commits between the first draft and this
  revision. ADR 0014 replaced per-lint suite features with a run-time opt-in.
  The repository now ships 35 locales with an all-or-nothing parity gate. ADR
  numbers run to 0025, plus 0029. Impact: the first draft's registration,
  locale, and ADR sections were obsolete and are rewritten here.

- Observation: `crates/single_binding_paragraph` (8.3.1) is a workspace crate
  that is not wired into the suite. Impact: do not use it as a registration
  template. Use `string_continuation_style` (early pass) and
  `missing_docs_in_test_functions` (newest experimental lint).

- Observation (Stage A probe, 2027-01-02): the throwaway `zz_attribute_probe`
  early pass ran over a staged tree under `dylint_testing::ui::Test::src_base`
  with `--test`, and over a two-file scratch package through the real
  `dylint-driver` invoked as `RUSTC_WORKSPACE_WRAPPER` (the same path
  `cargo dylint` uses). Findings for the seven Stage A items:
  1. Inner attributes of `support/mod.rs` reach `check_attribute` (their
     `AttrId`s appeared inside the `mod support` item's attribute list), and
     `#[allow(attribute_probe)] mod allowed_support;` silenced every
     diagnostic inside that module. Go/no-go item passes.
  2. `local_crate_source_file().local_path()` gave an absolute path under
     compiletest (`/tmp/.tmp…/tests/probe.rs`, with
     `source_map().working_dir()` equal to `CARGO_MANIFEST_DIR`) and a relative
     path `src/main.rs` under the real driver, whose working directory was the
     package root. `sess.opts.test` was `true` for `--test` and `false` for
     `cargo check`.
  3. `ModKind::Loaded(_, Inline::No { .. }, _)` identified the out-of-line
     module, and the `mod` item's `attrs` held the outer declaration
     attributes followed by the file's inner attributes
     (`[outer, inner, inner]`). On the struct side, `ast::ItemKind::Mod` has
     three fields `(Safety, Ident, ModKind)` in this nightly. Go/no-go item
     passes.
  4. Provenance through `whitaker_lint_core::is_generated(attr.span)`:
     `macro_rules!`-emitted `#[allow(dead_code)]` → `generated=true`,
     `from_expansion=true`; `#[cfg_attr(test, allow(dead_code))]` produced a
     fresh `AttrId`, `generated=false`, `from_expansion=false`, span at the
     expanded attribute tokens, plus an inert `<cfg_attr_trace>` attribute
     whose `meta_item_list()` is `None`; an `#[allow(dead_code)]` passed
     through a proc-macro attribute (`whitaker_test_macros::
     allow_fixture_expansion_lints`, which re-emits its item) was
     `generated=false` both before and after the attribute; a derive-cloned
     attribute kept the same `AttrId` and span on the generated impls,
     `generated=false`. `DEC-007` uses the shared classifier.
  5. `#![allow(warnings)]` silenced the probe lint's own warnings in
     `warnings_scope.rs` (zero warnings emitted there), confirming `DEC-006`'s
     assumption.
  6. Under compiletest's flags (`-A unused --test --emit=metadata -Zui-testing`)
     rustc emitted neither `dead_code` nor `unfulfilled_lint_expectations` for
     `#[expect(dead_code)] fn dead_helper() {}`. A fixture's `.stderr` pins
     only the Dylint warnings.
  7. The per-locale child-process runner (`run_in_locale_child` with
     `child_test_path`) worked with a staged `src_base`; the child executed
     compiletest against the temporary tree.
  - Also observed: `dylint_testing::dylint_testing::ui::Test::src_base` needs
    the toolchain-qualified lint library that
    `whitaker_lint_core::testing::ui::run_with_runner` prepares; calling
    `Test::src_base` alone failed with "could not read
    target/debug/lib…@toolchain.so". Using `run_with_runner` with the staged
    absolute path as the test's own `src_base` inside the closure works,
    because `run_with_runner` rejects a rooted directory argument but accepts
    the closure's own `Test::src_base`.
  - Also observed: rustc deduplicates identical diagnostics, so the
    derive-clone probe saw one warning for one `AttrId` even though the
    attribute appeared on the struct and two derived impls. `AD-1` still
    deduplicates by `AttrId` so the lint does not depend on that behaviour.
  - Also observed: compiletest's output normalization replaces the test file's
    parent directory with `$DIR` and `CARGO_MANIFEST_DIR` with `$SRC_DIR`, and
    renders source lines with an `LL` prefix.
  - Also observed: a probe test target in `tests/` cannot link a
    `rustc_private` lint (`cannot satisfy dependencies so std only shows up
    once`); the probe UI test had to live under the crate's lib test module
    (`#[cfg(all(test, feature = "dylint-driver"))] #[path = "…"] mod tests;`)
    with `RUSTFLAGS="-C prefer-dynamic -Z force-unstable-if-unmarked -D
    warnings"`. `EP-M2` puts `tests/ui.rs` in the same position as
    `string_continuation_style` and `missing_docs_in_test_functions`.

## Decision log

- `DEC-001`: Implement the detector as a post-expansion `EarlyLintPass` over
  the AST. Rationale: lint-level attributes are syntactic, `cfg_attr` is
  already resolved after expansion, and the walker has the node's lint levels
  pushed when `check_attribute` runs. A pre-expansion pass (ADR 0024) is wrong
  here because it is instantiated once per module file and has no crate-wide
  state. `string_continuation_style` is the working precedent, and ADR 0019
  records the post-expansion early-pass position. The technical design says
  lints implement `LateLintPass`. That sentence describes Dylint in general, so
  this is a refinement, recorded in the suite design document in `EP-M5`.
  Date/Author: 2026-11-11, planning agent; confirmed by review 2026-12-13.

- `DEC-002`: Ship as an experimental lint under ADR 0014. Rationale:
  `docs/developers-guide.md` §"Adding a new lint" says new lints start as
  experimental. The detector's help cannot yet point to the workspace inventory
  (11.3.1). Promotion is a later decision. Date/Author: 2026-11-11, planning
  agent; mechanism revised 2026-12-13.

- `DEC-003`: A crate is an integration-test crate if its root file, after
  anchoring at the session working directory and lexical normalization, ends
  with Cargo's auto-discovery shape: `tests/<name>.rs` (flat) or
  `tests/<name>/main.rs` (directory). The directory shape is tested first, so
  `tests/tests/main.rs` is a directory-shaped root named `tests`. Rationale:
  this works for `harness = false` targets, excludes `--lib --test` unit-test
  builds, needs no environment variable, and can be reproduced by the UI runner
  in a temporary directory. Paths are matched by component, never by string
  prefix. Rejected alternatives: `sess.opts.test` (wrong for both kinds of test
  target); `CARGO_TARGET_TMPDIR` (also set for benches, and unreproducible in
  tests without mutating the environment); comparison with `CARGO_MANIFEST_DIR`
  (the UI runner's manifest is the lint crate's own). Limitation: custom
  `[[test]] path` locations are not recognized until 11.1.3. Date/Author:
  2026-11-11, planning agent.

- `DEC-004` (**for the user's attention**): Report a dead-code suppression
  attribute in an integration-test crate when it governs a support module. A
  _support module_ is a file-backed (out-of-line) module. An attribute governs
  a support module in one of two placements:
  1. _In support_: the attribute is written anywhere inside a support module's
     file, as an inner or outer attribute, on the module or on any item.
  2. _Dominating_: the attribute is written in the harness root file on a node
     whose subtree contains a support module. That covers
     `#[allow(dead_code)] mod common;`, an attribute on an inline `mod` that
     contains `mod a;`, and a crate-level `#![allow(dead_code)]` in a root
     that declares at least one out-of-line module.

  Suppressions that govern only harness-local code are not reported: items in
  the root file, inline modules with no out-of-line descendant, and a
  crate-level attribute in a root with no out-of-line modules. Rationale: §3 of
  the technical design fires "when Whitaker finds any of the following in
  scope" of support modules. A root `#![allow(dead_code)]` is in lint-level
  scope of every support module, and leaving it out would make moving the
  attribute from `support/mod.rs` to the harness root an easy evasion. The
  first draft excluded it on the mistaken ground that rustc "already reports
  their dead code accurately". Both the compiler and architecture reviewers
  rejected that. The cost is one warning per test target that carries a
  dominating root attribute. A dominating finding gets its own note text.
  Membership is decided structurally from the AST (`ModKind::Loaded` with
  `Inline::No`), not by comparing file paths, so symlinks and path spelling do
  not affect it. Files pulled in with `include!` are not modules and are out of
  scope for v1. Date/Author: 2026-12-13, planning agent after review.

- `DEC-005`: Promote `string_continuation_style`'s private `absolute_path`
  into a new `whitaker_common::lexical_path` module, and make
  `string_continuation_style` call it. The public entry point,
  `anchor_and_normalize`, requires an absolute working directory and returns
  `None` otherwise. On that domain the old and new behaviours agree. The old
  helper's dropping of a leading `..` on a relative buffer is not reproduced:
  the step-level core keeps a leading `Parent` on unrooted input, which is the
  lexically correct result, and that branch is unreachable through the public
  entry point. Rationale: `AGENTS.md` forbids a second equivalent helper. A
  step-level core generic over the name type is the representation the Verus
  model and the Kani harness reason about, so the proof shapes the interface.
  Re-use policy: the normalizer is lexical only, does not resolve symlinks, and
  is for classifying compiler-reported source paths. It must not be used for
  filesystem access decisions, which go through `cap_std`. Step types stay
  crate-private. Date/Author: 2026-11-11, planning agent; tightened 2026-12-13.

- `DEC-006` (**for the user's attention**): The suppressing lint names are
  `dead_code`, `unused` (a group containing `dead_code`), and
  `unused_tuple_struct_fields` (renamed to `dead_code`, and still applied by
  rustc). Only `allow` and `expect` suppress. `warn`, `deny`, and `forbid`
  never do. Tool-qualified names such as `clippy::…` never match. When an
  attribute names more than one suppressing lint, the diagnostic cites the most
  specific: `dead_code` (or its renamed alias), then `unused`. The `warnings`
  group is **not** covered in v1, because a warning emitted at an
  `allow(warnings)` or `expect(warnings)` attribute is silenced by that
  attribute. Reporting it would mean emitting from the parent scope and
  re-implementing lint-level lookup by hand. The workspace report (11.3.1) is
  not governed by lint levels and is the right place for it. Other v1
  limitations, recorded in the users' guide: command-line `-A dead_code`, Cargo
  `[lints]` tables, a later `#[warn(dead_code)]` on the same node that
  overrides an earlier `allow`, and `_`-prefixed names. Date/Author:
  2026-12-13, planning agent after review.

- `DEC-007`: Ignore attributes that a macro generated. Use the shared
  provenance classifier (ADR 0013:
  `whitaker_lint_core::hir::node_origin::is_generated(span)`) if the Stage A
  probe shows it classifies the four probe cases correctly: a
  `macro_rules!`-generated attribute (generated), a `cfg_attr`-expanded
  attribute (authored), an attribute passed through a proc-macro attribute such
  as `#[rstest]` (authored), and a derive-cloned attribute (authored, then
  deduplicated). Otherwise fall back to `span.from_expansion()` and record why.
  Rationale: the user cannot edit a generated attribute at the reported site,
  and ADR 0013 warns that bare `from_expansion` is not a provenance answer.
  Date/Author: 2026-12-13, planning agent after review.

- `DEC-008`: v1 has no `dylint.toml` keys of its own. Users control the lint
  by listing it, or not, under `[whitaker] experimental`, and by
  `#[allow(test_support_dead_code)]` or `#[expect(test_support_dead_code)]`.
  Rationale: no requirement asks for a key, and each key adds surface in
  `cli/src/{settings,environment}.rs`. Date/Author: 2026-11-11, planning agent.

- `DEC-009` (**for the user's attention**): Ship a Fluent catalogue for the
  lint in all 35 locales. Rationale: the parity gate
  (`common/tests/i18n_catalogue_parity`) is all-or-nothing: a lint either has a
  file in every locale directory or has none and falls back to English.
  `string_continuation_style` ships catalogues;
  `missing_docs_in_test_functions` deferred them to a roadmap item (2.2.14).
  Section 11 of the roadmap has no localization item to defer to, so deferral
  would leave the work untracked. The catalogue is small: a primary message, a
  note, a dominating-placement note, and a help. The alternative, if the user
  prefers, is to ship no catalogue and add a roadmap item. Date/Author:
  2026-12-13, planning agent.

- `DEC-010`: Formal verification is limited to the lexical normalizer. The
  two lint-specific kernels have finite decision structures and are verified by
  exhaustive enumeration. See `Verification plan`. Date/Author: 2026-12-13,
  planning agent after review.

- `DEC-011` (implementation, `EP-M2`): The diagnostic cites one attribute as
  `allow(dead_code)`, `expect(dead_code)`, `allow(unused)`, and so on, wrapped
  in backticks by the catalogue's `{ $lint }` placeholder. The kernel's
  `coverage()` selects which name is cited, so a mixed attribute such as
  `#[allow(unused, dead_code)]` cites `allow(dead_code)`. Rationale: the user
  needs to find the exact attribute, and the wrapper keeps the citation legible
  inside the sentence. `$file` is the governing support module's path displayed
  relative to the package root. Under Cargo the session working directory is
  the package root; under compiletest it is the lint crate's manifest directory
  while the fixture lives in a temporary directory, so the package root is
  derived from the normalized integration-test root and its shape (two parents
  for `tests/<name>.rs`, three for `tests/<name>/main.rs`). A support module
  reached through `#[path]` outside the package root is displayed with its `..`
  components; the normalized path anchors at the package root. Date/Author:
  2027-01-02, implementation agent.

- `DEC-012` (implementation, `EP-M2`): A `Dominating` placement draws its note
  from the catalogue's `.note-dominating` attribute; an `InSupport` placement
  uses the `.note` attribute of the message set. The English fallback mirrors
  the same split. Rationale: the two placements fail differently for the
  reader, and the note is the only sentence that explains why an attribute at
  the harness root is reported at all. Date/Author: 2027-01-02, implementation
  agent.

- `DEC-013` (implementation, `EP-M2`): The placement walk records each
  in-scope attribute's placement together with a span in the governing support
  module's file, so the diagnostic can name that file from the attribute's own
  span. An out-of-line module contributes `ModSpans::inner_span` for its merged
  inner attributes (which the compiler places in the module item's attribute
  list) and the attribute's own span for inner attributes on items inside it;
  an outer attribute on the `mod` declaration uses `ModSpans::inner_span`. A
  `#[path]`-declared module outside the harness directory is therefore reported
  against its real source file. Date/Author: 2027-01-02, implementation agent.

- `DEC-014` (implementation, `EP-M4`): The `LP-B` idempotence harness is
  re-scoped from length 4 to length 2. Two `normalize_steps` calls over a
  symbolic four-step input exhausted the 8 GiB cgroup cap twice (length 4, with
  and without assertion-reach checks) and once at length 3, so the harness ran
  out of memory three times. Normal form and rootedness still run at length 4
  and both verify; idempotence at length 2 verifies, and the unbounded proptest
  covers longer sequences. This is the re-scope allowed by the plan's
  Proof-effort tolerance. Date/Author: 2027-01-02, implementation agent.

## Outcomes & retrospective

Not started.

## Context and orientation

Whitaker is a suite of Dylint lints. Dylint loads lint libraries into a custom
rustc driver. Each lint lives in its own crate under `crates/`, and the
aggregated library `whitaker_suite` (in `suite/`) contains them all.
`whitaker-installer` (in `installer/`) builds and installs the libraries, and
the root `whitaker` binary runs them (`whitaker check`). A **standard** lint
always runs. An **experimental** lint is compiled into every suite but gets a
pass only when the linted repository names it under `[whitaker] experimental` in
`dylint.toml` (ADR 0014). The current experimental set is
`macro_aware_cognitive_complexity`, `missing_docs_in_test_functions`,
`rstest_helper_should_be_fixture`, and `string_continuation_style`.

Terms used in this plan:

- _Integration-test crate_: one crate Cargo builds from `tests/<name>.rs` or
  `tests/<name>/main.rs`. Its root file is the _harness root_.
- _Support module_: a module loaded from its own file, for example
  `tests/common/mod.rs` declared by `mod common;`.
- _`#[path]` edge_: `#[path = "x.rs"] mod m;`, which loads a module from an
  explicit file path.
- _Early lint pass_: a lint that runs over the parsed and macro-expanded AST,
  before type checking.
- _Lint level attribute_: `allow`, `expect`, `warn`, `deny`, or `forbid`.
- _Lexical normalization_: removing `.` and resolving `..` by editing the
  component list, without consulting the filesystem.
- _Kernel_: a pure, compiler-free decision function in `whitaker-common`.

Files to read first:

- `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`
  §3 and §7 for the rule contract and rollout constraints.
- `docs/adrs/adr-0014-per-lint-experimental-opt-in.md`,
  `adr-0013-node-origin-provenance-classifier.md`,
  `adr-0019-early-lint-pass-position-proof.md`, and
  `adr-0015-brain-trust-lint-driver-interfaces.md`.
- `crates/string_continuation_style/` as the reference early pass:
  `src/driver/mod.rs` (`impl_early_lint!` in a `declaration` module with a
  scoped `missing_docs` expectation; configuration and localizer loaded in
  `check_crate`), `src/driver/edit_policy.rs` (the helper this plan promotes),
  `src/diagnostics.rs` (`load_localizer`, emission), and `tests/support/ui.rs`
  (per-locale UI runs through `run_in_locale_child`).
- `crates/missing_docs_in_test_functions/` as the newest experimental lint.
- `common/src/node_origin/` and
  `crates/whitaker_lint_core/src/hir/node_origin/` for the kernel-plus-adapter
  split.
- `common/src/experimental.rs`, `suite/src/lints.rs`, `suite/src/driver.rs`
  (`experimental_passes()`), `suite/Cargo.toml`, and
  `installer/src/resolution.rs` for registration.
- `common/locales/en-GB/string_continuation_style.ftl`,
  `docs/translators-guide.md`, and `common/tests/i18n_catalogue_parity/`.
- `common/src/test_support/fixtures.rs` (`copy_directory`) and
  `crates/whitaker_lint_core/src/testing/ui/`.
- `scripts/run-verus.sh`, `scripts/run-kani.sh`, the `Makefile` targets
  `verus*` and `kani*`, `.github/workflows/proofs.yml`, and
  `verus/node_origin.rs` with `verus/string_continuation_rewrite.rs` as house
  style for proofs.
- `docs/developers-guide.md` sections "Standard vs Experimental Lints",
  "Adding a new lint", "UI test fixtures", "Writing an early pass", "Verus
  scope and trust boundary", "Writing Kani harnesses", "Nextest filter
  validation", and the mutation-testing section.

Required references for implementers: `docs/whitaker-dylint-suite-design.md`
(§3 per-lint sections and §5 the aggregated suite),
`docs/whitaker-clone-detector-design.md` (the proof-strategy precedent for pure
kernels with Verus and Kani), `docs/rust-testing-with-rstest-fixtures.md`,
`docs/rust-doctest-dry-guide.md`,
`docs/complexity-antipatterns-and-refactoring-strategies.md`, and
`docs/rstest-bdd-users-guide.md`.

Skills to load while implementing: `rust-router`, then `rust-unit-testing` for
test shape, `proptest`, `kani`, and `verus` for the verification milestones,
`rust-unused-code` for the `dead_code` semantics this lint reasons about,
`nextest` for filters, `arch-decision-records` for the ADR, `localization-docs`
for the catalogues, `execplans` to keep this document current,
`commit-message`, and `en-gb-oxendict-style` for prose. Use the `codegraph-mcp`
skill for call-graph questions and `firecrawl-mcp` for any further web research.

## Conformance basis

Upstream artefacts:

- `TDD`:
  `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`
  as at `origin/main` `339e3136` (2026-12-13), status "Proposed".
- `RM`: `docs/roadmap.md` at `339e3136`, item 11.1.1.
- `ADR-0014`: per-lint experimental opt-in.
- `ADR-0013`: node-origin provenance classifier.
- `DSD`: `docs/whitaker-dylint-suite-design.md` §3 and §5.
- `DG`: `docs/developers-guide.md` §"Adding a new lint" and §"Verus scope and
  trust boundary".
- No Terms of Reference exists for this work. This plan creates one ADR for
  `DEC-003` and `DEC-004` (see `EP-M5`).

Traced requirements (identifiers are assigned by this plan):

- `TDD-R1` (§3): fire on `#![allow(dead_code)]`, item-level
  `#[allow(dead_code)]`, `#[expect(dead_code)]`, and other dead-code
  suppressions.
- `TDD-R2` (§3): restrict to test-support code reachable from integration-test
  targets through `mod` and `#[path]` edges, with suppressions "in scope".
- `TDD-R3` (§3): in plain Dylint mode, emit a lightweight warning that the
  suppression needs workspace analysis.
- `TDD-C1` (§7): report only; no automatic code movement or deletion.
- `TDD-C2` (§7): do not present `expect(dead_code)` as the remedy.
- `TDD-R7` (§7 rollout, first step, in part): add this lint crate and wire the
  lightweight detector into the suite. The "shared analyser crate or module" in
  that step is the workspace engine of §4, which belongs to 11.1.3 and 11.2.
  This plan adds classification kernels only and does not decide the analyser's
  location. The second lint crate is 11.1.2.
- `ADR-0014-R1`: experimental lints register through `EXPERIMENTAL_LINTS` and
  `experimental_passes()`, with no per-lint feature.

Trace:

```plaintext
TDD-R1 -> EP-M1 (suppression kernel) -> SC-1..SC-3; UI fail_* fixtures
TDD-R2 -> EP-M1 (layout and decision kernels) + EP-M2 (AST placement walk)
       -> TL-1..TL-3, RD-1; BDD scope feature; UI fail_dominating_*, fail_path_edge, pass_harness_local_*
TDD-R3 -> EP-M2 (diagnostics) -> insta snapshots; UI .stderr
TDD-C1, TDD-C2 -> EP-M2 (diagnostics) -> snapshot review: no suggestion; help never offers expect(dead_code)
TDD-R7, ADR-0014-R1 -> EP-M3 (registration) -> suite registration tests; installer equality test; contracts
DEC-005 -> EP-M1 (lexical_path) + EP-M4 (proofs) -> string_continuation_style suites unchanged; LP-NF, LP-R, LP-C
```

## Verification plan

The work introduces one shared helper with an unbounded input domain (the
lexical normalizer) and two small kernels with finite decision structures. The
compiler adapter adds one structural invariant: each suppression is reported at
most once. Diagnostics formatting and registration plumbing introduce no
invariants, and are covered by snapshots and existing registration tests.

The proof sketch below was written before the interface and was used to shape
it: the normalizer core is a left fold over steps, generic in the name type,
because that is the form in which the lemmas are stated. The lemma statements
are hypotheses about the eventual proof. Implementation may refine or split
them, and every such change is recorded in `Decision log`.

### Abstract model

A path is a finite sequence of steps
`Step ::= Root | Current | Parent | Name(n)`, for an opaque name type. `Root`
stands for a platform prefix together with the root directory.

Normalization `N : Seq<Step> -> Seq<Step>` is a left fold with a stack. `Root`
resets the stack to `[Root]`. `Current` does nothing. `Parent` pops a `Name` if
the top is a `Name`, does nothing if the top is `Root`, and otherwise pushes
`Parent`. `Name(n)` pushes.

Normal form `NF(s)` holds when `s` is `[Root] ++ Name*` or `Parent* ++ Name*`.

Anchoring `A(w, p)` is `p` when `p` begins with `Root`, and `w ++ p` otherwise.
It is defined only when `w` begins with `Root`.

Root classification `R(s)`, for a normalized sequence `s`, returns
`DirectoryMain` when `s` ends with `[Name("tests"), Name(x), Name("main.rs")]`,
otherwise `FlatFile` when it ends with `[Name("tests"), Name(f)]` and `f` ends
in `.rs` with a non-empty stem, otherwise nothing.

Suppression classification `C(level, names)` returns `Some(k)` when
`level ∈ {Allow, Expect}` and `names` contains `dead_code`,
`unused_tuple_struct_fields`, or `unused`. `k` is the most specific present.
Otherwise it returns `None`.

Report decision `D(suppression, placement, origin)` holds when `suppression` is
`Some`, `placement ∈ {InSupport, Dominating}`, and `origin` is authored.

### Obligations

- Obligation `LP-NF` (normal form): for every `p`, `NF(N(p))`.
  - Method: Verus proof over `Seq<Step>`, by induction on the fold.
  - Rationale: holds for paths of any length. A bounded check alone would not
    cover long `../` chains.
  - Artefact: `verus/lexical_path_normalization.rs`,
    `lemma_normalize_normal_form`.
  - Non-vacuity: `normalize` is total with no `requires`. Witness lemmas
    prove `N([Root, Name(a), Parent, Current, Name(b)]) == [Root, Name(b)]`,
    `N([Parent, Name(a)]) == [Parent, Name(a)]`, and
    `N([Name(a), Root, Parent]) == [Root]`. Negative control: changing the
    `Parent`-on-`Root` branch to push `Parent` must make the lemma fail (via
    `[Root, Parent]`).

- Obligation `LP-R` (rootedness): if `p` begins with `Root`, then `N(p)`
  begins with `Root` and every later step is a `Name`.
  - Method: Verus; a corollary of `LP-NF` plus "a `Root` stays at the bottom
    of the stack".
  - Rationale: this is the property the classifier and
    `string_continuation_style`'s `starts_with` containment check rely on: an
    anchored path normalizes to an absolute path with no `.` or `..`.
  - Negative control: making `Root` push instead of reset must make the lemma
    fail (via `[Root, Name(a), Root]`).

- Obligation `LP-C` (compositionality): `N(N(p) ++ q) == N(p ++ q)` for all
  `p` and `q`.
  - Method: Verus, by induction on `q`, using "`N` is the identity on normal
    forms" (which needs `LP-NF`).
  - Rationale: this is the substantive lemma. It yields, as corollaries
    proved in the same file: idempotence `N(N(p)) == N(p)` (`q = []`);
    `N(p ++ [Current] ++ q) == N(p ++ q)`; and
    `N(p ++ [Name(x), Parent] ++ q) == N(p ++ q)`. The last two are spelling
    independence: inserting `./` or `x/../` anywhere does not change the
    result, so `a/../tests/x.rs` and `tests/x.rs` classify alike. The first
    draft proposed a suffix lemma, `N(p ++ [Name]) == N(p) ++ [Name]`. Review
    showed it is one unfolding of the definition and proves nothing, so it is
    dropped.
  - Non-vacuity: universally quantified with no premise. Witness:
    `p = [Parent, Parent, Name(a), Parent]`, `q = [Name(b)]`.

- Obligation `LP-B` (model-to-code bridge): the production
  `normalize_steps::<u8>` satisfies `NF`, `LP-R`, and idempotence on every step
  sequence of length up to 4.
  - Method: Kani harnesses in `common/src/lexical_path/verification.rs` under
    `#[cfg(kani)]`, over a fixed `[PathStep<u8>; 4]` with a symbolic length.
    The module is named `verification` because the mutation workflow already
    excludes `verification::` paths.
  - Rationale: following `DG` §"Verus scope and trust boundary", Verus proves
    an implementation-shaped model and Kani checks the compiled code.
  - Evidence: `make kani-lexical-path` reports `VERIFICATION:- SUCCESSFUL`
    for each harness.
  - Non-vacuity: `kani::cover!` must report SATISFIED for "result contains
    `Parent`", "result starts with `Root`", and "input contained `Current`".
    Seeded fault: making `Root` push instead of reset must fail the
    rootedness harness.

- Obligation `LP-D` (adapter agreement): for generated absolute working
  directories and paths of up to 12 components, `anchor_and_normalize(w, p)`
  equals the pre-promotion `absolute_path(w, p)`, which is kept as a test
  oracle in the proptest module. `anchor_and_normalize` returns `None` for a
  relative `w`. Converting a path to steps and back is the identity on
  normalized absolute paths.
  - Method: proptest in `common/src/lexical_path/props.rs`, plus an `rstest`
    table, including a `cfg(windows)` table for `C:\x`, `\x`, and `C:x`. The
    `windows-compat` CI job is the evidence for that table.
  - Rationale: covers the `camino` adapter, including the merging of a
    Windows prefix and root directory into one `Root` step, which the Verus
    model and Kani bound do not.
  - Non-vacuity: by construction, not by sampling thresholds. Separate
    strategies generate paths that always contain a `..` that pops a name,
    always contain a `..` at the root, and always contain `.`.

- Obligation `SC-1` (suppression classification depends only on the set of
  names): `C(level, names)` is invariant under permutation and duplication of
  `names`.
- Obligation `SC-2` (level gate): `C(level, names) = None` for every
  `level ∈ {Warn, Deny, Forbid}`.
- Obligation `SC-3` (monotonicity): if `C(level, ns) = Some(_)`, then
  `C(level, ns ++ ms) = Some(_)`.
  - Method for all three: exhaustive enumeration in a unit test over the
    seven names `dead_code`, `unused`, `unused_tuple_struct_fields`,
    `warnings`, `unused_imports`, `clippy::dead_code`, and `missing_docs`,
    every list of length 0 to 4 (2,801 lists), and all five levels. The
    domain is finite and small, so enumeration is complete where sampling
    would not be. A named `rstest` table documents the representative cases,
    including `warnings` and `clippy::dead_code` returning `None`.
  - Non-vacuity: the enumeration asserts that each `Some(k)` class and `None`
    occurs.

- Obligation `TL-1` (root classification is spelling-independent):
  inserting `./` or `x/../` segments into a root path does not change
  `IntegrationTestRoot::classify`.
  - Method: proved for the model by `LP-C`'s corollaries, because `R` is a
    function of the normalized sequence. Sampled through the real adapter by
    proptest.
  - Non-vacuity: one strategy generates only positive roots and one only
    negative roots.

- Obligation `TL-2` (anchoring is needed and applied): a root given as
  `main.rs` with working directory `/w/tests/x` classifies as `DirectoryMain`,
  and `a.rs` with working directory `/w/tests` as `FlatFile`.
  - Method: `rstest` cases.

- Obligation `TL-3` (shape table): the classifier accepts exactly the shapes
  in `DEC-003`.
  - Method: `rstest` table. Positive: `tests/a.rs`, `/w/crate/tests/a.rs`,
    `tests/a/main.rs`, `./tests/a.rs`, `x/../tests/a.rs`,
    `tests/tests/main.rs`. Negative: `src/lib.rs`, `src/main.rs`,
    `tests/a/b.rs`, `tests/a/b/main.rs`, `tests.rs`, `tests/a.txt`,
    `tests/.rs`, `benches/a.rs`, `examples/a.rs`, `tests2/a.rs`, and
    `mytests/a.rs`.

- Obligation `RD-1` (report decision table): `D` is true exactly for
  `Some(_) × {InSupport, Dominating} × Authored`.
  - Method: exhaustive `rstest` table over the small finite domain, plus the
    behaviour-driven scenarios in `Validation and acceptance`, which call the
    same function the adapter calls.

- Obligation `AD-1` (report at most once): each attribute produces at most one
  diagnostic, including when a derive clones it.
  - Method: `check_crate` builds one `HashMap<AttrId, Placement>` of in-scope
    attributes, and `check_attribute` reports only after _removing_ the entry.
    "At most once" therefore holds by construction. UI fixtures
    `fail_allow_on_derived_struct` and `fail_dominating_and_inner` (a root
    `#[allow(dead_code)] mod common;` whose file also starts with
    `#![allow(dead_code)]`: exactly two warnings, one per attribute) check it.
  - Rationale: a structural property of the adapter. A proof tool adds
    nothing over construction plus targeted fixtures.

- Obligation `AD-2` (governed lint level): a finding is suppressed by
  `#[allow(test_support_dead_code)]` on the attribute's owning node.
  - Method: UI fixture `pass_allowed_by_lint_level`.

Axioms, which are not verified here:

- `X-1`: Cargo builds `tests/<name>.rs` and `tests/<name>/main.rs` as
  separate integration-test crates (the Cargo Book, "Cargo Targets").
- `X-2`: `dead_code` belongs to the `unused` group, and
  `unused_tuple_struct_fields` is renamed to `dead_code`
  (`rustc_lint/src/lib.rs:297-316, 375`).
- `X-3`: rustc's early lint walker pushes node lint levels before visiting
  that node's attributes. Re-checked by `AD-2`.
- `X-4`: `ast::AttrId` is unique per parsed attribute. Clones made by derives
  share it.
- `X-5`: compiletest skips `auxiliary/` and `compiletest-ignore-dir`
  directories.

Where Verus is and is not warranted (`DEC-010`): Verus is used only for the
lexical normalizer. It is the one piece with an unbounded input domain, its
compositionality lemma is not obvious from the definition, and it is shared
infrastructure that two lints now depend on. The suppression classifier and
report decision have small finite domains, so exhaustive enumeration already
gives complete assurance, and a Verus proof there would restate the definition.
The root-shape classifier is a suffix match whose only subtle property,
spelling independence, is inherited from `LP-C`. The adapter, diagnostics,
Fluent messages, and registration are integration plumbing, verified by UI
tests, snapshots, and registration tests.

Proof and tests are related as follows. Verus establishes the semantic
properties of the model for all inputs. Kani ties the compiled core to the
model up to a bound. Proptest covers the `camino` adapter and platform path
shapes. UI tests cover what the compiler actually reports. None replaces
another.

Mutation testing: `.github/workflows/mutation-testing.yml` already runs
`cargo-mutants` with nextest. `EP-M3` adds the new crate to its `paths` and the
driver modules to its `exclude-globs`, mirrored in
`tests/workflow_contracts/mutation_scope.py`. Hand mutations are kept only as
the Verus and Kani negative controls above.

## Plan of work

### Stage A: prototype and confirm (no production code)

This stage is a prototype. Work on a local throwaway branch `11-1-1-probe`, cut
from this branch and never pushed. Do not build in `/tmp`. Add a scratch lint
crate, `crates/zz_attribute_probe`, with an early pass that emits a warning for
every attribute, naming its style, its `AttrId`, the result of
`is_generated(span)`, and `span.from_expansion()`. Run it through
`dylint_testing::ui::Test::src_base` with `.rustc_flags(["--test"])` on a tree
staged in a temporary directory as `<tmp>/tests/probe.rs` and
`<tmp>/tests/support/mod.rs`, with a `compiletest-ignore-dir` file in
`<tmp>/tests/support/`. Confirm and record in `Surprises & discoveries`:

1. Inner attributes of `support/mod.rs` reach `check_attribute`, and an
   `#[allow(probe)]` on the `mod` item silences them. (Go/no-go.)
2. `cx.sess().local_crate_source_file()` then `.local_path()` gives the root
   path. Record its shape under compiletest (expected absolute) and under a real
   `cargo dylint` run on a two-file scratch package (expected relative to the
   working directory).
3. `ModKind::Loaded(_, Inline::No { .. }, _)` identifies the out-of-line
   module, and its item's attribute list holds both the outer attributes from
   the root and the inner attributes from the file. (Go/no-go.)
4. Provenance for the four cases in `DEC-007`, plus an attribute in an
   `include!`d file.
5. `#![allow(warnings)]` silences a warning emitted at that attribute, as
   `DEC-006` assumes. If it does not, record that and revisit `DEC-006`.
6. What rustc itself emits for `#[expect(dead_code)]` on a dead helper under
   compiletest's flags.
7. That the per-locale child-process runner used by
   `string_continuation_style` works with a staged `src_base`.

If either go/no-go item fails, stop (see `Tolerances`). Delete the probe branch
before `EP-M1`.

### `EP-M1`: shared kernels in `whitaker-common`

Work test-first throughout: write the failing test, see it fail for the stated
reason, then implement.

1. Promote the normalizer. Create `common/src/lexical_path/` with a
   crate-private `PathStep<N>` and `normalize_steps`, the `camino` adapter, and
   the public `anchor_and_normalize`. Move the normalization cases out of
   `crates/string_continuation_style/tests/support/edit_policy_tests.rs` into
   `common/src/lexical_path/tests.rs`, add `LP-D`, and make `SourceEditPolicy`
   call the shared function. A `None` result (relative working directory) makes
   the policy refuse the edit. Commit as a refactor: "Promote lexical path
   normalization to whitaker-common".
2. Write `verus/lexical_path_normalization.rs` with the model and the three
   witness lemmas, which verify by computation. Wire the `lexical-path` group
   into `scripts/run-verus.sh` (its own arm, the `all` arm, and the group
   allow-list), add `verus-lexical-path` to the `Makefile` (and `.PHONY`), and
   update `tests/workflow_contracts/verus_runner_contract_test.py` if it pins
   the group list. Commit. The unproved lemmas are not committed: their
   statements stay in this plan until `EP-M4`.
3. Add `common/src/test_support_dead_code/` (named for the feature, per
   "group by feature", and distinct from the existing `common/src/test_support`
   UI helpers) with three sub-modules:
   - `suppression`: `LintLevel`, `LintLevelAttribute`, `DeadCodeCoverage`,
     `DeadCodeSuppression`, and `dead_code_suppression`. Tests: `SC-1` to
     `SC-3`.
   - `layout`: `HarnessShape`, `IntegrationTestRoot::classify`. Tests: `TL-1`
     to `TL-3`.
   - `decision`: `Placement`, `should_report`. Tests: `RD-1`.
4. Add `common/tests/features/test_support_dead_code_scope.feature` and
   `common/tests/test_support_dead_code_scope_behaviour.rs` (`rstest-bdd`).
   Steps call `IntegrationTestRoot::classify`, `dead_code_suppression`, and
   `should_report` directly. Assertions live in `then` steps only.

Red evidence for steps 3 and 4: the focused nextest run fails, naming the
stubbed functions. Use the filter forms in `docs/developers-guide.md` §"Nextest
filter validation" and confirm the run executed a non-zero number of tests.

### `EP-M2`: the lint crate

1. Locale catalogues first. Add
   `common/locales/<tag>/test_support_dead_code.ftl` for all 35 tags, with the
   message `test_support_dead_code` and attributes `.note`, `.note-dominating`,
   and `.help`. Add the variable row to `docs/translators-guide.md`, and any
   `typos.local.toml` phrase exceptions. Gate:
   `cargo nextest run -p whitaker-common` and `make spelling`. Commit.
2. Create `crates/test_support_dead_code` with:
   - `Cargo.toml` copied in shape from `crates/string_continuation_style`,
     with features `dylint-driver` and `constituent`, and
     `[lints] workspace = true`.
   - `src/lib.rs`: the crate doc,
     `#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]`, and the
     `driver` and `diagnostics` modules.
   - `src/driver/mod.rs`: the `declaration` module with `impl_early_lint!`
     (`pub TEST_SUPPORT_DEAD_CODE, Warn, "…"`), and `TestSupportDeadCode`
     holding the in-scope attribute map and the localizer. `check_crate`
     classifies the root. If it is an integration-test root, it runs the
     placement walk and loads the localizer. `check_attribute` removes the
     attribute's entry, lowers the attribute, asks `should_report`, and emits.
   - `src/driver/lowering.rs`:
     `fn lint_level_attribute(attr: &ast::Attribute) -> Option<LintLevelAttribute>`.
     Single-segment attribute paths only. Take the names from
     `meta_item_list()`, skipping a trailing `reason = "…"`, and keep
     tool-qualified paths as non-matching names.
   - `src/driver/placement.rs`: an `ast::visit::Visitor` that records
     `Placement::InSupport` for every attribute visited inside an out-of-line
     module (including that module's own merged inner attributes) and
     `Placement::Dominating` for attributes on the crate, on an out-of-line
     `mod` declaration's outer position, and on inline modules whose subtree
     contains an out-of-line module. Inner and outer attributes of an
     out-of-line module are told apart by `attr.style`.
   - `src/diagnostics.rs`: the pure `DiagnosticText` rendering (`primary`,
     `note`, `help`) from a finding and a `Localizer`, plus emission through
     the compiler, as in `string_continuation_style`. The module's display path
     comes from the attribute's source file name relative to the working
     directory.
   - `tests/ui.rs` and `tests/support/ui.rs`: the staged-tree runner
     described in `Validation and acceptance`. Check the harness test names
     against the serialized-UI filter in `.config/nextest.toml` (both
     profiles) and extend the filter,
     `tests/workflow_contracts/nextest_lanes.py`, and
     `crates/whitaker_lint_core/tests/nextest_ui_filter.rs` if they do not
     match.
3. Add each UI fixture red first, with its `.stderr` written by hand from the
   design, observe it fail because no diagnostic is emitted, then make it green.
4. Add the insta snapshots and the `rstest` unit tests for `lowering` (these
   need the `dylint-driver` feature and run in the crate's own test target).

### `EP-M3`: experimental registration

Start with the two `rg` sweeps in `Risks`, then work through this checklist.
"Add" means the lint must appear. "Keep out" means it must not.

- `common/src/experimental.rs` `EXPERIMENTAL_LINTS`, and the case tables in
  `common/src/experimental_tests.rs`: add.
- `installer/src/resolution.rs` `EXPERIMENTAL_LINT_CRATES` and its
  expected-list tests: add. `LINT_CRATES`: keep out.
- `installer/src/bin/package_lints.rs` `PINNED_INSTALLER_LINT_CRATES`: keep
  out.
- `installer/src/cli/mod.rs` help text and `installer/README.md`: add.
- `suite/Cargo.toml`: optional dependency with
  `features = ["dylint-driver", "constituent"]`, and `dep:` in the suite's
  `dylint-driver` feature. No `experimental-*` alias.
- `suite/src/lints.rs`: `SUITE_LINTS` descriptor with `PassKind::Early`,
  `SUITE_LINT_DECLS`, the doctest name lists, and the hard-coded experimental
  count (4 becomes 5).
- `suite/src/driver.rs`: `early_pass::<TestSupportDeadCode>(…)` in
  `experimental_passes()`.
- `suite/tests/registration.rs` and the `suite_registration_*.feature` files:
  extend.
- `Makefile`: `DOCTEST_EXCLUDES` (the crate links `rustc_private`), mirrored
  in the `make test` description in `AGENTS.md`. `LINT_CRATES`: keep out.
- `.github/workflows/rolling-release.yml` `LINT_CRATES`: keep out
  (`tests/workflow_contracts/lint_crate_list_contract_test.py` enforces this).
- `.github/workflows/mutation-testing.yml` `paths` and `exclude-globs`, and
  `tests/workflow_contracts/mutation_scope.py`: add.
- `dylint.toml`: do not opt this repository in during this change. Dogfooding
  is a separate decision, because Whitaker's own `tests/` support modules may
  carry suppressions that need the 11.2 analysis to resolve.
- `Cargo.lock`.

### `EP-M4`: proofs

Add the lemmas to `verus/lexical_path_normalization.rs` one at a time, each
with its proof in the same commit: `LP-NF`, then `LP-R`, then `LP-C` and its
corollaries. Record each negative-control run in `Artefacts and notes`. Then
add the Kani harnesses (`LP-B`): a `lexical-path` runner function in
`scripts/run-kani.sh`, called from the no-argument path that `make kani` uses, a
`kani-lexical-path` target in the `Makefile`, and the matching entries in
`tests/workflow_contracts/kani_runner_contract_test.py` and
`kani_selection_contract_test.py`. `.github/workflows/proofs.yml` already
triggers on `common/**` and `verus/**`.

If a lemma statement turns out to be false or to need strengthening, change the
statement in this plan first, with the counterexample, then the proof.

### `EP-M5`: documentation, refactor review, and gates

Make these documentation edits, each a small commit:

- `docs/users-guide.md`: add the lint to the experimental overview and count,
  and add a per-lint section with an example, how to enable it, the need to
  lint test targets (`whitaker check --tests` or `--all-targets`), the scope
  rules from `DEC-003`, `DEC-004`, and `DEC-006`, and the v1 limitations.
- `README.md` and `installer/README.md`: experimental lint lists and counts.
- `docs/developers-guide.md`: the experimental set; `lexical_path` and
  `test_support_dead_code` kernels, each with scope, permitted callers, and
  re-use policy; the staged-tree UI runner; and the new proof targets.
- `docs/whitaker-dylint-suite-design.md`: a new §3.11 for the lint, recording
  `DEC-001` (citing ADR 0019) and `DEC-007` (citing ADR 0013).
- `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`:
  a short implementation note under §3 recording `DEC-003`, `DEC-004`, and
  `DEC-006`, referencing the new ADR.
- A new ADR for `DEC-003` and `DEC-004` (how the fast detector identifies
  integration-test crates and governed support modules, with the rejected
  alternatives). Allocate the number only now: fetch every remote branch, list
  `docs/adrs` on each, and take the next free number. At the time of writing
  0001 to 0025 and 0029 are taken. Add it to `docs/contents.md`.
- `docs/repository-layout.md`: the new crate and kernel modules.
- `CHANGELOG.md`, and the migration guide for the next release if one exists
  by then (`docs/v0-4-0-migration-guide.md` is the precedent).
- `docs/roadmap.md`: mark 11.1.1 done, last, after every gate passes.

Then review the changed code against the `AGENTS.md` refactoring heuristics and
run `~/.local/bin/cs check` on each touched Rust file. Commit any refactor
separately. Finally, delegate the full gate sequence to `scrutineer`.

## Milestones and plateaus

- `EP-M1`: shared kernels.
  - Requirements: `TDD-R1`, `TDD-R2` (pure part), and `DEC-005`.
  - Acceptance: the `string_continuation_style` suites pass unchanged; the
    kernel tests, enumerations, proptests, and behaviour scenarios pass; and
    `make verus-lexical-path` verifies the model and witnesses.
  - Conformance check: kernels free of `rustc_*`; no new dependency; no
    public-signature change; step types crate-private.
  - Recovery: additive modules plus one refactor commit; revert per commit.
  - Remaining gaps: compiler adapter; lemmas.
  - Compatibility decision: none. The promoted helper was private.

- `EP-M2`: the lint crate emits correct diagnostics in UI tests.
  - Requirements: `TDD-R1`, `TDD-R2`, `TDD-R3`, `TDD-C1`, and `TDD-C2`.
  - Acceptance: every `fail_*` fixture's `.stderr` matches, every `pass_*`
    fixture is silent, the snapshots are reviewed and accepted, and the locale
    parity and quality suites pass.
  - Conformance check: the early pass follows `DEC-001`; no suggestion is
    attached; the help text does not offer `expect(dead_code)`.
  - Recovery: the crate is not yet registered, so reverting it affects
    nothing else.
  - Remaining gaps: suite registration.
  - Compatibility decision: none.

- `EP-M3`: experimental registration.
  - Requirements: `TDD-R7` and `ADR-0014-R1`.
  - Acceptance: suite registration tests show the lint has a pass only when
    listed; the installer equality test passes; and
    `make test-workflow-contracts`, `make test-nextest-filter`, and
    `NEXTEST_PROFILE=ci make test` pass.
  - Conformance check: absent from every standard list; no per-lint feature.
  - Recovery: revert the registration commit.
  - Remaining gaps: proofs and documentation.
  - Compatibility decision: none. The lint is opt-in.

- `EP-M4`: proofs.
  - Requirements: `LP-NF`, `LP-R`, `LP-C`, and `LP-B`.
  - Acceptance: `make verus-lexical-path` reports every lemma verified with
    zero errors; the trusted-shortcut search in `Concrete steps` returns
    nothing; `make kani-lexical-path` reports each harness successful with
    every cover satisfied; `make verus` and `make kani` include the new group;
    and the negative controls are recorded.
  - Recovery: proofs are additive sidecars; revert per commit.
  - Compatibility decision: none.

- `EP-M5`: documentation, ADR, and roadmap.
  - Acceptance: `make markdownlint`, `make nixie`, and `make check-fmt` pass;
    roadmap 11.1.1 is ticked.

Each milestone ends with `make check-fmt`, `make lint`, and `make test`
passing, run sequentially by `scrutineer` with logs under `/tmp`. If
`scrutineer`'s run is killed by the harness limit while compile admission is
queued, run the gate from the main session in the background instead.

## Concrete steps

Run every command from the repository root.

1. Branch hygiene:

   ```sh
   git branch --show-current   # 11-1-1-test-support-dead-code-lint-crate
   git fetch origin && git merge-base --is-ancestor origin/main HEAD || git rebase origin/main
   ```

2. Focused loops while developing (log with `tee`):

   ```sh
   cargo nextest run -p whitaker-common -E 'test(lexical_path) | test(test_support_dead_code)' \
     2>&1 | tee /tmp/test-whitaker-11-1-1-kernels.out
   cargo nextest run -p test_support_dead_code --all-features 2>&1 | tee /tmp/test-whitaker-11-1-1-lint.out
   make verus-lexical-path 2>&1 | tee /tmp/verus-whitaker-11-1-1.out
   make kani-lexical-path 2>&1 | tee /tmp/kani-whitaker-11-1-1.out
   rg -nw 'assume|admit|assume_specification|external_body|external_fn_specification' \
     verus/lexical_path_normalization.rs   # must print nothing
   ```

   Expected end of the Verus log:
   `verification results:: N verified, 0 errors`. Expected Kani:
   `VERIFICATION:- SUCCESSFUL` per harness, with every `cover` reported
   `SATISFIED`. A new worktree has no Verus install; see
   `docs/developers-guide.md` for the prover installation targets.

3. Milestone gates (through `scrutineer`, one at a time):

   ```sh
   B=11-1-1-test-support-dead-code-lint-crate
   make fmt
   make check-fmt               2>&1 | tee /tmp/check-fmt-whitaker-$B.out
   make lint                    2>&1 | tee /tmp/lint-whitaker-$B.out
   make test                    2>&1 | tee /tmp/test-whitaker-$B.out
   make markdownlint            2>&1 | tee /tmp/markdownlint-whitaker-$B.out
   make nixie                   2>&1 | tee /tmp/nixie-whitaker-$B.out
   make test-workflow-contracts 2>&1 | tee /tmp/contracts-whitaker-$B.out
   ```

   `make markdownlint` runs `make spelling` first. From `EP-M3` onwards also run
   `make test-nextest-filter` and `NEXTEST_PROFILE=ci make test`. If `DEC-007`
   uses the `node_origin` adapter, run `make test-lint-core-gated`.

4. Commit after each green focused step and after each milestone gate, using
   imperative subjects such as "Add dead-code suppression classifier to
   whitaker-common".

## Validation and acceptance

Behaviour specification
(`common/tests/features/test_support_dead_code_scope.feature`):

```gherkin
Feature: Recognize dead-code suppressions that govern integration-test support modules

  Scenario: A file-level allow in a shared support module is reported
    Given a crate rooted at "tests/e2e_traces.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: An expectation with a reason is reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "expect(dead_code, reason = \"shared\")" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: The unused group covers dead code
    Given a crate rooted at "tests/wrap/main.rs" in working directory "/w"
    When an authored attribute "allow(unused)" is found in a support module
    Then it is reported as a suppression of "unused"

  Scenario: A harness-root attribute that dominates a support module is reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found dominating a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: A harness-local attribute is not reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found on harness-local code
    Then it is not reported

  Scenario: Raising the level is not a suppression
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "warn(dead_code)" is found in a support module
    Then it is not reported

  Scenario: A Clippy lint of the same name is not a suppression
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(clippy::dead_code)" is found in a support module
    Then it is not reported

  Scenario: The warnings group is outside version one
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(warnings)" is found in a support module
    Then it is not reported

  Scenario: A macro-generated attribute is not reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When a generated attribute "allow(dead_code)" is found in a support module
    Then it is not reported

  Scenario: A unit-test build of a library is out of scope
    Given a crate rooted at "src/lib.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is not reported

  Scenario: Parent-directory segments do not change the classification
    Given a crate rooted at "tests/../tests/smoke.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: A relative root is anchored at the working directory
    Given a crate rooted at "smoke.rs" in working directory "/w/tests"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"
```

UI fixtures. Each case is a directory
`crates/test_support_dead_code/ui/<case>/` holding a complete tree, for example
`tests/smoke.rs`, `tests/smoke.stderr`, and `tests/support/mod.rs`. The runner
is driven by an `rstest` case table giving the case directory, the root file's
relative path, and the rustc flags (default `--test`). For each case it copies
the tree into a fresh temporary directory with
`whitaker_common::test_support::copy_directory`, writes a
`compiletest-ignore-dir` file into every subdirectory of the root file's
directory, and runs
`dylint_testing::ui::Test::src_base(crate, <tmp>/<root's directory>)` in a
locale child process. Nothing is written back into `ui/`.

- `fail_inner_allow_in_support_module`: `mod support;` reaching
  `tests/support/mod.rs`, which starts with `#![allow(dead_code)]`.
- `fail_item_expect_in_support_module`:
  `#[expect(dead_code, reason = "…")]` on a helper function.
- `fail_dominating_mod_decl`: `#[allow(dead_code)] mod common;` in the root.
- `fail_dominating_crate_attr`: `#![allow(dead_code)]` in a root that
  declares `mod common;`. The dominating note is shown.
- `fail_dominating_inline_ancestor`:
  `#[allow(dead_code)] mod helpers { mod a; }`.
- `fail_dominating_and_inner`: exactly two warnings (`AD-1`).
- `fail_path_edge`: `#[path = "../shared/common.rs"] mod common;` reaching a
  file outside `tests/`, with an inner `#![allow(unused)]`.
- `fail_cfg_attr_expanded`: `#![cfg_attr(test, allow(dead_code))]`.
- `fail_allow_on_derived_struct`: one warning despite derive cloning (`AD-1`).
- `fail_renamed_alias`: `#[allow(unused_tuple_struct_fields)]`.
- `fail_directory_main`: root at `tests/suite/main.rs` with
  `tests/suite/helpers.rs`.
- `fail_harness_false`: built without `--test`, which shows `DEC-003` does not
  depend on `sess.opts.test`.
- `pass_harness_local_crate_attr`: `#![allow(dead_code)]` in a root with only
  inline modules.
- `pass_harness_local_inline_module`: an inline module with an inner
  `#![allow(dead_code)]`, beside an unsuppressed `mod common;`.
- `pass_warn_and_deny`: `#![warn(dead_code)]` and `#![deny(dead_code)]` in a
  support module.
- `pass_allow_warnings`: `#![allow(warnings)]` in a support module (`DEC-006`).
- `pass_macro_generated`: a `macro_rules!` that emits `#[allow(dead_code)]`.
- `pass_allowed_by_lint_level`: `#[allow(test_support_dead_code)]` on the
  `mod` item (`AD-2`).
- `pass_unit_test_crate`: root at `src/lib.rs`, built with `--test`, with a
  support module carrying `#![allow(dead_code)]`.

Locale UI runs: the `fail_inner_allow_in_support_module` case is also run under
`cy`, `gd`, and an unsupported tag that falls back to English, following
`string_continuation_style/tests/support/ui.rs`.

Snapshot tests (insta): one snapshot per locale for `en-GB`, `cy`, and `gd`,
each rendering the full matrix of coverage (`dead_code`, `unused`), level
(`allow`, `expect`), and placement (in support, dominating). The other 32
locales are covered by the parity and quality suites and by a test that renders
every message in every locale without a Fluent error (the
`every_locale_renders_the_lint_messages` pattern in
`crates/no_std_fs_operations`). A review check confirms that no help string
offers `expect(dead_code)`.

End-to-end evidence: the UI tests are the end-to-end path through the real
Dylint driver and rustc for compiler-observable behaviour. Suite registration
tests cover the opt-in. A Cargo-workspace end-to-end over real `tests/` layouts
is roadmap 11.3.3 and is out of scope here.

Quality criteria:

- Tests: `make test` and `NEXTEST_PROFILE=ci make test` pass, including every
  new kernel test, behaviour scenario, UI fixture, and snapshot.
- Verification: `LP-NF`, `LP-R`, and `LP-C` verified by Verus; `LP-B` by Kani;
  `LP-D` and `TL-1` by proptest; `SC-*` and `RD-1` by exhaustive enumeration;
  negative controls recorded.
- Lint: `make lint` passes with no new suppressions beyond the generated-code
  `missing_docs` expectation in the `declaration` module.
- Formatting and docs: `make check-fmt`, `make markdownlint` (which includes
  spelling), and `make nixie` pass.
- Contracts: `make test-workflow-contracts` and `make test-nextest-filter`
  pass.

## Idempotence and recovery

Every step is an additive file or a small edit, and each milestone is one or a
few commits, so `git revert` of a milestone's commits restores the previous
plateau. The UI runner works in temporary directories and never writes into
`ui/`. To bless a `.stderr`, copy it back by hand and re-run. Verus and Kani
runs are repeatable and keep their caches outside the worktree. The Stage A
probe lives on a local branch that is deleted, so nothing from it reaches this
branch.

## Artefacts and notes

Record here, during implementation: the Stage A probe findings; the Verus run
line; the negative-control results for `LP-NF`, `LP-R`, and `LP-B`; the
enumeration class counts for `SC-*`; and the UI `.stderr` for
`fail_inner_allow_in_support_module`.

`EP-M4` Verus run (2027-01-02, Verus 0.2026.03.17.a96bad0, direct
`.verus/0.2026.03.17.a96bad0/verus/verus verus/lexical_path_normalization.rs`):

- LP-NF stage (`13b090b4d`): `verification results:: 10 verified, 0 errors`.
- LP-R stage (`622bb7f78`): `verification results:: 19 verified, 0 errors`.
- LP-C stage (`e81b61a2f`): `verification results:: 28 verified, 0 errors`.
- Negative control LP-NF: making `Parent` on `Root` push instead of stay
  fails `lemma_step_stack_normal`, `lemma_normalize_from_step` and
  `lemma_fold_append` (3 errors).
- Negative control LP-R: making `Root` push instead of reset fails
  `lemma_step_stack_normal` and leaves the `Root` reset assert in
  `lemma_step_stack_rooted` unprovable (2 errors).
- Negative control LP-C: appending a spurious `Current` to the composition
  statement and both insertion corollaries fails 4 postconditions.

`EP-M4` Kani run (2027-01-02, Kani 0.67.0, `common/Cargo.toml`):

- `verify_normalize_steps_returns_normal_form`, unwind 9:
  `VERIFICATION:- SUCCESSFUL`, 5239 VCC(s) generated (1241 remaining); 3 cover
  properties `SATISFIED`; about 2 minutes.
- `verify_normalize_steps_rooted`, unwind 9: `VERIFICATION:- SUCCESSFUL`, 4861
  VCC(s); cover `normalized.len() > 1` `SATISFIED`.
- `verify_normalize_steps_idempotent`, re-scoped to length 2 (`DEC-014`),
  unwind 5: `VERIFICATION:- SUCCESSFUL`, 10054 VCC(s); about 3.7 minutes.
- Negative control LP-B: making `Root` push instead of reset fails
  `verify_normalize_steps_rooted` with "a rooted sequence must produce only
  names after Root".
- Inconclusive OOM attempts (8 GiB cgroup cap): length 4 idempotence twice
  (with and without `--no-assertion-reach-checks`) and length 3 once; a
  four-step harness whose input length was a symbolic slice bound instead of a
  `Current`-padded fixed array also ran out of memory before the fixed-array
  form was adopted.

Stage A probe (2027-01-02, branch `11-1-1-probe`, deleted):

- `cargo nextest run -p zz_attribute_probe --features dylint-driver --lib` with
  `RUSTFLAGS="-C prefer-dynamic -Z force-unstable-if-unmarked -D warnings"` and
  a raised nextest slow-timeout ran 7 compiletest fixtures (`probe.rs`,
  `allowed_mod.rs`, `warnings_scope.rs`, `expect_probe.rs`, `derive_dup.rs`,
  `extra.rs`, `included.rs`, `declared_with_outer_attr.rs`). The probe emitted
  notes/warnings rather than matching `.stderr`, so the fixtures failed on
  comparison output while the notes were recorded; the findings above come from
  the normalized stderr of those runs.
- Representative probe lines (excerpted):

  ```plaintext
  PROBE-CRATE root=Some("$DIR/probe.rs") working_dir=Some("$SRC_DIR") test_opt=true
  PROBE-ITEM line=19 kind=mod inline=out-of-line name=declared_with_outer_attr attrs=[AttrId(5):outer,AttrId(18):inner]
  PROBE-ATTR line=50 id=AttrId(25) style=outer name=allow path=["allow"] meta=["dead_code"]:Word generated=true from_expansion=true
  ```

  The last line is the `macro_rules!` case.
- Real-driver run: `cargo check --offline` with
  `RUSTC_WORKSPACE_WRAPPER=<dylint-driver>` and
  `DYLINT_LIBS='["<abs toolchain-qualified .so>"]'` gave
  `PROBE-CRATE root=Some("src/main.rs") working_dir=Some("<package root>")
  test_opt=false`.
- No production file was changed on the probe branch; no probe artefact reached
  `11-1-1-test-support-dead-code-impl`.

## Interfaces and dependencies

In `common/src/lexical_path/mod.rs`:

```rust
/// One lexical component of a path, generic over the name representation so
/// that the Kani bridge can instantiate it with `u8`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathStep<N> { Root, Current, Parent, Name(N) }

pub(crate) fn normalize_steps<N: Clone>(steps: &[PathStep<N>]) -> Vec<PathStep<N>>;

/// Returns `None` unless `working_dir` is absolute.
pub fn anchor_and_normalize(working_dir: &Utf8Path, path: &Utf8Path) -> Option<Utf8PathBuf>;
```

The adapter keeps the platform prefix and root text aside and maps them to the
single `Root` step, so `C:\x` has one `Root`.

In `common/src/test_support_dead_code/`:

```rust
// suppression.rs
pub enum LintLevel { Allow, Expect, Warn, Deny, Forbid }
impl LintLevel { pub fn from_attribute_name(name: &str) -> Option<Self>; }

/// A lint-level attribute: its level and the lint paths it names, as written.
pub struct LintLevelAttribute { /* level, names */ }
impl LintLevelAttribute { pub fn new(level: LintLevel, names: impl IntoIterator<Item = String>) -> Self; }

pub enum DeadCodeCoverage { DeadCode, RenamedAlias, UnusedGroup }
pub enum SuppressingLevel { Allow, Expect }
pub struct DeadCodeSuppression { /* level, coverage */ }

pub fn dead_code_suppression(attribute: &LintLevelAttribute) -> Option<DeadCodeSuppression>;

// layout.rs
pub enum HarnessShape { FlatFile, DirectoryMain }
pub struct IntegrationTestRoot { /* normalized absolute root, shape */ }
impl IntegrationTestRoot {
    pub fn classify(working_dir: &Utf8Path, crate_root: &Utf8Path) -> Option<Self>;
}

// decision.rs
pub enum Placement { HarnessLocal, InSupport, Dominating }
pub fn should_report(
    suppression: Option<DeadCodeSuppression>,
    placement: Placement,
    origin: NodeOrigin,
) -> Option<Finding>;
```

`NodeOrigin` is the existing `whitaker_common::node_origin::NodeOrigin`. An
empty lint name never matches a suppressing name.

In `crates/test_support_dead_code/src/driver/mod.rs`:

```rust
pub struct TestSupportDeadCode {
    in_scope: HashMap<ast::AttrId, Placement>,
    localizer: whitaker_common::Localizer,
}
impl EarlyLintPass for TestSupportDeadCode {
    fn check_crate(&mut self, cx: &EarlyContext<'_>, krate: &ast::Crate);
    fn check_attribute(&mut self, cx: &EarlyContext<'_>, attr: &ast::Attribute);
}
```

Dependencies: no new crates. New development-dependency edges in
`whitaker-common`, if not already present: `googletest`, `pretty_assertions`,
`insta`, and `proptest` (workspace pins).

## Revision notes

- 2026-11-11: initial draft from the planning agent and the Wyvern
  reconnaissance team.
- 2026-12-13: revised after rebasing onto `origin/main` (`339e3136`), a second
  Wyvern reconnaissance over the new tree, and a three-reviewer expert panel
  (compiler internals, verification strategy, architecture and delivery).
  Changes, and their effect on the remaining work:
  - Registration rewritten for ADR 0014 (run-time opt-in, no per-lint
    feature); the checklist of sites grew.
  - Scope widened to harness-root attributes that dominate support modules
    (`DEC-004`), and membership is now decided structurally from the AST
    rather than by comparing paths.
  - `warnings` dropped from v1 because the finding would silence itself
    (`DEC-006`); `unused_tuple_struct_fields` added.
  - Deduplication added for derive-cloned attributes (`AD-1`).
  - Provenance now goes through the ADR 0013 classifier where the probe
    supports it (`DEC-007`).
  - Proof obligations corrected: the normal form was strengthened, a
    rootedness lemma added, the definitional suffix lemma replaced by
    compositionality, the Kani bridge made generic over `u8` names, and
    sampling thresholds replaced by construction and exhaustive enumeration.
  - The UI fixture layout was replaced by staged trees, because the first
    layout could not resolve an ordinary `mod` edge.
  - Locale coverage raised from 3 to 35 catalogues (`DEC-009`).
  - Milestones reordered so that a working, registered lint precedes the
    proof plateau; the ADR number is allocated at `EP-M5`, not fixed here.
  - Tolerances raised to match the real file count.
