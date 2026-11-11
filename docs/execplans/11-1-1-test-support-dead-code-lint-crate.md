# Create the `test_support_dead_code` lint crate (11.1.1)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: DRAFT

Roadmap item: 11.1.1 in `docs/roadmap.md`. Requires 1.1.1, which is done.

## Purpose / big picture

Cargo compiles every integration test, meaning every `tests/*.rs` file and every
`tests/<name>/main.rs` file, as its own crate. A helper module such as
`tests/common/mod.rs` is therefore compiled once per importing test crate, and
rustc's `dead_code` lint judges it separately in each one. Projects respond by
putting `#![allow(dead_code)]` at the top of the support file, or
`#[expect(dead_code)]` on each helper. Either way the compiler stops reporting
helpers that are dead in every importer, and nobody notices when a "shared"
helper has quietly become local to one test.

After this change, a Whitaker user who enables experimental lints and lints
their test targets sees a warning on every dead-code suppression that governs
an integration-test support module. A typical case is
`tests/support/metrics.rs` starting with `#![allow(dead_code)]`, which now
produces:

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

The exact wording is settled in Stage C and pinned by snapshots. This is the
"fast detector" from §3 of the technical design. It runs inside Dylint and
looks at one crate at a time. The workspace-wide inventory, which says which
helpers are dead, single-target, or shared, is deliberately later work (11.2
and 11.3). The detector exists now so that the suppressions are visible, and so
that the shared classification kernels that 11.1.2, 11.1.3, and 11.2.1 reuse
are built, tested, and verified once.

Observable success:

1. `make test` runs new UI tests in which an integration-test-shaped fixture
   with a support module produces the warning above, and fixtures for the
   harness root, inline modules, unit-test crates, `warn(dead_code)`, and
   macro-generated attributes produce nothing.
2. `whitaker-installer --experimental` builds a suite that registers
   `test_support_dead_code`, and the default build does not.
3. `make verus-lexical-path` and `make kani-common` (names fixed in Stage B)
   discharge the proof obligations listed in `Verification plan`.

## Constraints

- Lint attributes must be read from the post-expansion AST through an
  `EarlyLintPass`, not from HIR. See `DEC-001`.
- The new lint ships as an **experimental** lint. It goes into
  `EXPERIMENTAL_LINT_CRATES` and behind the suite feature
  `experimental-test-support-dead-code`. It must not be added to `LINT_CRATES`
  in `installer/src/resolution.rs`, `LINT_CRATES` in the `Makefile`,
  `env.LINT_CRATES` in `.github/workflows/rolling-release.yml`, or
  `PINNED_INSTALLER_LINT_CRATES` in `installer/src/bin/package_lints.rs`. See
  `DEC-002`.
- The detector must never rewrite user source, never offer a machine-applicable
  suggestion, and never recommend replacing `allow(dead_code)` with
  `expect(dead_code)`. This follows §7 of the technical design.
- Pure decision logic lives in `whitaker-common` (crate directory `common/`)
  and must not depend on any `rustc_*` crate. Compiler-facing code stays in
  `crates/test_support_dead_code`. The developers' guide records why: a
  `rustc_private` helper in `common` broke `common`'s test linkage under
  `--all-features` (lesson from execplan 2-2-5).
- No new third-party runtime dependency. Development dependencies may use only
  crates already pinned in `[workspace.dependencies]`: `rstest`, `rstest-bdd`,
  `rstest-bdd-macros`, `googletest`, `pretty_assertions`, `insta`, `proptest`,
  `camino`, and `dylint_testing`.
- Every new or changed code file stays at or under 400 lines (`AGENTS.md`).
- Every module starts with a `//!` comment. Every function, public or private,
  has a `///` comment. Function attributes come after doc comments.
- Production code and shared fixtures must not use `.expect()` or `.unwrap()`.
  Tests use `.expect(...)` with a message.
- Tests must not mutate the process environment directly. The lint reads its
  environment-dependent facts once, at the compiler boundary in `check_crate`,
  and passes them to pure functions as values.
- Verus proofs must not use `assume`, `admit`, `external_body`,
  `assume_specification`, `external_fn_specification`, or any other trusted
  shortcut (`docs/developers-guide.md` §"Verus scope and trust boundary").
- Comments and documentation use en-GB Oxford spelling (`-ize`, `-yse`,
  `-our`).

## Tolerances (exception triggers)

- Scope: stop and escalate if implementation needs more than 45 non-ExecPlan
  files, or more than 3,000 net added lines of code and documentation. UI
  fixture sources and their `.stderr` expectations, insta `.snap` files, and
  this ExecPlan do not count towards either limit.
- Interface: stop and escalate if any existing public item in
  `whitaker-common`, `whitaker_lint_core`, `whitaker_suite`, or
  `whitaker-installer` must change signature. Adding items is allowed.
  Promoting the private `absolute_path` helper out of
  `crates/string_continuation_style` is allowed (`DEC-005`).
- Dependencies: stop and escalate if any crate not already in
  `[workspace.dependencies]` is needed.
- Upstream design: stop and set the plan to `BLOCKED` if the prototype in
  Stage A shows that an early pass cannot see inner attributes of file-backed
  modules, or that the attribute's own lint-level context is unavailable.
- Iterations: stop and escalate if a focused test or proof still fails after
  five fix attempts with distinct hypotheses.
- Proof effort: stop and escalate if a Verus lemma needs more than one working
  day beyond its first attempt, or if a Kani harness at the planned bound
  exceeds the 8 GiB / 10 minute limit in `scripts/run-kani-limited.sh` twice.
  Do not drop the obligation; propose a re-scoped one (`Decision log`).
- Ambiguity: stop and present options if the review in Stage A or the
  prototype shows that the scope decision in `DEC-003` or `DEC-004` is wrong.

## Risks

- Risk: on the pinned nightly, `EarlyLintPass::check_attribute` may not visit
  inner attributes of a file-backed module with the module's lint levels
  pushed. Diagnostics would then ignore `#[allow(test_support_dead_code)]`.
  Severity: high. Likelihood: low. Mitigation: `rustc_lint/src/early.rs` shows
  `visit_item` calling `with_lint_attrs(it.id, &it.attrs, ..)` and `walk_item`
  visiting the attributes inside that closure. The Stage A prototype confirms
  this with a fixture before any production code is written.

- Risk: the crate-root path reported by `Session::local_crate_source_file`
  may be relative, remapped (`--remap-path-prefix`), or virtual. Severity:
  medium. Likelihood: medium. Mitigation: anchor relative paths at
  `source_map().working_dir()`, normalize lexically, and fail closed (no
  findings) for virtual, remapped, or non-UTF-8 paths. The prototype records
  the real shape under Cargo and under the UI runner.

- Risk: the shared UI runner (`whitaker_common::test_support::prepare_fixture`)
  copies a fixture to the root of a temporary directory. The crate root is then
  not under `tests/`, so no fixture would be classified as an integration test.
  Severity: medium. Likelihood: certain. Mitigation: the crate-local runner
  copies each fixture into `<tempdir>/tests/` with the existing `copy_fixture`,
  and points `dylint_testing::ui::Test::src_base` at that directory. Support
  files sit in a per-fixture directory marked with `compiletest-ignore-dir`, or
  in an `auxiliary/` directory, so compiletest does not treat them as separate
  tests (verified in `compiletest_rs-0.11.2/src/lib.rs:172-240`).

- Risk: the path-pattern rule for "integration-test root" misses
  `[[test]] path = "elsewhere.rs"` targets, and matches a non-test crate whose
  root happens to sit in a directory called `tests`. Severity: low. Likelihood:
  low. Mitigation: record both as v1 limitations in the users' guide. 11.1.3
  replaces the pattern with `cargo metadata` target kinds for the workspace
  analysis.

- Risk: Fluent translations for `cy` and `gd` may be rejected by a locale
  contract test, or be poor translations. Severity: low. Likelihood: medium.
  Mitigation: mirror the key set of `test_must_not_have_example.ftl` exactly.
  Snapshot every locale, and keep sentences short and literal.

- Risk: the Kani harness over the real normalizer may not finish within the
  sandbox limit because of `String` allocation. Severity: medium. Likelihood:
  medium. Mitigation: the normalizer's core works on a slice of `PathStep`
  values with short names, not on `Utf8Path`. If Kani still exhausts its limit
  at bound 4, record it as INCONCLUSIVE, keep the proptest differential test,
  and escalate as described in `Tolerances`. Execplan 6-4-5 is the precedent.

- Risk: `make fmt` reflows files outside this change on a stale branch.
  Severity: low. Likelihood: medium. Mitigation: rebase on `origin/main` before
  the first formatting run, and revert unrelated churn.

## Progress

- [x] (2026-11-11) Branch renamed to `11-1-1-test-support-dead-code-lint-crate`.
- [x] (2026-11-11) Reconnaissance: lint crate anatomy, registration lists,
  shared helpers, verification infrastructure, and compiler sources for the
  pinned nightly.
- [x] (2026-11-11) Draft ExecPlan written.
- [ ] Expert design review completed and plan revised.
- [ ] Plan approved by the user.
- [ ] Stage A: prototype and confirm compiler facts.
- [ ] Stage B: promote the lexical normalizer; red tests and open proof
  obligations for the kernels.
- [ ] Stage C: kernels, proofs, lint crate, diagnostics, and registration.
- [ ] Stage D: documentation, refactor, full gates, and roadmap tick.

## Surprises & discoveries

- Observation: rustc on `nightly-2026-05-28` has no parsed `AttributeKind`
  variant for `allow`, `expect`, `warn`, `deny`, or `forbid`. Evidence: no
  lint-level variant in `rustc_hir/src/attrs/data_structures.rs`. The parsers in
  `rustc_attr_parsing/src/attributes/` include no lint-level parser. Impact:
  HIR would still expose them as `Attribute::Unparsed` today, but the project's
  own guide notes that built-ins move to `Parsed` "nightly by nightly". That
  supports `DEC-001`.

- Observation: `EarlyContextAndPass::with_lint_attrs` pushes the node's lint
  levels and then calls `check_attributes`. `visit_attribute` calls
  `check_attribute` for each attribute while the owning node's levels are in
  effect. Evidence: `rustc_lint/src/early.rs:50-63, 79-85, 230-233` in the
  `rustc-src` component. Impact: a diagnostic emitted from `check_attribute`
  honours `#[allow(test_support_dead_code)]` written on the same item.

- Observation: `string_continuation_style` already contains a lexical path
  normalizer, the private `absolute_path` in
  `crates/string_continuation_style/src/driver/edit_policy.rs:91-111`. Impact:
  per `AGENTS.md`'s helper policy, promote it to `whitaker-common` rather than
  write a second one (`DEC-005`).

- Observation: compiletest recurses into every subdirectory of the source base
  except `auxiliary/` and any directory containing a `compiletest-ignore-dir`
  file. Evidence: `compiletest_rs-0.11.2/src/lib.rs:172-240`. Impact: support
  modules in UI fixtures must live in such directories.

- Observation: Cargo passes `--test` to rustc only when `harness = true`.
  `CARGO_TARGET_TMPDIR` is set for integration tests and benchmarks only.
  Evidence: the Cargo Book, "Cargo Targets" and "Environment Variables"
  (fetched 2026-11-11). Impact: `sess.opts.test` cannot identify integration
  tests, because it misses `harness = false` tests and matches `--lib`
  unit-test builds. The root-path pattern in `DEC-003` is used instead.

## Decision log

- `DEC-001`: Implement the detector as a post-expansion `EarlyLintPass` over
  the AST. Rationale: lint-level attributes are syntactic. After expansion,
  `cfg_attr(test, allow(dead_code))` has already been resolved to
  `allow(dead_code)`. AST attributes keep a stable `ast::Attribute` shape,
  whereas HIR attribute representation changes as rustc ports built-ins to
  `Parsed`. The early pass has the node's lint levels pushed when
  `check_attribute` runs, which a late pass would only reproduce through
  `hir_attrs`. `string_continuation_style` is a working early-pass precedent,
  and the suite already registers early passes under a feature
  (`suite/src/driver.rs:58-81`). The technical design says "lints run as
  dynamic libraries implementing `LateLintPass`". That sentence describes
  Dylint in general, not a requirement of this rule, so this is a refinement,
  not a deviation. The design document is updated in Stage D to say so.
  Date/Author: 2026-11-11, planning agent.

- `DEC-002`: Ship as an experimental lint.
  Rationale: `docs/developers-guide.md` §"Adding a new lint" says new lints
  should start as experimental. The detector's help cannot yet point to the
  workspace inventory (11.3.1). Promotion to standard is a later decision,
  after 11.3.1 lands and the lint has been run against real codebases.
  Date/Author: 2026-11-11, planning agent.

- `DEC-003`: A crate is an integration-test crate if its root file, after
  anchoring at the session working directory and lexical normalization, matches
  Cargo's auto-discovery shape: `…/tests/<name>.rs` or
  `…/tests/<name>/main.rs`. Rationale: this works for `harness = false`
  targets, excludes `--lib --test` unit-test builds, and needs no environment
  variable. The UI runner can reproduce it inside a temporary directory. Paths
  are matched by component, never by string prefix. Rejected alternatives:
  `sess.opts.test` (wrong for both kinds of test target); `CARGO_TARGET_TMPDIR`
  (also set for benches, and cannot be reproduced in UI tests without mutating
  the environment); comparison with `CARGO_MANIFEST_DIR` (the UI runner's
  manifest is the lint crate's own). Limitation: custom `[[test]] path`
  locations are not recognized until 11.1.3 introduces `cargo metadata`
  discovery. Date/Author: 2026-11-11, planning agent.

- `DEC-004`: Report a suppression attribute if it suppresses `dead_code` and
  it governs a support module. A support module is any file-backed module of an
  integration-test crate other than the crate root file. An attribute governs a
  support module when either of the following holds:
  1. the attribute is written inside a support file, whether as an inner or an
     outer attribute; or
  2. it is an outer attribute on an out-of-line `mod name;` item whose loaded
     file is a support file. This covers `#[allow(dead_code)] mod common;`
     written in the harness root.

  Suppressions on the crate root, or on inline modules in the root file, are
  out of scope. Neither is cross-target shared code, so rustc already reports
  their dead code accurately. Rationale: §3 of the technical design restricts
  the rule to "non-top-level modules reachable from integration-test targets …
  through ordinary `mod` edges or `#[path]` edges". Inside one crate every
  file-backed module is reachable from the root, so membership reduces to
  "file-backed and not the root". Files outside `tests/` that are reached
  through `#[path]` are included, as the design's reachability wording says.
  Open question for review: should a crate-root `#![allow(dead_code)]` in a
  harness that declares support modules also be reported, because it dominates
  them? This plan says no for v1 (see `Risks` and the review record).
  Date/Author: 2026-11-11, planning agent.

- `DEC-005`: Promote `string_continuation_style`'s private `absolute_path`
  into a new `whitaker_common::lexical_path` module. Restructure it as a pure
  normalizer over `PathStep` values plus a thin `camino` adapter, and make
  `string_continuation_style` call the shared version. Rationale: `AGENTS.md`
  forbids a second equivalent helper. A step-level core is the representation
  the Verus model and the Kani harness reason about, so the proof shapes the
  API. Re-use policy: the normalizer is lexical only, does not resolve
  symlinks, and is for classifying compiler-reported source paths. It must not
  be used for filesystem access decisions, which go through `cap_std`. The
  developers' guide records this in Stage D. Date/Author: 2026-11-11, planning
  agent.

- `DEC-006`: The suppressing lint names are `dead_code`, `unused` (a group
  containing `dead_code`), and `warnings`. Only `allow` and `expect` suppress.
  `warn`, `deny`, and `forbid` never do. Tool-qualified names such as
  `clippy::…` never match. Unknown names are ignored. When an attribute names
  more than one suppressing lint, the diagnostic cites the most specific, in
  the order `dead_code`, then `unused`, then `warnings`. Rationale: the rustc
  book lists `dead-code` in the `unused` group (fetched 2026-11-11), and
  `warnings` overrides every warning-level lint. The design asks for "other
  dead-code suppression that prevents ordinary liveness reporting".
  Date/Author: 2026-11-11, planning agent.

- `DEC-007`: Ignore attributes whose span comes from a macro expansion
  (`span.from_expansion()`). Rationale: the user cannot edit those attributes
  at the reported site, and §2 of the design treats keepalive macros as a
  workspace-analysis concern. `include!`-loaded files are the exception to
  check in Stage A. Date/Author: 2026-11-11, planning agent.

- `DEC-008`: v1 has no `dylint.toml` keys beyond the shared `locale`. Users
  silence the lint with `#[allow(test_support_dead_code)]` or
  `#[expect(test_support_dead_code)]`, or by leaving experimental lints off.
  Rationale: every configuration key adds
  `cli/src/{settings,validated, loader}.rs` surface (see 8-2-1 lessons). No
  requirement asks for one yet. Date/Author: 2026-11-11, planning agent.

## Outcomes & retrospective

Not started.

## Context and orientation

Whitaker is a suite of Dylint lints. Dylint loads lint libraries into a custom
rustc driver. Each lint lives in its own crate under `crates/`, and the
aggregated library `whitaker_suite` (in `suite/`) re-exports them all from one
dynamic library. `whitaker-installer` (in `installer/`) builds and installs
these libraries. A **standard** lint is in the default suite. An
**experimental** lint is compiled into the suite only behind a Cargo feature,
which the installer enables with `--experimental`.

Terms used in this plan:

- *Integration-test crate*: one crate Cargo builds from `tests/<name>.rs` or
  `tests/<name>/main.rs`.
- *Support module*: a module loaded from a file other than the crate root,
  for example `tests/common/mod.rs` declared by `mod common;`.
- *`#[path]` edge*: `#[path = "x.rs"] mod m;`, which loads a module from an
  explicit file path.
- *Early lint pass*: a lint that runs over the parsed and macro-expanded
  syntax tree (AST), before type checking. A *late* pass runs over the
  type-checked HIR.
- *Lint level attribute*: `allow`, `expect`, `warn`, `deny`, or `forbid`.
- *Lexical normalization*: removing `.` and resolving `..` by editing the
  component list, without consulting the filesystem.

Files to read first:

- `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`
  §3 and §7 for the rule contract and rollout constraints.
- `crates/string_continuation_style/src/driver/mod.rs` as the reference early
  pass: `impl_early_lint!` inside a `declaration` module, configuration and
  localizer loaded in `check_crate`, and precomputed per-crate facts.
- `crates/string_continuation_style/src/driver/edit_policy.rs` for the helper
  this plan promotes.
- `crates/test_must_not_have_example/` as the reference for Fluent diagnostics
  (`src/driver.rs`), the custom UI runner (`src/lib_ui_tests.rs`), and the
  `dylint-driver`/`constituent` feature layout (`Cargo.toml`).
- `common/src/test_support/{ui,fixtures}.rs` for `prepare_fixture`,
  `copy_fixture`, and `run_test_runner`.
- `suite/src/lints.rs`, `suite/src/driver.rs`, and `suite/Cargo.toml` for
  experimental registration and early-pass registration.
- `installer/src/resolution.rs` (`EXPERIMENTAL_LINT_CRATES`),
  `installer/src/cli/mod.rs` (help text), and `tests/cli_list_snapshot.rs`.
- `common/locales/en-GB/test_must_not_have_example.ftl` for message layout.
- `scripts/run-verus.sh`, `scripts/run-kani.sh`, and `Makefile` targets
  `verus*` and `kani*`, plus `.github/workflows/proofs.yml`.
- `docs/developers-guide.md`: "Standard vs Experimental Lints" (≈ line 5056),
  "Adding a new lint" (≈ 5123), "UI test fixtures" (≈ 5199), "Writing an early
  pass" (≈ 3801), "UI test harness helpers (`lib_ui_tests.rs`)" (≈ 4185),
  "Verus scope and trust boundary" (≈ 2592), "Writing Kani harnesses" (≈ 2891),
  and "Assertions in fallible tests" (≈ 290).

Required references for implementers: `docs/whitaker-dylint-suite-design.md`
(§3 per-lint scaffolding and §5 early-pass registration addendum),
`docs/whitaker-clone-detector-design.md` (the proof-strategy precedent for pure
kernels with Verus and Kani), `docs/rust-testing-with-rstest-fixtures.md`,
`docs/rust-doctest-dry-guide.md`,
`docs/complexity-antipatterns-and-refactoring-strategies.md`, and
`docs/rstest-bdd-users-guide.md`.

Skills to load while implementing: `rust-router`, then `rust-unit-testing` for
test shape, `proptest` and `kani` and `verus` for the verification milestones,
`rust-unused-code` for the `dead_code` semantics this lint reasons about,
`arch-decision-records` for `ADR-0013`, `execplans` to keep this document
current, `commit-message`, and `en-gb-oxendict-style` for prose.

## Conformance basis

Upstream artefacts:

- `TDD`:
  `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`
  at commit `3515aed6` (2026-07-27), status "Proposed".
- `RM`: `docs/roadmap.md` at commit `d9eb8a09` (2026-11-11), item 11.1.1.
- `DSD`: `docs/whitaker-dylint-suite-design.md` §3 (per-lint scaffolding) and
  §5 (early-pass registration addendum).
- `DG`: `docs/developers-guide.md` §"Standard vs Experimental Lints" and
  §"Verus scope and trust boundary".
- No Terms of Reference exists for this work, and no ADR yet governs this
  rule. This plan creates `ADR-0013` (see Stage D).

Traced requirements (identifiers are assigned by this plan):

- `TDD-R1` (§3): fire on `#![allow(dead_code)]`, item-level
  `#[allow(dead_code)]`, `#[expect(dead_code)]`, and other dead-code
  suppressions.
- `TDD-R2` (§3): restrict to test-support code reachable from integration-test
  targets through `mod` and `#[path]` edges.
- `TDD-R3` (§3): in plain Dylint mode, emit a lightweight warning that the
  suppression needs workspace analysis.
- `TDD-C1` (§7): report only; no automatic code movement or deletion.
- `TDD-C2` (§7): do not present `expect(dead_code)` as the remedy.
- `TDD-R7` (§7 rollout, first step): add the lint crate and the shared
  analyser module, and wire the detector into the suite.
- `DG-E1`: new lints start as experimental.

Trace:

```plaintext
TDD-R1 -> EP-M2 (lint_suppression kernel) -> common::lint_suppression::tests, ::props; UI fail_* fixtures
TDD-R2 -> EP-M2 (integration_test_layout) + EP-M3 (attribute ownership) -> layout props;
          UI pass_root_*, pass_unit_test_crate, fail_outer_attr_on_mod_decl, fail_path_edge
TDD-R3 -> EP-M3 (diagnostics) -> insta snapshots per locale; UI .stderr
TDD-C1, TDD-C2 -> EP-M3 (diagnostics) -> snapshot review: no suggestion, help never names expect(dead_code) as a fix
TDD-R7, DG-E1 -> EP-M4 (registration) -> suite registration tests; installer experimental tests; cli list snapshot
DEC-005 -> EP-M1 (lexical_path) -> string_continuation_style suite unchanged; Verus LP-1..LP-3; Kani bridge
```

## Verification plan

The work introduces two pure decision kernels and one shared helper. These
carry every invariant the lint relies on. The compiler adapter adds one
structural invariant: each suppression is reported at most once. Diagnostics
formatting and registration plumbing introduce no invariants, and they are
covered by snapshots and existing registration tests.

### Abstract model

A path is a finite sequence of steps
`Step ::= Root | Current | Parent | Name(s)` (with `s` non-empty and containing
no separator). `Root` stands for any platform prefix plus root directory.

Normalization `N : Seq<Step> -> Seq<Step>` is the stack machine. `Root` resets
the stack to `[Root]`. `Current` does nothing. `Parent` pops a `Name` if the
top is a `Name`, does nothing if the top is `Root`, and otherwise pushes
`Parent`. `Name(s)` pushes.

Anchoring `A(w, p)` is `p` when `p` begins with `Root`, and `w ++ p` otherwise.
Here `w` is the session working directory, which is absolute.

Root classification `R(p)` holds for the step sequence `N(A(w, p))` when it
ends with `[Name("tests"), Name(x), Name(f)]` with `f = "main.rs"` (the
directory shape), or with `[Name("tests"), Name(f)]` with `f` ending in `".rs"`
(the flat-file shape).

Support-file membership `S(root, f)` holds when `R(root)` holds and
`N(A(w, f)) ≠ N(A(w, root))`.

Suppression classification `C(level, names)` returns `Some(k)` when
`level ∈ {Allow, Expect}` and `names` contains `dead_code`, `unused`, or
`warnings`. `k` is the most specific of these present. Otherwise it returns
`None`.

Report decision `D(attr)` holds when `C(attr)` is `Some`, `attr` is not from an
expansion, and `S(root, own_file(attr))` or `S(root, governed_file(attr))`
holds.

### Obligations

- Obligation `LP-1` (normal form): for every `p`, `N(p)` contains no
  `Current`. Every `Parent` in `N(p)` comes before every `Name`, and if `N(p)`
  begins with `Root` it contains no `Parent` at all.
  - Method: Verus proof over `Seq<Step>`, with a Kani bridge on the real code.
  - Rationale: the property must hold for paths of any length, and both
    classifiers depend on it. A bounded check alone would not cover long
    `../` chains.
  - Domain: all finite step sequences.
  - Artefact: `verus/lexical_path_normalization.rs`, lemma
    `lemma_normalize_normal_form`.
  - Evidence: `make verus-lexical-path` reports the lemma verified, with zero
    `assume` or `admit` (checked by `rg -n 'assume|admit|external_body'
    verus/lexical_path_normalization.rs` returning nothing).
  - Non-vacuity: the model's `normalize` is total and has no `requires`, so
    the antecedent is every sequence. A witness lemma proves
    `N([Root, Name(a), Parent, Current, Name(b)]) == [Root, Name(b)]` and
    `N([Parent, Name(a)]) == [Parent, Name(a)]`. Negative control: changing
    the `Parent`-on-`Root` branch to push `Parent` must make the lemma fail.
    Record this mutation once in `Artefacts and notes`.

- Obligation `LP-2` (idempotence): `N(N(p)) == N(p)` for every `p`.
  - Method: Verus, using `LP-1` as the supporting lemma. The proof needs the
    sublemma "`N` is the identity on normal-form sequences", and it is
    expected to go by induction on the sequence length.
  - Rationale: `R` and `S` normalize before comparing. Idempotence is what
    makes classification independent of how many times, or by which caller,
    a path was normalized. That matters once 11.1.3 feeds already-normalized
    paths back in.
  - Artefact: same file, lemma `lemma_normalize_idempotent`.
  - Non-vacuity: proved for all sequences. The witness from `LP-1` exercises
    the `Parent`, `Current`, and `Root` branches.

- Obligation `LP-3` (suffix stability):
  `N(p ++ [Name(s)]) == N(p) ++ [Name(s)]`.
  - Method: Verus.
  - Rationale: `R` inspects the last two or three steps. `LP-3` together
    with `LP-2` shows that classification of `tests/<name>.rs` depends only
    on the normalized prefix, so `a/../tests/x.rs` and `tests/x.rs` agree.
  - Artefact: lemma `lemma_normalize_push_name`.
  - Non-vacuity: instantiated in a witness with `p = [Root, Name(a), Parent]`.

- Obligation `LP-B` (model-to-code bridge): the production
  `whitaker_common::lexical_path::normalize_steps` satisfies `LP-1` and `LP-2`
  on every step sequence of length up to 4 over the alphabet
  `{Root, Current, Parent, Name("a"), Name("tests")}`.
  - Method: Kani harness `#[cfg(kani)]` in `common/src/lexical_path/kani.rs`.
  - Rationale: following `DG` §"Verus scope and trust boundary", Verus proves
    an implementation-shaped model and Kani checks the compiled code.
  - Evidence: `make kani-common` reports `VERIFICATION:- SUCCESSFUL` for
    `normalize_steps_normal_form` and `normalize_steps_idempotent`.
  - Non-vacuity: `kani::cover!` statements must report SATISFIED for "result
    contains `Parent`", "result starts with `Root`", and "input contained
    `Current`". Seeded fault: temporarily dropping the `Root` reset must make
    `normalize_steps_normal_form` fail.

- Obligation `LP-D` (differential agreement): for generated paths of up to 12
  components, `anchor_and_normalize(w, p)` equals the step-model result
  rendered back to a `Utf8PathBuf`. It also equals the pre-promotion
  `absolute_path` behaviour, which is kept as a test oracle in the proptest
  module until Stage D.
  - Method: proptest in `common/src/lexical_path/props.rs`.
  - Rationale: covers the `camino` adapter, which the Kani bound and the
    Verus model do not.
  - Non-vacuity: `prop_assert!` classification counters (via
    `proptest::test_runner::Config` with `cases = 512`), recorded with
    `tracing`-free counters in the test. At least 20 % of cases must contain a
    `..` that pops a name, and at least 5 % must contain `..` at the root.

- Obligation `SC-1` (suppression classification is a function of the set of
  names): `C(level, names)` is invariant under permutation and duplication of
  `names`.
  - Method: proptest in `common/src/lint_suppression/props.rs`.
  - Domain: names drawn from `{dead_code, unused, warnings, unused_imports,
    clippy::all, missing_docs, ""}`, lists of length 0 to 6, all five levels.
  - Non-vacuity: assert that each `Some(k)` class and `None` appears in at
    least 5 % of cases. Mutation: making `C` return the *first* matching name
    instead of the most specific must fail the permutation property.

- Obligation `SC-2` (level gate): `C(level, names) = None` for every
  `level ∈ {Warn, Deny, Forbid}`.
  - Method: an exhaustive `rstest` table over the five levels crossed with the
    four name classes, which is a complete enumeration of the finite domain,
    plus the proptest above.

- Obligation `SC-3` (monotonicity): if `C(level, ns) = Some(_)`, then
  `C(level, ns ++ ms) = Some(_)`.
  - Method: proptest. Non-vacuity as in `SC-1`.

- Obligation `TL-1` (root classification is spelling-independent):
  `R(p) == R(q)` whenever `N(A(w, p)) == N(A(w, q))`.
  - Method: follows from the construction of `R` and `LP-2`. Checked by
    proptest generating `q` from `p` by inserting `./` and `x/..` pairs.
  - Non-vacuity: generated roots are positive in at least 30 % of cases. A
    mutation that matches on the unnormalized path must fail.

- Obligation `TL-2` (root is never support): `S(root, root) = false`, for
  every spelling of `root`.
  - Method: proptest, as for `TL-1`.

- Obligation `TL-3` (shape table): the classifier accepts exactly the shapes
  in `DEC-003`.
  - Method: `rstest` table with positive cases `tests/a.rs`,
    `/w/crate/tests/a.rs`, `tests/a/main.rs`, `./tests/a.rs`, and
    `x/../tests/a.rs`. Negative cases are `src/lib.rs`, `src/main.rs`,
    `tests/a/b.rs`, `tests/a/b/main.rs`, `tests.rs`, `tests/a.txt`,
    `benches/a.rs`, `examples/a.rs`, `tests2/a.rs`, and `mytests/a.rs`.
  - Non-vacuity: both outcomes are represented by named cases.

- Obligation `AD-1` (report at most once): each attribute is reported by at
  most one of the two routes in `DEC-004`, own file or governed file.
  - Method: the adapter computes a single
    `governed_files: HashMap<ast::AttrId, FileRole>` in `check_crate`. It
    then reports from one hook (`check_attribute`) using
    `own_role.is_support() || governed_role.is_support()`. "At most once"
    therefore holds by construction, because there is one call site per
    attribute visit. The UI fixture `fail_nested_outer_attr_in_support` (an
    outer `#[allow(dead_code)] mod inner;` written inside a support file)
    checks that the `.stderr` holds exactly one warning.
  - Rationale: a structural property of the adapter. A proof tool adds
    nothing over construction plus a targeted fixture.

- Obligation `AD-2` (governed lint level): a finding is suppressed by
  `#[allow(test_support_dead_code)]` on the attribute's owning item.
  - Method: UI fixture `pass_allowed_by_lint_level`.

Axioms, which are not verified here:

- `X-1`: Cargo builds `tests/<name>.rs` and `tests/<name>/main.rs` as
  separate integration-test crates (the Cargo Book, "Cargo Targets").
- `X-2`: `dead_code` belongs to the `unused` group, and `warnings` covers all
  warning-level lints (the rustc book, "Lint Groups").
- `X-3`: rustc's early lint walker pushes node lint levels before visiting
  that node's attributes (`rustc_lint/src/early.rs`, pinned nightly).
  Re-checked by `AD-2`.
- `X-4`: `ast::AttrId` is unique per attribute within one session.
- `X-5`: compiletest skips `auxiliary/` and `compiletest-ignore-dir`
  directories.

Where Verus is and is not warranted: Verus is used only for the lexical
normalizer (`LP-1` to `LP-3`). It is the one kernel with an unbounded input
domain whose correctness the lint's scope contract depends on, and it becomes
shared infrastructure for 11.1.3 and 11.2.1. The suppression classifier has a
finite, enumerable decision structure, so exhaustive `rstest` tables plus
proptest invariants already give complete or near-complete assurance. A Verus
proof there would restate the definition. The adapter, diagnostics, Fluent
messages, and registration are integration plumbing, verified by UI tests,
snapshots, and existing registration tests.

## Plan of work

### Stage A: prototype and confirm (no production code)

Mark this stage as prototyping. Create a throwaway branch commit, or a scratch
directory under `/tmp/11-1-1-probe/`, containing a minimal early lint that
prints `(attr.style, file name, span.from_expansion())` for every attribute.
Run it through `dylint_testing::ui::Test::src_base` with
`.rustc_flags(["--test"])` on a fixture laid out as `<tmp>/tests/probe.rs`,
`<tmp>/tests/probe/compiletest-ignore-dir`, and `<tmp>/tests/probe/support.rs`.
Confirm the following:

1. Inner attributes of `support.rs` reach `check_attribute` with the support
   file's span, and an `#[allow(probe)]` on the `mod` item silences them.
2. `cx.sess().local_crate_source_file()` returns a local path, and that path
   is relative to `cx.sess().source_map().working_dir()`.
3. An outer attribute on `mod support;` has its span in the root file, and
   `ModKind::Loaded(_, Inline::No { .. }, spans)` gives an `inner_span` in the
   support file.
4. An attribute emitted by a `macro_rules!` expansion has
   `span.from_expansion() == true`, and an attribute in an `include!`d file
   does or does not. Record which.

Record the results in `Surprises & discoveries`. Go/no-go: if 1 or 3 fails,
stop (see `Tolerances`). Delete the probe before Stage B.

### Stage B: shared helper promotion, red tests, and open obligations

`EP-M1`: promote the normalizer. Create `common/src/lexical_path/mod.rs` with
`PathStep`, `normalize_steps`, `steps_of`, `path_of`, and
`anchor_and_normalize`. Move the existing `absolute_path` tests from
`crates/string_continuation_style/tests/support/edit_policy_tests.rs` that
concern normalization into `common/src/lexical_path/tests.rs`, and make
`SourceEditPolicy` call `whitaker_common::lexical_path::anchor_and_normalize`.
This is behaviour-preserving, so its red step is the moved tests compiling
against the not-yet-existing module. Commit it as a refactor: "Promote lexical
path normalization to whitaker-common".

Then add the red tests and proof skeletons for `EP-M2`:

- `common/src/lint_suppression/tests.rs` (rstest + googletest) and
  `props.rs` (proptest) against stub functions that return `None`.
- `common/src/integration_test_layout/tests.rs` and `props.rs` against stubs
  that return `None` or `false`.
- `common/tests/features/test_support_dead_code_scope.feature` and
  `common/tests/test_support_dead_code_scope_behaviour.rs`.
- `verus/lexical_path_normalization.rs` containing the model, the witness
  lemmas, and the three lemma statements with empty bodies. Running Verus fails
  with the obligations open (expected). This file is not committed until Stage
  C, because an unproved lemma must not land on `main` and an `admit` is
  forbidden. The red evidence is recorded here instead.
- `scripts/run-verus.sh` group `lexical-path` (and added to `all`), a
  `Makefile` target `verus-lexical-path`, and Kani harness names under the
  `common` group in `scripts/run-kani.sh`.

Red evidence:
`cargo nextest run -p whitaker-common lint_suppression
integration_test_layout test_support_dead_code_scope`
fails, naming the stubbed functions. Use the filter forms in
`docs/developers-guide.md` §"Nextest filter validation", and avoid the memory
trap where positional filters silently match nothing.

### Stage C: kernels, proofs, and the lint

`EP-M2`: implement `whitaker_common::lint_suppression` and
`whitaker_common::integration_test_layout` until Stage B's tests pass, and
discharge `LP-1` to `LP-3` and `LP-B`.

`EP-M3`: create `crates/test_support_dead_code` with:

- `Cargo.toml` copied in shape from `crates/test_must_not_have_example`, with
  features `dylint-driver` and `constituent`. Optional deps are
  `whitaker-common`, `whitaker_lint_core`, `dylint_linting`, `rustc_ast`,
  `rustc_lint`, `rustc_span`, `rustc_session`, and `log`. Dev deps are `rstest`,
  `rstest-bdd`, `rstest-bdd-macros`, `googletest`, `pretty_assertions`,
  `insta`, `dylint_testing`, `camino`, and `whitaker_test_macros`. Add
  `[lints] workspace = true`.
- `src/lib.rs`: the crate doc,
  `#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]`,
  `mod driver`, `mod diagnostics`, the `#[path = "lib_ui_tests.rs"] mod ui`
  test module, and the `cfg(not(feature = "dylint-driver"))` stub module as in
  `test_must_not_have_example`.
- `src/driver/mod.rs`: the `declaration` module with `impl_early_lint!`
  (`pub TEST_SUPPORT_DEAD_CODE, Warn, "…"`), and `TestSupportDeadCode` holding
  `Option<IntegrationTestRoot>`, the localizer, and `governed_files`.
  `check_crate` resolves the root, builds the attribute ownership map, and
  loads the localizer. `check_attribute` decides and emits.
- `src/driver/lowering.rs`:
  `fn lint_level_attribute(attr: &ast::Attribute) -> Option<LintLevelAttribute>`.
  Single-segment paths only. Take only `Word` meta items from
  `meta_item_list()`, which skips `reason = "…"`. Keep tool-qualified paths as
  non-matching names.
- `src/driver/ownership.rs`: an AST visitor that maps each outer `AttrId` on
  an out-of-line module item to the `FileRole` of its loaded file, plus
  `fn file_role(cx, span, root) -> FileRole`.
- `src/diagnostics.rs`: the pure `DiagnosticText` rendering
  (`primary`, `note`, `help`) from a `Finding` and a `Localizer`, plus emission
  through `cx.emit_span_lint` with `DiagDecorator`, as in
  `test_must_not_have_example`.
- `src/lib_ui_tests.rs`: a runner that, for each fixture, creates a tempdir,
  calls `copy_fixture(ui_dir, source, &tempdir.join("tests"))`, and runs
  `Test::src_base(crate, tempdir/tests).rustc_flags(flags)`. The flags come
  from a per-fixture `.rustc-flags` file, defaulting to `--test`. A second
  directory, `ui-non-test/`, is copied into `tempdir/src/` to exercise the
  negative scope.
- Fluent files `common/locales/{en-GB,cy,gd}/test_support_dead_code.ftl`.

Each UI fixture is added red first, with its expected `.stderr` written by hand
from the design. It is run, observed failing (no diagnostic emitted), and then
made green.

`EP-M4`: registration as an experimental lint.

- `suite/Cargo.toml`: optional dependency plus feature
  `experimental-test-support-dead-code`.
- `suite/src/lints.rs`: `#[cfg(feature = …)]` descriptor with
  `PassKind::Early`, plus the declaration entry and doctest lists.
- `suite/src/driver.rs`: `register_early_pass` under the feature.
- `installer/src/resolution.rs`: `EXPERIMENTAL_LINT_CRATES`.
- `installer/src/cli/mod.rs`: experimental help text.
- `tests/cli_list_snapshot.rs`: update only if experimental lints are listed.
- `Cargo.lock`.

Check every list in the developers' guide's "Adding a new lint" and the
`lint-crate-list-drift` memory again before committing.

### Stage D: documentation, refactor review, and gates

Make the following documentation edits, each a small commit:

- `docs/users-guide.md`: a new level-three section titled after the lint
  (experimental) with an example, the scope rules from `DEC-003`, `DEC-004`, and
  `DEC-006`, the v1 limitations (custom `[[test]] path`, crate-root
  suppressions, macro-generated attributes), and the note that test targets
  must be linted (for example `whitaker --all -- --all-targets`, verified in
  Stage A against the forwarding rules in the guide). Also add it to the
  experimental lint list.
- `docs/developers-guide.md`: the experimental set paragraph;
  `whitaker_common::lexical_path`, `lint_suppression`, and
  `integration_test_layout`, each with scope, permitted callers, and re-use
  policy; the `tests/`-rooted UI runner layout and `compiletest-ignore-dir`;
  and the new `make verus-lexical-path` target.
- `docs/technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md`:
  a short "Implementation notes (11.1.1)" subsection under §3 recording
  `DEC-001`, `DEC-003`, `DEC-004`, and `DEC-006`, referencing `ADR-0013`.
- `docs/adrs/adr-0013-detect-test-support-dead-code-with-an-early-pass.md`:
  a Y-statement ADR for `DEC-001` plus `DEC-003`. Before allocating the number,
  fetch all remote branches and scan for any `adr-0013` (memory: RFC numbers
  collide on unmerged branches).
- `docs/whitaker-dylint-suite-design.md` §5: list the new early pass.
- `docs/repository-layout.md`: the new crate.
- `docs/roadmap.md`: mark 11.1.1 done, last, after every gate passes.

Then perform a post-commit refactor review against the `AGENTS.md` heuristics
as a separate commit if needed. Finally, delegate the full gate sequence to
`scrutineer`.

## Milestones and plateaus

- `EP-M1`: shared lexical normalizer in `whitaker-common`, with
  `string_continuation_style` using it.
  - Requirements: `DEC-005`.
  - Acceptance: the `string_continuation_style` UI, unit, and proptest suites
    pass unchanged, and the moved normalization tests pass in `common`.
  - Conformance check: no behaviour change in `string_continuation_style`;
    no new dependency; no public-signature change.
  - Recovery: revert the single refactor commit.
  - Remaining gaps: proofs (`EP-M2`).
  - Compatibility decision: none. The helper was private.

- `EP-M2`: kernels and proofs.
  - Requirements: `TDD-R1` and `TDD-R2` (pure part).
  - Acceptance: all kernel tests and BDD scenarios pass; `make
    verus-lexical-path` and `make kani-common` succeed; and the non-vacuity
    evidence is recorded in `Artefacts and notes`.
  - Conformance check: kernels free of `rustc_*`; lemmas carry no trusted
    shortcuts; `DEC-003` and `DEC-006` implemented exactly.
  - Recovery: kernels are additive modules; revert per commit.
  - Remaining gaps: compiler adapter.
  - Compatibility decision: none.

- `EP-M3`: the lint crate emits correct diagnostics in UI tests.
  - Requirements: `TDD-R1`, `TDD-R2`, `TDD-R3`, `TDD-C1`, and `TDD-C2`.
  - Acceptance: every `fail_*` UI fixture's `.stderr` matches, every `pass_*`
    fixture is silent, and insta snapshots for the three locales are reviewed
    and accepted.
  - Conformance check: the early pass follows `DEC-001`; no suggestion is
    attached; the help text does not recommend `expect(dead_code)`.
  - Recovery: the crate is not yet registered, so reverting it affects
    nothing else.
  - Remaining gaps: suite registration.
  - Compatibility decision: none.

- `EP-M4`: experimental registration.
  - Requirements: `TDD-R7` and `DG-E1`.
  - Acceptance: suite registration tests list `test_support_dead_code` under
    the experimental feature and not by default; installer tests that derive
    feature names from `EXPERIMENTAL_LINT_CRATES` pass; and
    `tests/workflow_contracts/lint_crate_list_contract_test.py` passes
    (`make test-workflow-contracts`).
  - Conformance check: absent from every standard list (see `Constraints`).
  - Recovery: revert the registration commit.
  - Remaining gaps: documentation.
  - Compatibility decision: none.

- `EP-M5`: documentation, ADR, and roadmap.
  - Acceptance: `make markdownlint`, `make nixie`, `make spelling`, and
    `make check-fmt` pass; roadmap 11.1.1 is ticked.

Each milestone ends with `make check-fmt`, `make lint`, and `make test`
passing, run sequentially by `scrutineer` with logs under `/tmp`. `EP-M2` adds
`make verus-lexical-path` and `make kani-common`.

## Concrete steps

Run every command from the repository root:
`/home/leynos/.lody/repos/github---leynos---whitaker/worktrees/cbc6a233-a246-459d-8c56-807624e45ccd`.

1. Branch hygiene:

   ```sh
   git branch --show-current   # 11-1-1-test-support-dead-code-lint-crate
   git fetch origin && git rebase origin/main
   ```

2. Focused loops while developing (log with `tee`):

   ```sh
   cargo nextest run -p whitaker-common lexical_path 2>&1 | tee /tmp/test-whitaker-11-1-1-lexical.out
   cargo nextest run -p test_support_dead_code --all-features 2>&1 | tee /tmp/test-whitaker-11-1-1-lint.out
   make verus-lexical-path 2>&1 | tee /tmp/verus-whitaker-11-1-1.out
   make kani-common 2>&1 | tee /tmp/kani-whitaker-11-1-1.out
   ```

   Expected end of the Verus log:
   `verification results:: N verified, 0 errors`. Expected Kani:
   `VERIFICATION:- SUCCESSFUL` per harness, with every `cover` reported
   `SATISFIED`.

3. Milestone gates (through `scrutineer`):

   ```sh
   make fmt
   make check-fmt 2>&1 | tee /tmp/check-fmt-whitaker-11-1-1-test-support-dead-code-lint-crate.out
   make lint      2>&1 | tee /tmp/lint-whitaker-11-1-1-test-support-dead-code-lint-crate.out
   make test      2>&1 | tee /tmp/test-whitaker-11-1-1-test-support-dead-code-lint-crate.out
   make markdownlint nixie test-workflow-contracts
   ```

4. Commit after each green focused step and after each milestone gate, using
   imperative subjects such as "Add dead-code suppression classifier to
   whitaker-common".

## Validation and acceptance

BDD feature specification
(`common/tests/features/test_support_dead_code_scope.feature`):

```gherkin
Feature: Recognize dead-code suppressions that govern integration-test support modules

  Scenario: A file-level allow in a shared support module is recognized
    Given an integration-test crate rooted at "tests/e2e_traces.rs"
    And a source file "tests/support/metrics.rs"
    When the attribute "allow(dead_code)" written in that file is classified
    Then it is reported as a dead-code suppression citing "dead_code"

  Scenario: An expectation with a reason is recognized
    Given an integration-test crate rooted at "tests/cli.rs"
    And a source file "tests/common/mod.rs"
    When the attribute "expect(dead_code, reason = \"shared\")" written in that file is classified
    Then it is reported as a dead-code suppression citing "dead_code"

  Scenario: The unused group covers dead code
    Given an integration-test crate rooted at "tests/wrap/main.rs"
    And a source file "tests/wrap/helpers.rs"
    When the attribute "allow(unused)" written in that file is classified
    Then it is reported as a dead-code suppression citing "unused"

  Scenario: Raising the level is not a suppression
    Given an integration-test crate rooted at "tests/cli.rs"
    And a source file "tests/common/mod.rs"
    When the attribute "warn(dead_code)" written in that file is classified
    Then it is not reported

  Scenario: The harness root is not a support module
    Given an integration-test crate rooted at "tests/cli.rs"
    And a source file "tests/cli.rs"
    When the attribute "allow(dead_code)" written in that file is classified
    Then it is not reported

  Scenario: A unit-test build of a library is out of scope
    Given a crate rooted at "src/lib.rs"
    And a source file "src/support.rs"
    When the attribute "allow(dead_code)" written in that file is classified
    Then it is not reported

  Scenario: Parent-directory segments do not change the classification
    Given an integration-test crate rooted at "tests/../tests/smoke.rs"
    And a source file "tests/./support/mod.rs"
    When the attribute "allow(dead_code)" written in that file is classified
    Then it is reported as a dead-code suppression citing "dead_code"
```

UI fixtures (`crates/test_support_dead_code/ui/`, each a crate root copied into
`<tmp>/tests/`, with support files in a sibling directory carrying
`compiletest-ignore-dir`):

- `fail_inner_allow_in_support_module`: `mod support;` reaching
  `support/mod.rs`, which starts with `#![allow(dead_code)]`.
- `fail_item_expect_in_support_module`:
  `#[expect(dead_code, reason = "…")]` on a helper function.
- `fail_outer_attr_on_mod_decl`: `#[allow(dead_code)] mod common;` in the
  root.
- `fail_path_edge`: `#[path = "fail_path_edge/prelude/common.rs"] mod common;`
  with an inner `#![allow(unused)]`.
- `fail_cfg_attr_expanded`: `#![cfg_attr(test, allow(dead_code))]`, built
  with `--test`.
- `fail_nested_outer_attr_in_support`: exactly one warning (`AD-1`).
- `fail_warnings_group`: `#![allow(warnings)]`.
- `pass_root_suppression`: `#![allow(dead_code)]` and an inline
  `mod helpers { #![allow(dead_code)] }` in the root.
- `pass_warn_and_deny`: `#![warn(dead_code)]` and `#![deny(dead_code)]` in a
  support module.
- `pass_macro_generated`: a `macro_rules!` that emits
  `#[allow(dead_code)]`.
- `pass_allowed_by_lint_level`: `#[allow(test_support_dead_code)]` on the
  `mod` item (`AD-2`).
- `pass_harness_false`: built without `--test`, which proves `DEC-003` does
  not depend on `sess.opts.test`. This one should *fail*, emitting a warning,
  so name it `fail_harness_false`.
- `ui-non-test/pass_unit_test_crate`: copied into `<tmp>/src/`, built with
  `--test`, with a support module carrying `#![allow(dead_code)]`. It must be
  silent.

Snapshot tests (insta,
`crates/test_support_dead_code/src/diagnostics/snapshots/`): a snapshot for
each combination of locale (`en-GB`, `cy`, `gd`), suppression coverage
(`dead_code`, `unused`, `warnings`), and level (`allow`, `expect`). That is 18
snapshots, rendered as the three `DiagnosticText` strings. A review check
confirms that no help string recommends `expect(dead_code)`.

End-to-end evidence: the UI tests are the end-to-end path through the real
Dylint driver and rustc for compiler-observable behaviour. Suite registration
tests and the `cli_list_snapshot` test cover the installer and command-line
surface. A Cargo-workspace end-to-end over real `tests/` layouts is roadmap
11.3.3 and is out of scope here.

Quality criteria:

- Tests: `make test` passes, including every new kernel test, BDD scenario,
  UI fixture, and snapshot.
- Verification: `LP-1`, `LP-2`, `LP-3` verified by Verus; `LP-B` by Kani;
  `LP-D`, `SC-*`, and `TL-*` by proptest and rstest, with non-vacuity evidence
  recorded.
- Lint: `make lint` passes with no new suppressions beyond the generated-code
  `missing_docs` expectation in the `declaration` module.
- Formatting and docs: `make check-fmt`, `make markdownlint`, `make nixie`,
  and `make spelling` pass.
- Contracts: `make test-workflow-contracts` passes.

## Idempotence and recovery

Every step is an additive file or a small edit, and each milestone is one or a
few commits, so `git revert` of a milestone's commits restores the previous
plateau. The UI runner works in temporary directories and never writes into
`ui/`, except when blessing is done deliberately: copy `*.stderr` back by hand
(execplan 2-2-5 lesson). Verus and Kani caches live under `~/.cache/whitaker`.
Re-running `make verus-lexical-path` is safe.

## Artefacts and notes

Record here, during implementation: the Stage A probe transcript; the Verus run
line; the negative-control mutation results for `LP-1`, `LP-B`, `SC-1`, and
`TL-1`; the proptest class-coverage numbers; and the UI `.stderr` for
`fail_inner_allow_in_support_module`.

## Interfaces and dependencies

In `common/src/lexical_path/mod.rs`:

```rust
/// One lexical component of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathStep {
    /// A platform prefix and/or root directory, kept verbatim.
    Root(String),
    /// `.`
    Current,
    /// `..`
    Parent,
    /// A normal component.
    Name(String),
}

pub fn steps_of(path: &Utf8Path) -> Vec<PathStep>;
pub fn normalize_steps(steps: &[PathStep]) -> Vec<PathStep>;
pub fn path_of(steps: &[PathStep]) -> Utf8PathBuf;
pub fn anchor_and_normalize(working_dir: &Utf8Path, path: &Utf8Path) -> Utf8PathBuf;
```

In `common/src/lint_suppression/mod.rs`:

```rust
pub enum LintLevel { Allow, Expect, Warn, Deny, Forbid }
impl LintLevel { pub fn from_attribute_name(name: &str) -> Option<Self>; }

/// A lint name as written in a lint-level attribute; tool lints keep their prefix.
pub struct LintName(String);

pub struct LintLevelAttribute { pub level: LintLevel, pub names: Vec<LintName> }

pub enum DeadCodeCoverage { DeadCode, UnusedGroup, AllWarnings }
pub enum SuppressingLevel { Allow, Expect }
pub struct DeadCodeSuppression { pub level: SuppressingLevel, pub coverage: DeadCodeCoverage }

pub fn dead_code_suppression(attribute: &LintLevelAttribute) -> Option<DeadCodeSuppression>;
```

In `common/src/integration_test_layout/mod.rs`:

```rust
pub enum HarnessShape { FlatFile, DirectoryMain }
pub enum FileRole { CrateRoot, SupportModule, Unrelated }

pub struct IntegrationTestRoot { /* normalized absolute root, shape */ }
impl IntegrationTestRoot {
    pub fn classify(working_dir: &Utf8Path, crate_root: &Utf8Path) -> Option<Self>;
    pub fn role_of(&self, working_dir: &Utf8Path, file: &Utf8Path) -> FileRole;
    pub fn shape(&self) -> HarnessShape;
}
```

`FileRole::Unrelated` is returned for virtual or non-local files. In this crate
every local non-root file is a `SupportModule` (`DEC-004`). The variant exists
for 11.1.3, which may narrow membership.

In `crates/test_support_dead_code/src/driver/mod.rs`:

```rust
pub struct TestSupportDeadCode {
    root: Option<IntegrationTestRoot>,
    working_dir: Option<Utf8PathBuf>,
    governed_files: HashMap<ast::AttrId, FileRole>,
    localizer: whitaker_common::Localizer,
}
impl EarlyLintPass for TestSupportDeadCode {
    fn check_crate(&mut self, cx: &EarlyContext<'_>, krate: &ast::Crate);
    fn check_attribute(&mut self, cx: &EarlyContext<'_>, attr: &ast::Attribute);
}
```

Dependencies: no new crates. New development-dependency edges are
`whitaker-common` → `googletest`, `pretty_assertions`, and `insta` (workspace
pins), plus the new crate's edges listed in Stage C.

## Revision notes

- 2026-11-11: initial draft from the planning agent and the Wyvern
  reconnaissance team. Awaiting expert review.
