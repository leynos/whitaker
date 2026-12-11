# Implement `string_continuation_style` as a post-expansion early lint

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: APPROVED. The plan is approved as a whole. The three decisions that
were open at first review have been answered and are now settled: `DEC-009`
(scope) is approved, `DEC-013` (manual applicability for the first release) is
approved, and `DEC-014` resolves to a single lint name.

## Purpose / big picture

Whitaker's house style says a long string literal should be spelled with
`concat!()` rather than an escaped newline continuation. Reviewers keep
applying that rule by hand, and they keep getting it wrong: some continuations
cannot be replaced without changing what the program does.

After this change, a Rust author who writes

```rust
let text = "alpha \
            beta";
```

and runs `cargo whitaker` (or `cargo dylint --lib string_continuation_style`)
sees a warning offering a fix that rewrites the expression to
`concat!("alpha ", "beta")`, byte-for-byte equivalent at runtime. The same
author who writes

```rust
let header = format!(
    "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\n\
     Content-Type: application/octet-stream\r\n\r\n",
    body.len(),
);
```

sees **nothing**, because `format!(concat!(...))` cannot implicitly capture
`status_line` and the rewrite would not compile. The lint is deliberately
asymmetric: it fires only when the replacement is proven safe.

Observable success:

1. `cargo nextest run -p string_continuation_style --all-features` passes,
   including a UI matrix that pins both the firing and the non-firing cases,
   and in which every machine-applicable suggestion is actually applied by
   `rustfix`, recompiled, and asserted to preserve the evaluated string.
2. The suite library reports the new lint:
   `cargo dylint list` includes `string_continuation_style`.
3. `docs/users-guide.md` documents the rule, its exemptions, its
   configuration, and how to ask it why it did or did not fire.
4. Running the lint over Whitaker itself produces no findings on the
   pull-request-296 fixture reproduced in the crate's `ui/` directory.

## Constraints

Hard invariants. Violating one requires escalation, not a workaround.

- **Evaluated-value preservation.** A suggested rewrite must produce a string
  whose evaluated bytes are identical to the original literal's. There is no
  acceptable margin here.
- **Never emit a suggestion that has not been checked at run time.** Before
  attaching any applicability above `MaybeIncorrect`, the lint must itself
  compare the original literal's evaluated bytes against the replacement's. On
  mismatch it emits nothing. See `LEM-EMIT-1`.
- **Near-zero false positives.** When the lint cannot prove safety it must be
  silent. Prefer `Ignore`/`RequireContinuation` over a speculative diagnostic.
- **The adapter never panics.** A panicking `EarlyLintPass` aborts the user's
  build with an internal-compiler-error-shaped message that looks like a
  compiler bug. Every fallible recovery maps to a `RequireContinuation` or
  `Ignore` disposition. No `#[expect]` of a panic-class lint (`unwrap_used`,
  `expect_used`, `indexing_slicing`, `string_slice`, `panic_in_result_fn`,
  `unreachable`) is permitted anywhere in either new crate. All offset
  arithmetic uses `checked_*`; `None` means `UnrecoverableSourceSpan`.
- **No macro-argument surgery.** The lint must not add explicit format
  arguments (`status_line = status_line`) to unlock a rewrite. See RFC 0002
  §Non-goals.
- **Module size.** No source file added by this work may exceed 400 lines
  (`AGENTS.md` §Code style).
- **British English.** Comments and documentation use en-GB-oxendict spelling,
  except where quoting an external API.
- **Domain purity.** The pure scanning, classification, and
  rewrite-construction logic lives in a crate that has no `rustc_*` dependency
  at all. See `DEC-010`.
- **No changes to existing lints' behaviour.** This plan adds a lint; it must
  not alter the diagnostics of the nine existing standard lints. The one
  exception is `bumpy_road_function`, which migrates onto the shared label
  helper of `DEC-012` with identical output, pinned by its existing fixtures.
- **Suite structure.** Do not force an early pass into
  `rustc_lint::late_lint_methods!`/`declare_combined_late_lint_pass!`. Register
  it separately (RFC 0002 §Suite integration).
- **Toolchain.** `rust-toolchain.toml` pins `nightly-2026-05-28`. Do not bump
  it.

## Tolerances (exception triggers)

- **Scope.** The repository owner authorized continuing the approved milestones
  on 2026-10-27 after the branch exceeded the original limits of 30 files and
  1800 net lines outside the two new crates. Escalate any scope outside the
  approved milestones. The new crates remain bounded by their milestone
  contents; if `crates/string_continuation_style/src/` exceeds 900 lines in
  total, stop and escalate, because the adapter was meant to be thin.
- **Dependencies.** Four changes are pre-authorized (`DEC-006`): add
  `googletest`, add `pretty_assertions`, promote `serial_test`, and add
  `log`/`tracing` dev-dependency edges to workspace pins that already exist.
  Any other dependency: stop and escalate. Note that `rustc_lexer` is already a
  workspace dependency and needs no authorization (`SURP-011`).
- **Public interface.** `whitaker-common` gains two additive functions
  (`DEC-012`). Any non-additive change to its public API: stop and escalate.
- **Time.** If any milestone exceeds two working days, stop and escalate with
  the current state. `EP-M0a` is boxed at two hours: if the transcript is not
  producible in that time, escalate with partial evidence and proceed on the
  `DEC-002` default.
- **Verification.** Kani: if the harness does not discharge within 20 minutes
  at its starting bound, shrink the bound rather than waiting, and record the
  reduced bound as a stated limit. If it does not discharge at the smallest
  meaningful bound after one working day, stop and escalate. Verus: if
  `LEM-REWRITE-1` is not discharged after one working day, stop and escalate
  with the open goals — do not weaken the lemma. (Both figures are calibrated
  against
  `docs/execplans/7-2-7-kani-verification-of-bounded-min-hasher-sketch-invariants.md`,
  which records two days for a comparable obligation.)
- **Test wall-clock.** `make test` wall-clock is measured before Step 1 and
  recorded as `EV-BASELINE`. If it grows by more than 40 per cent, stop and
  escalate with the measurement; the likely response is to move this crate into
  its own CI job, as the Makefile already does for three other lint crates via
  `TEST_EXCLUDES`.
- **Iterations.** If a UI fixture's `.stderr` cannot be made stable after 4
  attempts, stop and escalate; unstable diagnostic output usually means the
  span recovery is wrong, not that the fixture needs another nudge.
- **Ambiguity.** If a decision materially changes which source shapes the lint
  fires on, stop and present options with trade-offs.

## Risks

- **Risk: validation and delegation services are currently unreachable.**
  Severity: high. Likelihood: uncertain. `build-limits-status` returned
  `Operation not permitted` for the supervisor socket; the escalated query was
  interrupted before producing a result. CodeGraph and context-pack MCP calls
  returned `user cancelled MCP tool call`, so the required source navigation
  and source-anchored scrutineer hand-off are not available yet. Mitigation:
  continue source work using the checked-in plan, pinned compiler sources, and
  Leta where it starts; do not compile, commit, delegate, or claim gates until
  the required services respond.

- **Risk: a literal captured by a `$l:literal` macro matcher looks
  root-context and is not.** Severity: high. Likelihood: high. This is the
  soundness hole `SURP-012` documents. It is the reason `DEC-002` adopts a
  wrapper-depth gate rather than RFC 0002's root-syntax-context test.
  Mitigation: the depth counter, plus `NV-DEPTH-1`, plus a
  `pass_literal_macro_capture` fixture that must be silent and whose
  gate-inversion control must make it fire.

- **Risk: wrapper-depth accounting misses an abstract-syntax-tree node kind.**
  Severity: high. Likelihood: medium. The counter must be maintained across
  every node kind that can contain an expression. Miss one and an expanded
  literal slips through with a suggestion. This is the one part of the design
  that is not pure-domain, so `proptest`, Kani, and Verus cannot reach it.
  Mitigation: `LEM-DEPTH-1` enumerates the enclosing node kinds and pairs each
  with a fixture; the run-time value gate of `LEM-EMIT-1` catches the
  consequence even when the cause slips through; the release applicability
  default of `DEC-013` means the first release cannot write to source.

- **Risk: the suggestion applies incorrectly under `cargo fix`.**
  Severity: high. Likelihood: low after mitigation. Mitigation: three
  independent layers. First, `LEM-EMIT-1`'s run-time value comparison inside
  the lint. Second, `// run-rustfix` fixtures that apply the suggestion, diff
  it against a checked-in `.fixed` file, recompile the result, and require it
  to produce no diagnostics (`SURP-014`). Third, `DEC-013`'s configuration
  default, which withholds `MachineApplicable` entirely in the first release.

- **Risk: release builds have overflow checks off; tests have them on.**
  Severity: high. Likelihood: medium. `installer/src/builder.rs:87` builds lint
  libraries with `--release`, and the workspace declares no
  `[profile.release]`, so `overflow-checks = false`. UI tests build with a plain
  `cargo build`, so checks are on. For a lint whose correctness is byte-offset
  arithmetic, a subtraction underflow panics in tests and wraps silently in the
  shipped artefact. Mitigation: `checked_*` arithmetic everywhere (a
  Constraint), `arithmetic_side_effects = "deny"` for both new crates, and
  `overflow-checks = true` added to `[profile.release]`.

- **Risk: the Kani harness is intractable.**
  Severity: medium. Likelihood: medium. A symbolic-length heap container driven
  through a nested loop is the exact shape that stalled the clone-detector
  proofs. Mitigation: start at a body length of 5 over a three-symbol alphabet,
  use a fixed-capacity `cfg(kani)` sink instead of a `Vec`, derive the unwind
  bound from that capacity with a `const` assertion, and keep `INV-SCAN-2` out
  of the Kani harness (proptest covers it). Escalation budget is in
  `Tolerances`.

- **Risk: Verus proof drifts from the production scanner.**
  Severity: medium. Likelihood: medium. `LEM-REWRITE-1` reasons about
  `Seq<u8>`, which cannot be `#[path]`-included from a `&str`-based production
  module, so it is a spec mirror. Mitigation: state the trust boundary in the
  proof's module doc comment, as `docs/developers-guide.md` §Verus scope and
  trust boundary requires; add the proof to a CI job (`DEC-011`) so it cannot
  rot silently; and note that `LEM-REWRITE-2` and `LEM-EMIT-1`, which are what
  actually protect users, are discharged against real compiler behaviour rather
  than against the mirror.

- **Risk: the user cannot silence a correct-but-unwanted finding.**
  Severity: medium. Likelihood: medium. A build script that writes a generated
  file containing wrapped literals produces warnings on a file the user does
  not own and cannot annotate. Mitigation: `DEC-013`'s configuration table
  ships in the first release, with `excluded_crates`, `excluded_paths`, and an
  unconditional skip for literals whose source file lies outside the workspace
  root or under the target directory.

- **Risk: the fixture matrix doubles the serialized test critical path.**
  Severity: medium. Likelihood: high without mitigation. Every dylint UI test
  runs in the `serial-dylint-ui` nextest group at `max-threads = 1` with a
  10-minute `terminate-after`. Mitigation: `DEC-009` removes 14 fixtures from
  this plan; `EV-BASELINE` makes the growth measurable; a crate-specific
  `slow-timeout` override is in the Step 5 edit list; and the `Tolerances`
  entry names moving the crate into its own CI job as the prepared response.

## Progress

- [x] (2026-08-21) Branch created from `harden-lint-config` and pushed with
      upstream tracking.
- [x] (2026-08-21) Reconnaissance of crate template, suite integration, i18n,
      and testing conventions completed.
- [x] (2026-08-21) RFC 0002's compiler-API assumptions verified against
      `nightly-2026-05-28`.
- [x] (2026-08-21) First draft written.
- [x] (2026-08-21) Six-lens design review completed; fourteen further findings
      recorded in §Surprises & discoveries and eight decisions revised.
- [x] (2026-08-21) `DEC-009`, `DEC-013`, and `DEC-014` answered by the
      repository owner; the feature moved from roadmap item 2.2.10 to its own
      step, §2.4 String continuation style, and the branch, this file, and the
      pull request renamed to match.
- [x] (2026-08-21) RFC 0002 substantively revised: the two soundness defects
      corrected, the superseded mechanics replaced, and the staging and
      configuration decisions folded in. Status stays *Proposed* until this
      plan is approved.
- [x] (2026-10-18) Plan approved as a whole; implementation commenced under
      the implementation skill.
- [x] (2026-10-25) Approval status reaffirmed before resuming implementation.
- [x] (2026-10-30) Approval status reaffirmed before rebasing onto the pull
      request target (`harden-lint-config`) and continuing implementation.
      The target already contains this branch's merge-base, so no replay was
      required.
- [x] (2026-10-18) EP-M0a: expansion-shape probe. `EV-M0-transcript` recorded;
      `SURP-012` reproduced in the identifier-control form, so `DEC-002`'s
      depth gate proceeds unchanged. One refinement recorded as `SURP-017`.
- [x] (2026-10-26) Rebase and post-rebase validation completed. The target
      remained at `afb1e4ac`; the series needed no replay changes. All requested
      gates passed after the `EV-REBASE-VALIDATION` resource-recovery rerun, and
      the branch was pushed with an exact lease.
- [x] (2026-10-26) Step 2: both crate skeletons and the pure-crate package-list
      entry are in place; metadata resolved. The adapter scaffold needed the
      generated `LintPass` supertrait glue and its narrowly scoped
      `missing_docs` expectation. All focused checks and exact-candidate gates
      then passed; evidence is recorded in `EV-STEP2-SCAFFOLD`.
- [x] (2026-10-26) EP-M1 implementation and its pure-layer non-vacuity
      controls are complete. Focused tests, doctests, Kani, Verus, and all six
      sequential full-repository gates pass; evidence is recorded in `EV-M1`
      and `EV-M1-FULL-GATES`.
- [x] (2026-10-26) Scope tolerance audit completed. Before EP-M1, the branch
      already changed 48 paths and added 3,252 net lines outside the two new
      crates; the EP-M1 candidate reaches 51 paths and 3,507 net lines.
- [x] (2026-10-27) The repository owner instructed implementation to continue
      after the scope audit. Proceed with the milestones already specified in
      this plan despite the recorded branch-wide file and line counts. Retain
      the adapter size limit and all other tolerances and constraints.
- [x] (2026-11-01) Resumed from the exact tracked branch head. The existing
      worktree contains uncommitted pure rewrite-gate and configuration work;
      no EP-M2 adapter or UI matrix is present yet. The required build
      supervisor status query and codegraph/context-pack calls are unavailable,
      so Rust validation and agent hand-off remain pending while source work
      continues.
- [x] (2026-11-01) The first resumed implementation pass added a partial
      adapter and EP-M2 UI fixtures, plus a draft EP-M3 position gate. The
      adapter `src/` tree reached 1,400 lines, exceeding the 900-line
      stop-and-escalate tolerance. Implementation stopped and the owner then
      directed continuation; see `DEC-017` for the bounded response.
- [x] (2026-11-01, superseded) Resume within the existing 900-line cap. Stage
      EP-M3 after EP-M2, and keep private unit tests under `tests/support` with
      `#[path]` declarations, following existing repository practice. The EP-M2
      source tree is at the 900-line cap. The adapter sends recovered cooked
      bodies through the pure classifier and checks evaluated values before
      emitting; literal-pattern expressions are excluded from its positive
      candidate set. The wrapper-depth matrix includes expanded let, item,
      statement, derive, and nested-expansion fixtures. The UI harness supplies
      machine applicability only to prove `run-rustfix`; the shipped default
      remains manual. `make fmt` and `make check-fmt` pass. The first full
      package run compiled the adapter and exercised the unit tests; remaining
      UI setup evidence is recorded below. This describes the work in flight;
      it is retained for the sequence of events, not as outstanding work.
      EP-M2, EP-M3 and EP-M5 are complete and committed — see the completion
      entries below.
- [x] (2026-11-03, superseded) The first compiler-backed EP-M2 UI run reached
      all 18 fixtures after the harness switched to Whitaker's
      toolchain-qualified runner. That run identified edition and proc-macro
      auxiliary metadata mistakes, an identity-only nested-expansion fixture,
      and six missing diagnostic goldens. The auxiliary now uses the standard
      proc-macro UI directives; the C-string fixture's edition header now uses
      the parser's unspaced `// edition:2024` form. The nested fixture now
      creates blocks and statements in both macro expansions. The six
      diagnostics were reviewed against their `.fixed` replacements and added
      explicitly. In the subsequent package run, the adapter compiled, 35
      non-UI tests passed, and 17/18 main UI fixtures passed. The six
      run-rustfix fixtures, derive output, and nested expansion all passed;
      only the edition header failed because `// edition: 2024` emitted
      `--edition= 2024`. Nextest exhausted its configured retries and stopped
      before the three locale runs. The package log is
      `/tmp/test-whitaker-2-4-1-string-continuation-style-post-expansion-early-lint-package.out`.
      The locale directories are now run sequentially from one serialized test
      entry, with per-directory panic capture so a missing locale golden does
      not prevent later locales from producing output. Superseded: the
      edition-header failure and the missing locale goldens were fixed, and the
      2026-11-05 entry below records all four locale suites passing.
- [x] (2026-11-04) Rebased onto `origin/main` and retargeted the pull request
      from `harden-lint-config` to `main`. Sixteen child commits were replayed
      across the exclusive boundary `afb1e4ac`; the twenty-one
      `harden-lint-config` commits that already landed on `main` were not
      replayed. Every conflict was resolved by keeping both branches' intent:
      `main`'s `version = "0.2.11"` on the `rustc_*` path dependencies plus this
      branch's new dependency pins; `main`'s deletion of the
      `lint-whitaker`/`lint-clippy` split and `WHITAKER_PACKAGES`, plus this
      branch's `verus-string-literals` and `kani-string-literals` targets;
      `main`'s removal of `[lints] workspace = true` from the lint crates, plus
      the `serial_test` promotion this branch had made by editing the same four
      manifests. `Cargo.lock` was taken from `main` and rebuilt with
      `cargo update --workspace`, as instructed. Two repair commits follow the
      replay: `f94f0e1b` repairs the entity-level merge driver's corruption of
      four files and restores the workspace-inherited versions of the two new
      crates; `df20763e` applies repository formatting.
- [x] (2026-11-05) All four requested gates pass on the rebased candidate,
      run sequentially: `make check-fmt` (exit 0), `make lint` (exit 0,
      4m36s), `make typecheck` (exit 0, 26m12s), and `make test` (exit 0;
      nextest 2231 tests run, 2231 passed, 6 skipped, 13,413s, then the
      `dylint_testing` lib suite 19/19). The seven Clippy findings introduced
      by the merge were fixed at source — a redundant closure, a
      `reversed_empty_ranges` literal, and import-order drift — not
      suppressed. Logs are under `/tmp/{check-fmt,lint,typecheck,test}-2-4-1-*.out`.
- [x] Step 2: scaffold both crates. Commit `ea36d5e9`.
- [x] EP-M1: pure domain crate.
- [x] EP-M2: plain cooked string literals. The adapter compiles and all 18
      main UI fixtures pass, including the six `run-rustfix` fixtures, the
      derive-generated implementation, and the nested expansion. The three
      locale directories run from one serialized entry and pass.
- [x] EP-M3: source-authored format strings from compiler built-ins. The
      adapter dispatches `ExprKind::FormatArgs` to `format_args_rewrite`, which
      requires a source literal with a cooked body, a safe span, an outermost
      expansion frame named in the RFC's 18-name set, and no
      `FormatArgumentKind::Captured` argument. Five `fail_*` and five `pass_*`
      fixtures cover it; see `EV-M3`.
- [x] EP-M5: suite, installer, tooling, and documentation integration. All
      twenty Step 5 items are discharged, two of them as recorded decisions
      rather than as specified: item 7 by `DEC-019` (membership confirmed, the
      crate-specific `slow-timeout` refused) and item 8 by `DEC-020` (a
      separate `.github/workflows/proofs.yml` rather than a `ci.yml` job). See
      `EV-M5`.
- [x] Roadmap item 2.4.1 marked done.
- [x] (2026-11-05) Step 5 item 7 evidence recorded. `cargo nextest show-config
      test-groups --profile ci -p string_continuation_style --all-features`
      lists all four UI entries — `tests::ui::{ui, ui_cy, ui_fallback,
      ui_gd}` — under the `serial-dylint-ui` group via the broad override's
      `test(tests::ui::)` clause. `crates/string_continuation_style` has no
      integration target named `ui`, so `(binary(ui) & test(=ui))` does not
      reach it. The broad 20 m `slow-timeout` stands; a crate-specific one
      would have to precede the broad entry and would displace it as the
      first `serial-dylint-ui`-grouped override, which
      `tests/nextest_ui_filter.rs` and `nextest_profile_test.py` both read by
      position. Log:
      `/tmp/show-config-whitaker-2-4-1-string-continuation-style-post-expansion-early-lint.md.out`;
      see `DEC-019`.
- [x] (2026-11-05) Step 5 item 8 delivered as
      `.github/workflows/proofs.yml`. `make kani` and `make verus` run nightly
      at 03:17 UTC, on `workflow_dispatch`, and on pull requests touching
      `verus/**`, `crates/whitaker_string_literals/**`, the `scripts/install-*`
      and `scripts/run-*` verifier scripts, or the workflow itself. It is its
      own workflow rather than a `ci.yml` job because three contracts pin that
      file's job set and because `ci.yml`'s triggers are unconditional; see
      `DEC-020`. `make test-workflow-contracts` passes with it in the tree:
      795 passed in 73.52 s.
- [x] (2026-11-05) Every UI fixture root carries a `//!` module doc block.
      The 23 reached by the first sweep, plus `ui-cy/`, `ui-gd/` and
      `ui-fallback/fail_plain_join.rs`, which the sweep missed because the
      locale variants live beside `ui/` rather than inside it. Each block is
      placed after the compiletest directive and the crate attribute, and
      before the first item, so `#![warn(...)]` stays on line 1 and the
      `:1:9` lint-level citation in every golden is unaffected. Adding six
      lines to a `fail_*` fixture moves its `const` from line 3 to line 9, so
      the `.stderr` citations were renumbered by hand — `bless` is hardcoded
      `false` in `compiletest_rs 0.11.2` (`common.rs:424`) and the vendored
      harness passes `..Config::default()` with no override. The `.fixed`
      files carry the same block, because `fail_join_beside_attribute.fixed`
      sets that precedent. Evidence: `cargo nextest run -p
      string_continuation_style --all-features --lib` is 79/79, including all
      four locale UI suites; log
      `/tmp/ui2-2-4-1-string-continuation-style-post-expansion-early-lint.md.out`.
- [x] (2026-11-05) Source editability became an injected query. It used to read
      `env::current_dir()` and `CARGO_TARGET_DIR` inside `is_editable_source`,
      which runs once per candidate literal, and mapped every environmental
      failure to `false`. `SourceEditPolicy` (`src/driver/edit_policy.rs`) now
      resolves the workspace root and target directories once in `check_crate`
      and is passed to both rewrite entry points; `is_editable` is a pure
      function of the path it is given. The default `target` directory is
      excluded whether or not `CARGO_TARGET_DIR` is set, so an override cannot
      re-admit it. The policy is `Option`: `None` means the root could not be
      resolved, and the pass then reports nothing rather than guessing. The
      test that read the process working directory was replaced by seven cases
      over fixed paths. See `DEC-022`.
- [x] (2026-11-05) Silence fixtures now name a committed control. The pairing
      was prose — `pass_shadowed_println.rs` said its control was "recorded in
      the ExecPlan", which no gate reads — so `tests/silence_control_tests.rs`
      now requires every `ui/pass_*.rs` to declare `//! Control: <fixture>.rs`,
      requires that file to exist, and requires it to carry a `.stderr` golden.
      A `pass_*` fixture alone cannot distinguish a working gate from a lint
      that never fires; the control is what makes the silence meaningful.
- [x] (2026-11-05) The configuration schema is now tested through TOML rather
      than through constructed values. `config_tests.rs` previously injected a
      finished `StringContinuationStyleConfig` via `StubReader`, so
      `deny_unknown_fields` and `deserialize_string_set` were never exercised.
      Nine cases now parse real TOML: both applicability spellings, each field
      defaulted independently, an unknown field, an unknown applicability
      value, a non-array exclusion value, non-string entries, malformed arrays,
      and a fully populated section.

## Surprises & discoveries

`SURP-001` to `SURP-010` were found while validating RFC 0002 against the
pinned toolchain. `SURP-011` to `SURP-016` came out of the design review.
Compiler citations are to
`~/.rustup/toolchains/nightly-2026-05-28-x86_64-unknown-linux-gnu/lib/rustlib/rustc-src/rust/compiler/`.
Note that this is the `rustc-src` component, not the `rust-src` component at
`lib/rustlib/src/rust/`, which contains only `library/`.

- **SURP-001: rustc already proves "the format string was written in source".**
  `rustc_ast::FormatArgs::is_source_literal` is computed by
  `rustc_parse_format::Parser::new`, which compares the recovered source
  snippet against the parsed input and returns `false` when a proc macro has
  respanned the literal (the fix for rust-lang/rust#114865). Evidence:
  `rustc_parse_format/src/lib.rs:302-345`;
  `rustc_builtin_macros/src/format.rs:290`. Impact: RFC 0002 §Format strings
  steps 3 and 4 are largely discharged by checking this one flag.

- **SURP-002: `FormatArgs::span` is the format-string literal token's span.**
  `make_format_args` constructs `FormatArgs { span: fmt_span, .. }` where
  `fmt_span` comes from `expr_to_spanned_string`, which returns `expr.span` of
  the fully-expanded format-string expression — the literal token including its
  quotes when `is_source_literal` holds. `Span::from_inner(InnerSpan)` maps a
  byte offset within that token to a source span. Evidence:
  `rustc_builtin_macros/src/format.rs:170-181, 675-681`;
  `rustc_builtin_macros/src/util.rs:61-101`; `rustc_span/src/lib.rs:1256`.
  Impact: no bespoke span arithmetic over the enclosing macro call is needed.
  See also `SURP-013`, which draws a further consequence.

- **SURP-003: `uncooked_fmt_str` carries the raw source body and is not
  newline-appended.** The `Symbol` in
  `FormatArgs::uncooked_fmt_str: (token::LitKind, Symbol)` is
  `token_lit.symbol` — the raw, unescaped source text between the quotes.
  `println!`-family macros append `\n` to the cooked symbol (`fmt.symbol`) but
  leave `uncooked_symbol` untouched. Evidence: `rustc_ast/src/format.rs:44-59`;
  `rustc_builtin_macros/src/util.rs:61-101`;
  `rustc_builtin_macros/src/format.rs:190-192`. Impact: the scanner's input is
  `uncooked_fmt_str.1.as_str()` for format strings and `token::Lit::symbol` for
  plain literals. The `token::LitKind` discriminant is the cooked-versus-raw
  and type discriminator RFC 0002 §Decision matrix needs.

- **SURP-004: `EarlyContext` implements `LintContext`; `Diag::span_suggestion`
  exists.** Evidence: `rustc_lint/src/context.rs:619`;
  `rustc_errors/src/diagnostic.rs:918`. Impact: the diagnostic path mirrors
  `bumpy_road_function`'s
  `cx.emit_span_lint(LINT, span, DiagDecorator(|lint| { ... }))`, adding
  `lint.span_suggestion(...)`.

- **SURP-005: `register_early_pass` exists, and the factory runs once per
  crate.** `register_early_pass` takes `impl Fn() -> EarlyLintPassObject`
  (`rustc_lint/src/context.rs:168`). The only site that instantiates
  `early_passes` is `rustc_interface/src/passes.rs:469`, inside the
  `early_lint_checks` query, called once per crate; the pre-expansion site at
  `passes.rs:97` uses the separate `pre_expansion_passes` list. Impact:
  per-crate state in the pass is sound *today*. `SURP-015` records why the plan
  does not rely on that.

- **SURP-006: `EarlyContext` has no `TyCtxt`.**
  `ExpnData` gives `kind: ExpnKind::Macro(MacroKind, Symbol)`,
  `macro_def_id: Option<DefId>`, `def_site: Span`, `allow_internal_unstable`,
  and `parent_module` (`rustc_span/src/hygiene.rs:969-1015`), but turning a
  `DefId` into a crate name or definition path needs `TyCtxt`, which
  `EarlyContext` does not hold. Early lints do run inside a query
  (`rustc_interface/src/passes.rs:400`), so a `TyCtxt` exists on the thread,
  reachable through `rustc_middle::ty::tls`. Impact: this drove the first
  draft's open architecture question. `DEC-002` now closes it without needing
  `TyCtxt` at all.

- **SURP-007: rustc normalizes CRLF out of source before lexing.**
  `normalize_src` calls `normalize_newlines`
  (`rustc_span/src/lib.rs:2510-2528`), so every literal `Symbol` and every
  `span_to_snippet` result contains LF only. Impact: RFC 0002 §Continuation
  scanner's CRLF branch is unreachable from the rustc adapter. See `DEC-004` and
  `SURP-016`.

- **SURP-008: `googletest` and `pretty_assertions` are not yet dependencies,
  and `serial_test` is pinned per-crate.** Neither appears in any manifest.
  `serial_test = "4.0.1"` is pinned identically in four crates:
  `conditional_max_n_branches`, `function_attrs_follow_docs`,
  `module_must_have_inner_docs`, and `no_std_fs_operations`. Impact: see
  `DEC-006`.

- **SURP-009: `rustc-literal-escaper` is already in `Cargo.lock`, and
  `ra_ap_syntax` re-exports it.** Version 0.0.4 is present transitively;
  `ra_ap_syntax-0.0.334/src/lib.rs:65` has
  `pub use rustc_literal_escaper as unescape;`. Impact: `DEC-007` originally
  proposed adding it as a direct oracle dependency. That decision is now
  withdrawn — see `SURP-014`.

- **SURP-010: `log 0.4.33`'s facade macros capture `$($arg:tt)+`, and have
  grown a `logger:` control.** `log::info!` matches
  `(logger: $logger:expr, target: $target:expr, $($arg:tt)+)`,
  `(target: $target:expr, $($arg:tt)+)`, `(logger: $logger:expr, $($arg:tt)+)`,
  and `($($arg:tt)+)`, forwarding to `log!` and then `__log!`; key-value fields
  are separated from the message by `;`. Evidence:
  `~/.cargo/registry/src/*/log-0.4.33/src/macros.rs:75-115, 252-270`. Impact:
  RFC 0002's `log` allowlist is already stale, roughly one year after it was
  written, over a single new control. That is the empirical basis for `DEC-009`.

- **SURP-011: `rustc_lexer` is already a workspace dependency and is pure.**
  `Cargo.toml:44` pins `rustc_lexer = "0.1.0"`, the crates.io mirror, used by
  `crates/whitaker_clones_core` (see `src/token/normalize.rs`). It needs no
  `rustc_private` plumbing and it vendors an `unescape` module. Impact: the
  re-lex check that `LEM-APPLY-1` needs, and the unescaper that `LEM-EMIT-1`
  needs, are both available inside a pure crate at zero dependency cost. The
  first draft treated the lexer as an unmet need and the escaper as requiring
  approval; both were wrong.

- **SURP-012: root syntax context does not prove the literal is unwrapped.**
  In `rustc_expand/src/mbe/transcribe.rs`, `maybe_use_metavar_location` returns
  either the original token or one respanned with the call-site context. Either
  way a `$l:literal`-captured token reaches `check_expr` with
  `span.ctxt().is_root() == true`. So for

  ```rust
  macro_rules! shout { ($l:literal) => { let _x = $l; } }
  shout!("alpha \
          beta");
  ```

  every gate in RFC 0002 §Ordinary string expressions passes, and the lint
  would emit a machine-applicable suggestion that does not compile — the exact
  failure the Constraints forbid. The *container* of the substituted literal
  does carry the macro definition's marked context (`Marker::mark_span`,
  `transcribe.rs:92-103`), so tracking enclosing expanded nodes is the
  discriminator that `is_root()` is not. `EarlyLintPass` provides the needed
  hooks: `check_expr`/`check_expr_post`, `check_item`/`check_item_post`,
  `check_stmt`, and `check_mac_def` (`rustc_lint/src/passes.rs:143-172`).
  Impact: this is a soundness defect in RFC 0002, not in the plan's reading of
  it. It drives `DEC-002` and requires an RFC amendment.

- **SURP-013: `SURP-002` deletes half of RFC 0002's allowlist specification.**
  RFC 0002 §Detection architecture asks the lint to "parse the source-authored
  token tree and prove that the selected literal occupies the stated position"
  — argument 0 for `format!`, 1 for `write!`, 2 for `assert_eq!`. Since
  `FormatArgs::span` *is* the format-string literal token's span, there is
  nothing to count and no token tree to parse. RFC 0002 §Non-goals separately
  forbids "inspecting arbitrary macro token trees whose grammar Whitaker cannot
  prove", so the RFC contradicts itself here. Impact: the position-proving
  machinery is dropped. Only the question "is the enclosing macro one whose
  matcher accepts an expression here" remains, and for compiler built-ins there
  is no macro-by-example matcher to break — `format_args!` parses an
  expression, and `write!`/`writeln!` forward through `$($arg:tt)*`.

- **SURP-014: `compiletest_rs` supports `// run-rustfix`, and
  `dylint_testing` does not support `TRYBUILD=overwrite`.**
  `dylint_testing 6.0.4` depends on `compiletest_rs 0.11.2`, not `trybuild`
  (`Cargo.lock:784-799`), and builds a `compiletest::Config` with
  `..Config::default()`, so `bless` is always `false`. The documented way to
  update a `.stderr` is to read the "Actual stderr saved to PATH" line from the
  report and copy that file
  (`~/.cargo/registry/src/*/dylint_testing-6.0.4/src/lib.rs:90-92`). Far more
  valuable: `compiletest_rs` in `Mode::Ui` honours a `// run-rustfix` header.
  When present it applies the machine-applicable suggestions with `rustfix`,
  diffs the result against a checked-in `.fixed` file, **compiles the fixed
  code**, and fails if it either does not compile or still produces diagnostics
  (`compiletest_rs-0.11.2/src/runtest.rs:2627-2645`). Impact: three things the
  first draft treated as unsolved come free. Applying the fix is verified.
  Recompiling it is verified. Idempotence — the fixed code producing no further
  diagnostics — is verified. And because the fixed code is *compiled*, a
  `const _: () = assert!(...)` inside the `.fixed` file makes **rustc itself**
  the value-preservation oracle, with no dependency and no shared lineage with
  our own unescaper. This is why `DEC-007` is withdrawn.

- **SURP-015: dylint UI fixtures needing dev-dependencies live in `examples/`,
  not `ui/`.** `Makefile:14-19` states it: "`dylint_testing::Test::example`
  builds them with each lint crate's dev-dependencies (tokio, rstest); `ui/`
  fixtures are standalone and cannot carry those."
  `crates/no_unwrap_or_else_panic`, `no_expect_outside_tests`, and
  `rstest_helper_should_be_fixture` all have `examples/` directories driven
  through `Test::example` and one rstest case per fixture, each spawning a
  cargo subprocess. Impact: any fixture needing `log` or `tracing` in scope
  must live in `examples/` and costs a cargo build, not a bare `rustc`
  invocation. It also means a `tracing/log`-feature fixture cannot coexist with
  a `tracing`-without-`log` fixture in one crate, because Cargo unifies
  dev-dependency features. This is a further argument for `DEC-009`.

- **SURP-016: the real continuation whitespace rule is not what RFC 0002
  says.** RFC 0002 §Continuation scanner specifies "spaces and tabs, plus
  complete LF or CRLF sequences" and says a lone carriage return makes the span
  unrecoverable. Both escapers disagree.
  `rustc-literal-escaper-0.0.4/src/lib.rs:442-472` and the vendored
  `rustc_lexer-0.1.0/src/unescape.rs:260-267` both skip every byte in
  `{b' ', b'\t', b'\n', b'\r'}`, in any order, until the first byte outside
  that set. A bare carriage return is skipped, not rejected, and CRLF has no
  special status. The current escaper additionally excludes the formfeed
  character (rust-lang/rust#136600) and warns on a skipped blank line and on a
  following non-ASCII whitespace character. Impact: `INV-SCAN-3` as first
  stated would have verified the scanner against a wrong specification. The
  corrected rule is now normative, and RFC 0002 §Continuation scanner must be
  amended.

- **SURP-017: `-Zunpretty=expanded,hygiene` does not annotate string
  literals, and a captured format string never reaches `FormatArgs`.** Found at
  `EP-M0a`. The pretty-printer emits a syntax-context annotation only for
  `Ident`, `NtIdent`, `Lifetime`, and `NtLifetime` tokens
  (`rustc_ast_pretty/src/pprust/state.rs:748-775`); a `Lit` token prints bare.
  The direct probe for "does a captured literal carry a root context?" is
  therefore unavailable from that flag alone. The same expansion machinery *is*
  observable with a captured identifier: `take_ident!(rootfn)` prints
  `fn rootfn /* 2842#0 */`, while an identifier written in the macro body prints
  `fn body_fn /* 2841#5 */`. A metavariable supplied at the call site arrives
  with the root context; the macro's own tokens carry the mark. That is exactly
  the asymmetry `SURP-012` predicts for literals, and it is why the *container*
  is the only reliable discriminator. One consequence is narrower than the
  first draft assumed: `format!("{}", capture_literal!( "captured {} join"))`
  expands to `format_args!("{0}", "captured {} join")` — a `$l:literal` used as
  a *format string* is not propagated into `FormatArgs` at all, because the
  outer macro sees a metavariable and `is_source_literal` is false. The
  wrapper-depth gate is therefore mandatory for the plain `ExprKind::Lit` path
  (`EP-M2`); on `EP-M3`'s path it is defence in depth. `DEC-002` stands
  unchanged. Impact: `EV-M0-transcript` records the identifier probe in place
  of the unavailable literal probe, and the toolchain-bump runbook in the
  developers guide names it.

- **SURP-018: `EarlyLintPass` has no `check_stmt_post`, so `DEC-002`'s counter
  cannot be written as stated.** Found while reading the pinned toolchain's
  `rustc_lint` to plan `src/driver/depth.rs`. `EarlyContextAndPass::visit_stmt`
  (`rustc_lint/src/early.rs:119-130`) calls `check_stmt`, walks the statement,
  and returns; there is no `_post` callback. `check_local`, `check_block`,
  `check_arm`, and `check_ty` are likewise unpaired. The complete paired set is
  `check_item`/`check_item_post`, `check_expr`/`check_expr_post`,
  `check_pat`/`check_pat_post`, `check_trait_item`/`check_trait_item_post`,
  `check_impl_item`/`check_impl_item_post`, both `check_attributes` hooks, and
  `enter_where_predicate`/`exit_where_predicate`
  (`rustc_lint/src/passes.rs:137-175`). Impact: incrementing in `check_stmt`
  without a matching decrement leaves the counter permanently non-zero after
  the first expanded statement, which silences the lint for the rest of the
  crate. The obvious workaround — count only the node kinds that *do* have
  paired hooks, namely `check_item`, `check_trait_item`, `check_impl_item`, and
  `check_expr` — is **not sufficient**, and the reason is the whole point of
  `SURP-012`. For `macro_rules! shout { ($l:literal) => { let _x = $l; } }`,
  the expanded ancestor of the substituted literal is a `Local` inside a
  `Stmt`, both of which are unpaired and neither of which is an expression. The
  nearest paired expanded ancestor does not exist: the enclosing function item
  is *not* expanded, because the macro call sat in the function body. A
  paired-hooks-only counter would therefore report depth zero and emit the
  unsound suggestion that `SURP-012` exists to prevent. Resolution adopted:
  stop trying to maintain depth through the lint hooks at all. `check_crate`
  runs its own `rustc_ast::visit::Visitor` over the crate — the same AST the
  pass will later be walked over — with explicit enter/exit push-pop for every
  container kind, including the unpaired ones. That traversal records the set
  of literal-expression spans that occur at depth zero into an
  `FxHashSet<Span>`, and computes `DEC-002`'s crate-scoped shadow kill switch
  in the same pass. `check_expr` and the `FormatArgs` path then emit only for
  expressions whose span is a member. Membership is keyed on the *safe* set
  rather than the unsafe set deliberately: if the analyser misses a container
  kind, the literal is absent from the safe set and the lint stays silent,
  which is the failure direction the Constraints require. Cost: one extra
  abstract-syntax-tree walk per crate; `EV-M2-cost` measures it. The standard
  hooks still do the emitting, so `#[allow]`, `#[expect]`, and lint-level
  scoping keep working — emitting from the analyser instead would bypass the
  `with_lint_attrs` bookkeeping in `EarlyContextAndPass` and lose them.
  `LEM-DEPTH-1` is restated against the analyser: its push/pop balance is
  structural, and the fixture matrix must include the `shout!` shape above,
  since that is the case a hooks-only counter cannot see. Date/Author:
  2026-10-18, implementation agent, while planning `EP-M2`; corrected the same
  day after the first draft of this entry proposed the unsound
  paired-hooks-only counter.

- **SURP-019: the entity-level merge driver silently corrupts Rust files and
  leaves no conflict marker.** Found while rebasing onto `origin/main` on
  2026-11-04. The user-wide `weave` merge driver resolved several files without
  reporting a conflict, then wrote output that a compiler rejects: it deleted a
  `//!` module doc from `common/src/i18n/helpers.rs`, spliced a stray
  `use`-list fragment and an orphan `};` into `common/src/i18n/tests.rs` and
  `crates/bumpy_road_function/src/driver/diagnostic.rs`, and replaced the body
  of `run_fixture_under_test_harness` in
  `crates/no_expect_outside_tests/src/lib_ui_tests.rs` with a mangled fragment.
  None of those files had a textual conflict; the driver applied entity-level
  edits to them anyway. Detection is cheap and must not be skipped:
  `cargo fmt --all -- --check` fails immediately with
  `unexpected closing delimiter`, and `make check-fmt` is the first gate.
  Mitigation adopted: restore each mangled file from the pre-merge commit
  (`a6d28440`), delete the `// weave: run 'weave explain ...'` trailers the
  driver appends, and only then run the gates. Several of the corrupted files
  lay outside this branch's diff, so "it is not my change" is not a defence.
  Date/Author: 2026-11-05, implementation agent.

- **SURP-020: `main` removed the `lint-whitaker` gate this plan's Step 5 relied
  on.** `AGENTS.md` and the `Makefile` on `main` no longer define `lint-clippy`,
  `lint-whitaker`, or `WHITAKER_PACKAGES`; `make lint` is now
  `cargo doc --workspace --no-deps` followed by `cargo clippy $(CARGO_FLAGS)`
  with `--all-targets --all-features`. The Dylint UI fixtures under `examples/`
  were the reason that split existed; `main` now handles their exclusion
  differently. Impact on this plan: the `Tolerances` note that
  "`make lint-whitaker` cannot reach cdylib lint crates" no longer describes
  the repository, so the two new crates inherit policy through
  `[lints] workspace = true` plus `--all-targets --all-features`, and that is
  what `make lint` now proves. `main` also deleted `[lints] workspace = true`
  from the individual lint manifests; the two new crates keep theirs because
  they were added by this branch and nothing supersedes them. Date/Author:
  2026-11-05, implementation agent.

## Decision log

- **DEC-001: Implement as a post-expansion early lint, per RFC 0002.**
  Rationale (corrected after review): pre-expansion cannot see
  `FormatArgumentKind::Captured`. A late high-level intermediate representation
  pass cannot see `ExprKind::FormatArgs` at all, because format arguments are
  lowered away — that, not loss of source spelling, is the real disqualifier.
  Source spelling *is* recoverable at any phase through `span_to_snippet`, so
  RFC 0002 §Alternatives considered's stated reason for rejecting a late pass
  is imprecise and should be amended. Date/Author: 2026-08-21, planning agent.

- **DEC-002: Prove the *position*, not the macro's identity. RESOLVED.**
  The first draft left three options open, all of which existed only to answer
  "which macro produced this literal". The lint does not need that answer. It
  needs "is anything standing between this literal and the compiler", which is
  answerable from `EarlyContext` alone. The adopted design:
  1. **Wrapper depth.** Fire only for expressions at depth zero, where depth is
     the number of enclosing abstract-syntax-tree containers whose span
     `from_expansion()`. This closes `SURP-012`, which `is_root()` alone does
     not.
     *Amended 2026-10-18 after `SURP-018`: the first draft maintained the
     counter in the lint hooks, incrementing in `check_stmt` among others.
     `nightly-2026-05-28` has no `check_stmt_post` (`check_local`,
     `check_block`, `check_arm`, and `check_ty` are likewise unpaired), and the
     paired hooks alone do not cover the `$l:literal` capture case that
     `SURP-012` is about. The depth set is therefore computed by a
     `rustc_ast::visit::Visitor` run from `check_crate`, with explicit
     push/pop for every container kind, recording safe literal spans into a
     `FxHashSet` that the emitting hooks consult. `SURP-018` gives the full
     argument, including why membership is keyed on the safe set.*
  2. **Built-in name set.** For `ExprKind::FormatArgs`, require the outermost
     non-root frame of the literal span's expansion chain to be
     `ExpnKind::Macro(MacroKind::Bang, sym)` with `sym` in a fixed set:
     `format_args`, `format`, `print`, `println`, `eprint`, `eprintln`,
     `write`, `writeln`, `panic`, `todo`, `unimplemented`, `unreachable`,
     `assert`, `debug_assert`, `assert_eq`, `assert_ne`, `debug_assert_eq`,
     `debug_assert_ne`. The outermost frame is the invocation the user typed.
  3. **Crate-scoped shadow kill switch.** A bare name check is only sound if
     the name cannot be shadowed. Using `check_mac_def` and `check_item`, if
     the crate under compilation defines a `macro_rules!`/`macro` with any
     name in the set, or contains a `use` whose terminal segment is one, or a
     `#[macro_use] extern crate`, the lint disables itself for that crate.
     Blunt, and biased entirely towards silence.
  Consequences: no `TyCtxt`, no `rustc_middle`, no thread-local reach-through,
  no two-pass registration, no shared storage, and no allowlist table. `log` and
  `tracing` fail the outermost-frame check and produce silence by construction
  rather than by policy — which is what `DEC-009` wants. Costs accepted: the
  residual hole is a crate reaching a same-named macro by a path none of the
  three switches observes; the failure mode is silence, so it is undetectable
  from inside the lint. And wrapper-depth accounting is a new correctness
  surface that the pure-domain verification cannot reach; it gets `LEM-DEPTH-1`
  and its own fixture matrix instead. Date/Author: 2026-08-21, planning agent,
  on the design review's alternatives finding.

- **DEC-003: Hexagonal split — domain modules take no rustc types.**
  The scanner, the policy, and the rewriter are pure over `&str` and byte
  offsets. The rustc adapter converts abstract-syntax-tree nodes into a
  `LiteralFacts` value and converts a disposition back into spans. The
  diagnostic adapter converts a disposition into localized output. Rationale:
  the `hexagonal-architecture` skill's dependency rule, and the practical
  benefit that every provable invariant lives in the pure half. Note the
  review's caution, accepted: the adapter is where the byte offsets are, and
  byte offsets are the whole risk. `DEC-003` must not aim the verification
  effort away from the danger. That is what `LEM-EMIT-1`, `LEM-SPAN-1`, and
  `LEM-DEPTH-1` exist for. Date/Author: 2026-08-21, planning agent.

- **DEC-004: Keep the whitespace rule complete in the pure scanner; do not
  claim adapter coverage for carriage returns.** Rationale: `SURP-007` and
  `SURP-016`. The pure scanner is a reusable component whose contract should be
  complete and *correct*; the adapter never feeds it a carriage return. The
  verification plan records this as an explicit reachability bound rather than
  pretending to cover it. Date/Author: 2026-08-21, revised 2026-08-21 after
  `SURP-016`.

- **DEC-005: One diagnostic per literal, with one whole-literal replacement.**
  Rationale: RFC 0002 §Decision matrix, final row. Cascaded per-continuation
  suggestions would overlap under `rustfix`, which reports that it could not
  apply the fixes and can leave a file partially rewritten. Date/Author:
  2026-08-21, planning agent.

- **DEC-006: Dependency changes.**
  Add `googletest` and `pretty_assertions` to `[workspace.dependencies]`; the
  task brief authorizes both and neither is present. Promote `serial_test` from
  four identical per-crate `4.0.1` pins to a workspace pin and migrate all four
  crates. `log` and `tracing` dev-dependency edges are not needed: `DEC-009`
  moved the facades to roadmap item 2.4.2. Date/Author: 2026-08-21, planning
  agent.

- **DEC-007: WITHDRAWN.** The first draft proposed adding
  `rustc-literal-escaper` as a differential oracle. `SURP-014` supplies a
  strictly better one at zero cost: the compiler under test. A
  `const _: () = assert!(...)` inside a `.fixed` file is adjudicated by rustc's
  own escaping implementation during the run-rustfix recompile, with no
  possibility of shared misunderstanding. `SURP-011` supplies the in-process
  unescaper for `LEM-EMIT-1` from an existing workspace dependency.
  Date/Author: 2026-08-21, withdrawn 2026-08-21 after review.

- **DEC-008: SUPERSEDED by `DEC-009`.** The first draft proposed rejecting
  `log`'s `logger:` control. `DEC-009` removes the `log` allowlist entirely.

- **DEC-009: Move `log` and `tracing` support out of this item. APPROVED.**
  The facades are cut by construction — `DEC-002`'s outermost-frame check
  produces silence for them — rather than by deferral, so nobody ships half an
  allowlist. Rationale: the roadmap text for this work never mentioned either
  crate. They were the sole driver of the whole `TyCtxt` question. The
  allowlist is a policy table over third-party macro grammars that change
  between versions, and `SURP-010` shows RFC 0002's was already stale roughly a
  year after it was written. `SURP-015` shows their fixtures cannot all live in
  one crate anyway, because Cargo unifies dev-dependency features. They
  accounted for 14 of roughly 34 fixtures on a serialized test path. Accepted
  cost: in service codebases long strings disproportionately live in log
  messages, which is exactly where the hand-application this work replaces
  actually happens. Coverage there is deferred, not abandoned. Consequence: the
  approver directed that the whole feature move out of §2.2 Core lint
  implementations into its own roadmap step rather than overburdening that step.
  `docs/roadmap.md` now carries §2.4 String continuation style with three
  tasks: 2.4.1 (this plan), 2.4.2 (the facade allowlist, to be designed against
  a shipped baseline), and 2.4.3 (`DEC-013`'s promotion to machine
  applicability). The branch, this file, and the pull request were renamed to
  match. Date/Author: 2026-08-21, planning agent; approved 2026-08-21 by the
  repository owner.

- **DEC-010: Put the pure domain in its own plain-library crate.**
  Create `crates/whitaker_string_literals/` as an ordinary `rlib` with no
  `crate-type` override and no rustc dependency, following
  `crates/whitaker_clones_core/` exactly. `crates/string_continuation_style/`
  becomes a thin `cdylib` adapter that depends on it. Rationale: five problems
  collapse into one fix. Kani has never run inside a `cdylib` lint crate in
  this repository, and `whitaker_clones_core` proves it works in a plain crate.
  Verus proofs `#[path]`-include production modules from plain crates. Doctests
  on the pure functions actually run, because the crate is not in `LINT_CRATES`
  and therefore not in `DOCTEST_EXCLUDES`. `make lint-whitaker` can cover it,
  because `WHITAKER_PACKAGES` can include a crate that builds as an ordinary
  library — which means the 400-line ceiling is *gate-enforced* for the domain
  rather than merely asserted. And domain purity becomes structural rather than
  a conformance check that no `--all-features` gate would ever notice.
  Date/Author: 2026-08-21, planning agent, on the review's structural findings.

- **DEC-011: Put Kani and Verus in continuous integration.**
  Neither runs today; `.github/workflows/` contains one proof-adjacent step,
  `scripts/check-verus-fragment-id-bridge.sh`, which is four `grep -F` calls. A
  proof outside a gate is a comment. Add a `proofs` job running `make kani` and
  `make verus`, scheduled nightly and on pull requests that touch `verus/**`,
  `crates/whitaker_string_literals/**`, or `scripts/run-*.sh`. Rationale: the
  plan spends most of its verification budget on artefacts that would otherwise
  be discharged once by hand and never re-run. The toolchain-bump scenario is
  the concrete danger: a bump patches the adapter to compile, the `.stderr`
  fixtures get re-blessed as "diagnostic drift", and nobody notices the proof
  now describes code that no longer exists. Date/Author: 2026-08-21, planning
  agent.

- **DEC-012: Promote a label-resolution helper into `whitaker-common`.**
  Add
  `safe_resolve_label(localizer, resolution, attribute, report_bug,
  fallback) -> String`
  and `normalize_fluent_output(text: String) -> String`, and make
  `strip_isolating_marks` delegate to the latter. Migrate `bumpy_road_function`
  onto them in the same change. Rationale: three divergent normalization
  contracts already exist in-tree — `strip_isolating_marks` strips
  `{U+2068, U+2069}`; `bumpy_road_function` and `no_std_fs_operations` strip
  different sets including `U+FFFD`; `conditional_max_n_branches` *replaces*
  them with a quote character. Copying the workaround would make a fourth.
  Stripping `U+FFFD` is itself a bug: it is how Fluent signals an unresolved
  placeable, so deleting it converts "this translation is broken" into "this
  translation reads plausibly and is wrong". The typed
  `BundleLookup::attribute(MessageKey, AttrKey, &Arguments)` already exists at
  `common/src/i18n/diagnostics.rs:73-93` and is bypassed by every caller. The
  change is purely additive, so it sits inside `Tolerances`. Date/Author:
  2026-08-21, planning agent.

- **DEC-013: Ship a configuration table, defaulting to manual applicability.
  APPROVED.** RFC 0002 says "No configuration section is proposed. The proof
  predicate is the configuration." For a warn-level style lint that is
  defensible; for a lint that writes to source files it is the wrong instinct
  for release one. Adopted: a `[string_continuation_style]` table in
  `dylint.toml` with `applicability = "manual" | "machine"` defaulting to
  `"manual"`, plus `excluded_crates` and `excluded_paths` mirroring
  `no_std_fs_operations`'s shape exactly. Under `"manual"` the diagnostic still
  prints the full replacement; only the unattended write is disarmed. Flipping
  one line in `dylint.toml` arms the fixer estate-wide once the run-rustfix
  harness has proven itself over real rewrites, with no rebuild. Independently
  of the setting, skip any literal whose source file lies outside the workspace
  root or beneath the target directory, with a new
  `RequiredReason::GeneratedSourceFile` and a fixture pinning it. The
  motivating case is a build script writing `$OUT_DIR/protocol.rs`, included
  with `include!`: the user cannot annotate a file they do not write, and a fix
  would rewrite a file the next build deletes. Consequence: promoting the
  default from `"manual"` to `"machine"` is deliberately *not* in this plan's
  scope. It is roadmap item 2.4.3, gated on field evidence from an
  apply-and-recompile pass over the estate. This plan builds the machinery that
  makes that evidence collectable — the `// run-rustfix` fixtures of `SURP-014`
  and the run-time value gate of `LEM-EMIT-1` — and stops there. Date/Author:
  2026-08-21, planning agent; approved 2026-08-21 by the repository owner.

- **DEC-014: One lint name. SETTLED.**
  Ship a single lint, `string_continuation_style`, covering both the
  plain-literal and format-string branches, as RFC 0002 and the roadmap
  describe. Rationale, from the approver: a user does not care about the
  internal split between the two branches unless their semantics are
  fundamentally different, and here they are not — both say "this source-line
  join could be a `concat!()`". The review's alternative of a second
  `format_string_continuation_style` name would have bought `#[allow]`
  granularity between a high-confidence and a lower-confidence branch, at the
  cost of exposing an implementation boundary in the user-facing lint list. With
  `DEC-013`'s configuration table providing a kill switch and `DEC-002` making
  the format branch no riskier than the plain one, that granularity has no
  remaining user to serve. Date/Author: 2026-08-21, planning agent; settled
  2026-08-21 by the repository owner.

- **DEC-015: Order the adapter's checks cheapest-first, normatively.**
  RFC 0002 §Ordinary string expressions puts `span_to_snippet` and a re-lex at
  step 2, before anything has established the literal is a candidate. That runs
  a source-file binary search and a `String` allocation for every cooked
  literal in the crate — plausibly 30,000 to 80,000 per full-workspace build
  here, for a candidate rate of essentially zero
  (`git ls-files '*.rs' | xargs grep -c '\\$'` finds no continuation
  backslashes in this repository at all). Worse, `span_to_snippet` on a foreign
  `SourceFile` decodes an external crate's source out of crate metadata and
  retains it in the `SourceMap` for the rest of the compilation. Normative
  order: (1) `token::LitKind::Str`, touching no source map; (2) the uncooked
  `Symbol` contains `\` followed by LF — an interned lookup and an
  allocation-free scan; (3) wrapper depth is zero and the span is not from an
  expansion; (4) only then `span_to_snippet` and the re-lex. Date/Author:
  2026-08-21, planning agent.

- **DEC-016: Construct the localizer in `check_crate`, never in `check_expr`.**
  `SharedConfig::load()` clones a `toml::Value` and runs a serde deserialize
  per call, and building a Fluent bundle is not free. Every existing lint does
  this in `check_crate`; `EarlyLintPass` offers the same hook. Stated
  explicitly because the first draft quoted the idiom without naming the hook,
  and a literal reader could reasonably have put it in `check_expr`.
  Date/Author: 2026-08-21, planning agent.

- **DEC-017: Resume implementation without increasing the adapter cap.** After
  the 900-line tolerance was reached, the owner directed implementation to
  continue. Keep the cap and the accepted milestone scope: finish and validate
  EP-M2 before restoring EP-M3, and place private unit/UI test modules under
  `crates/string_continuation_style/tests/support`, included from their owning
  modules with `#[path]`. This matches existing repository practice and keeps
  those tests in the same `cfg(test)` targets; it does not omit test coverage.
  If the production adapter later exceeds 900 lines, stop and present concrete
  design options instead of raising the limit. Date/Author: 2026-11-01,
  implementation agent following the owner's continuation instruction.

- **DEC-018: Keep span/walk callback generation local to `WrapperDepth`.** A
  repository search found no existing helper for the repeated visitor shape
  that wraps one AST node's span and invokes its matching `visit::walk_*`
  function. The small `visit_with_span!` macro is therefore local to
  `driver/depth.rs`; it is permitted only for callbacks with that exact
  invariant. Callbacks with extra state, alternate spans, or special traversal
  rules remain explicit methods. The macro is not a repository-wide extension
  point. Rationale: reduce mechanical duplication without hiding the audited
  list of span-bearing wrapper kinds. Date/Author: 2026-11-03, implementation
  agent.

- **DEC-019: Leave the broad 20-minute Dylint allowance as the only one for
  `string_continuation_style`.** Step 5 item 7 asks for a crate-specific
  `slow-timeout` override beside the membership check, and the membership check
  is discharged but the override is not, because it cannot do what it was meant
  to do. Its UI entries are `tests::ui::{ui, ui_cy, ui_gd, ui_fallback}` in the
  **lib** target, reached through `src/lib.rs`'s
  `#[path = "../tests/support/tests.rs"]`; there is no `tests/ui.rs`, so
  `crates_with_integration_ui_test()` in `nextest_ui_filter.rs` does not list
  this crate and the `(binary(ui) & test(=ui))` clause never applies to it. All
  four already match the existing broad override's `test(tests::ui::)` clause
  at 20 minutes. A narrower override would have to be placed **before** that
  entry, because nextest applies the first override matching each setting, and
  doing so fails two existing contracts: `nextest_ui_filter.rs` reads the first
  `serial-dylint-ui`-grouped override and requires it to carry
  `retries.count >= 1`, and `nextest_profile_test.py` requires exactly one
  override per exact filter string per profile. Placed after, it is inert for
  `slow-timeout`. The allowance stays at 20 minutes, but it is the broad
  entry's existing headroom rather than a figure these four entries need:
  measured on 2026-11-05 they took 31.3 s warm in isolation (15.7 s, 4.6 s, 5.6
  s and 5.3 s) and 157.7 s inside the full 2,231-test run (83.6 s, 17.9 s, 23.6
  s and 32.6 s), the difference being contention rather than work. An earlier
  revision of this decision cited "roughly eleven minutes"; that figure came
  from a cold, heavily contended run and is not reproducible warm. Date/Author:
  2026-11-05, implementation agent.

- **DEC-020: Ship the proofs lane as its own workflow, not a `ci.yml` job.**
  `DEC-011` names `.github/workflows/ci.yml` and a `proofs` job, and this
  records why neither is followed literally. `ci_telemetry_test.py` pins
  `ci.yml`'s job set to the three suite lanes and requires the shared
  start/report telemetry pair as the second step of every job; a proof job has
  no telemetry endpoint to report to, so the only ways to add it there are to
  widen that contract or to fake telemetry.
  `lane_deduplication_contract_test.py` reads every job in the tree for a
  second execution of the Rust suite, so the placement matters repository-wide,
  not just inside one file. And the path-filtered trigger `DEC-011` asks for
  cannot be expressed by `ci.yml`'s unconditional `on:` block at all. The
  separate `.github/workflows/proofs.yml` carries the same two commands, the
  nightly and path-filtered triggers, and a concurrency guard on the PR event.
  Date/Author: 2026-11-05, implementation agent.

- **DEC-021: Run only the provable decomposition harness in `make kani`.**
  The first `Proofs` run failed because `run_decomposition_harnesses` invoked
  `cargo kani` with no `--harness` filter, which ran all four
  `propagate_labels` harnesses in one ten-minute scope. That is not a packing
  problem. Measured against a warm cache on 2026-11-05, three of the four time
  out on their own: `returns_vector_per_input`, `preserves_label_indices`, and
  `bounded_return_for_any_max_iterations` each reached a 300 s cap at 3.7-4.0
  GiB, and the first consumed 578 s of a 600 s cap while still climbing. Only
  `verify_propagate_labels_zero_iterations_keeps_initial_labels` proves, in 43
  s at 1.5 GiB, because it returns before entering the propagation loop.
  Splitting the group per harness therefore cannot produce verdicts, and
  raising either limit cannot either: the memory growth is unbounded rather
  than slow, so a larger cap trades a timeout for an OOM kill. The lane is
  scoped to the harness that reaches a verdict, and the three intractable ones
  stay runnable by name so the blocker remains reproducible. Reporting a
  timeout as a pass was rejected: it would let the lane assert coverage it does
  not have, which is the drift `DEC-011` exists to prevent. The blocker itself
  is pre-existing and documented — roadmap item 6.4.6 left it open and
  `docs/brain-trust-lints-design.md` records CBMC state explosion in runtime
  containers. Date/Author: 2026-11-05, implementation agent.

- **DEC-022: Resolve source editability once, at the compiler boundary.**
  The lint only offers a rewrite for a file the user can edit, and that
  decision was made by `is_editable_source`, which called `env::current_dir()`
  and read `CARGO_TARGET_DIR` every time it ran. It runs once per candidate
  literal, so the same two host facts were re-read for every string in the
  crate, and each of the four failure modes collapsed to `false` — an
  unreadable environment, an unreadable working directory, and a genuinely
  generated file were indistinguishable to a caller and to a test.
  `SourceEditPolicy` now resolves both facts once in `check_crate`, where the
  compiler boundary already lives, and the per-literal query is
  `is_editable(&Utf8Path) -> bool` over its fields. Three properties follow.
  The decision is testable against fixed paths, which is why the test that read
  the process working directory could be deleted rather than serialized. The
  default `target` directory stays excluded when `CARGO_TARGET_DIR` points
  elsewhere, because a build can still write there. And resolution failure is
  visible in the type: `from_env` returns `Option`, `check_crate` stores it, and
  `check_expr` returns early on `None`, so "cannot tell" reports nothing
  instead of offering an edit to generated code. Rejected alternatives: keep
  the env reads and inject only in tests (the production path would stay
  untested), and return a `Result` per literal (it would rebuild the same
  answer for every candidate and push a host failure into the diagnostic layer,
  which has no vocabulary for it). Date/Author: 2026-11-05, implementation
  agent.

## Outcomes & retrospective

All five milestones are implemented and their acceptance evidence is recorded:
`EP-M0a`, `EP-M1`, `EP-M2`, `EP-M3` and `EP-M5`. The remaining work is the
final gate run on the complete tree and the merge itself, neither of which
changes the plan's content.

Landed: the pre-approval planning work (RFC 0002 revision, roadmap restructure,
six-lens design review), the two-crate scaffold, the whole pure domain crate
`EP-M1`, and the plain-literal adapter `EP-M2` with its eighteen-fixture UI
matrix, six of which apply the suggestion with `run-rustfix` and recompile.
`EP-M3` then added the format-string branch, which cost one design reversal:
the wrapper-depth gate that `EP-M2` relies on does not apply to `FormatArgs`,
where a probe measured depth five, so the format path proves its position by
the enclosing expansion chain's outermost name instead. `EP-M5` wired the lint
into the suite, the installer and the docs, and put the two proof suites into
CI. On 2026-11-04 the branch was rebased from the long-lived
`harden-lint-config` target onto `main`, which is where this work will now
land; that replay is recorded in §Progress and cost two repair commits, both
documented in `SURP-019`.

Lessons. The rebase is where the actual risk was, not the lint code: an
entity-level merge driver rewrote files this branch never touched and produced
Rust that does not parse, and only the formatting gate caught it. Any future
rebase of this branch should treat `make check-fmt` as a corruption probe, not
a style check. Second, `main`'s gate list moved underneath a long-lived plan:
`lint-whitaker` is gone, and a plan that names a retired target is worse than
one that names none, because it reads as verification that no longer runs.
Third, the adapter's UI suite is a disproportionate cost of `make test` — the
`string_continuation_style` UI entries alone take 157.7 s of wall clock inside
the 2,231-test run logged in `test-2-4-1-*.md-3.out`, 3.3% of that run's
4,785.4-second nextest total for 0.2% of the tests. It is the four fixtures'
nested Cargo builds, not the lint itself: warm in isolation the same four take
31.3 s.

Two lessons come from the implementation rather than the process. A plan can
state a compiler fact confidently and be wrong: `DEC-002`'s depth gate is
correct for an expression written in source and meaningless for a `FormatArgs`,
where the builtin's def-site span makes the measured depth five regardless of
what the author wrote, and the plan's own `EP-M0a` probe would have found this
had it been run on the format path before the design was frozen. The second is
that a plan can also state a *repository* fact and be wrong: Step 5 items 7 and
8 both named a file and a mechanism that the repository's own contracts forbid,
and the contracts were right. In both cases the plan is amended rather than the
constraint.

One outcome is already recorded.
`docs/rfcs/rfc-0002-string-continuation-style.md` was substantively revised on
2026-08-21, before implementation, because two of the discoveries below are
defects in the design of record rather than divergences from it: `SURP-012`
would have shipped a source-corrupting suggestion, and `SURP-016` specifies the
wrong language rule. Annotating either would have left the RFC saying something
false. The revision also folded in `SURP-001`, `SURP-002`, `SURP-003`,
`SURP-007`, `SURP-010`, and `SURP-013`, `DEC-001`'s rationale correction, and
the consequences of `DEC-002`, `DEC-009`, `DEC-010`, and `DEC-013`. It carries
a §Revision history recording what changed and why.

RFC 0002 was moved to *Accepted* at `EP-M5`, with a §Revision history entry
recording the approval date and the three passages implementation had made
stale. The verification obligations, the configuration table, and the fixture
matrix are all described in both documents, so a change to any of them has two
homes; the RFC edit that `EP-M5` carried was exactly that check being run again
after `EP-M3`.

## Context and orientation

### What this repository is

Whitaker is a suite of [Dylint](https://github.com/trailofbits/dylint) lints
for Rust. Dylint loads compiled lint libraries into `rustc` at build time, so
each lint crate is a `cdylib` compiled against the pinned nightly compiler's
private crates.

Layout you need to know:

- `crates/<lint_name>/` — one directory per lint. Ten exist today.
- `crates/rustc_ast/`, `crates/rustc_lint/`, `crates/rustc_span/`,
  `crates/rustc_session/`, `crates/rustc_middle/`, `crates/clippy_utils/` —
  thin proxy crates re-exporting the nightly compiler crates. Depend on these
  by workspace alias, never on the raw `extern crate`.
- `crates/whitaker_clones_core/` — a plain `rlib` of pure logic used by lint
  crates. It carries Kani harnesses, `proptest` properties, `insta` snapshots,
  and Verus-bridged modules. **This is the template for
  `crates/whitaker_string_literals/`**, the new pure-domain crate.
- `common/` — the `whitaker-common` crate: pure helpers plus the Fluent
  localization engine.
- `suite/` — `whitaker_suite`, the aggregated `cdylib` bundling every lint.
- `installer/` — the `whitaker` command-line tool that builds, links, and
  stages lint libraries.
- `src/` — the top-level `whitaker` crate: the command-line tool plus the
  shared test harness (`src/testing/ui/`) and rustc-aware span helpers
  (`src/hir/`).
- `verus/` — Verus proof files, run out-of-band from Cargo.
- `docs/` — the knowledge base. Start at `docs/contents.md` and
  `docs/repository-layout.md`.

`rust-toolchain.toml` pins `nightly-2026-05-28` with `rustc-dev` and `rust-src`.

### Terms used in this plan

- **Cooked string literal** — an ordinary `"..."` literal, in which backslash
  escape sequences are interpreted. Contrast a *raw* literal `r"..."`, where
  they are not.
- **Continuation escape** — a backslash immediately followed by a source
  newline inside a cooked literal, plus the whitespace the compiler then
  consumes. Its evaluated value is empty.
- **Source-line join** — a continuation escape with source content both before
  it on its physical line and after the whitespace it consumes. Its only
  purpose is to wrap one logical string across two source lines. This is what
  the lint targets.
- **Layout trim** — a continuation used to suppress a leading or trailing
  source newline and indentation rather than to divide two fragments, as in
  `"\` at the very start of a literal. The lint leaves these alone.
- **Post-expansion early lint** — an `EarlyLintPass` running on the abstract
  syntax tree after macro expansion but before lowering to the high-level
  intermediate representation. It sees `ExprKind::FormatArgs`, which records how
  `format!`-family arguments were bound.
- **Implicit format capture** — writing `format!("{name}")` so that `name` is
  captured from the enclosing scope. The compiler permits this only when the
  format string is a direct source literal, which is exactly why a `concat!()`
  rewrite would break it.
- **Wrapper depth** — this plan's counter of enclosing abstract-syntax-tree
  nodes whose span came from a macro expansion. Zero means nothing stands
  between the literal and the compiler. See `DEC-002` and `SURP-012`.
- **Applicability** — rustc's confidence label on a suggestion.
  `MachineApplicable` means `cargo fix` may apply it unattended.
- **Bless** — replacing a `.stderr` expectation with the output the code
  currently produces. In this repository that is a manual copy, not a flag; see
  `SURP-014`.

### What exists today that you will copy

**Pure-domain crate shape.** `crates/whitaker_clones_core/Cargo.toml`: no
`[lib]` section, `publish = false`, workspace-inherited metadata,
`rustc_lexer = { workspace = true }`, and dev-dependencies including `insta`,
`proptest`, `rstest`, `rstest-bdd`, and `rstest-bdd-macros`. Kani harnesses
live in `#[cfg(kani)] mod kani;` modules; the workspace already declares
`unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }`
(`Cargo.toml:180`), so a crate with `[lints] workspace = true` needs no local
`check-cfg` entry.

**Lint crate shape.** `crates/no_unwrap_or_else_panic/` is the template:
`[lib] crate-type = ["cdylib", "rlib"]`, `publish = false`, and two features —
`dylint-driver` gating every compiler dependency as `optional = true`, and
`constituent = ["dylint-driver", "dylint_linting/constituent"]`. `src/lib.rs`
opens with `#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]`
and gates every module, with a `stub` module filling the crate when the feature
is off. The `crates/*` glob in the workspace `members` list picks up a new
directory automatically.

**Lint declaration.** `crates/conditional_max_n_branches/src/driver.rs:73-91`
wraps the declaration macro in a private module so the macro-generated,
source-location-free items do not trip `missing_docs`:

```rust
mod declaration {
    #![expect(
        missing_docs,
        reason = "dylint_linting macro expansion emits items with no \
                  documentable source location"
    )]
    use super::ConditionalMaxNBranches;
    dylint_linting::impl_late_lint! {
        /// ...
        pub CONDITIONAL_MAX_N_BRANCHES,
        Warn,
        "...",
        ConditionalMaxNBranches::default()
    }
}
pub use declaration::CONDITIONAL_MAX_N_BRANCHES;
```

`dylint_linting` 6 provides `impl_early_lint!` with the same shape.

**No early lint exists yet.** Every current lint is a `LateLintPass`. This will
be the repository's first `EarlyLintPass`, so write the registration from
`SURP-005`.

**Diagnostics.** `crates/bumpy_road_function/src/driver/diagnostic.rs:33-83` is
the model, being the only lint that emits per-item secondary labels:

```rust
let messages = safe_resolve_message_set(
    localizer, resolution, noop_reporter, || fallback_messages(/* ... */),
);
cx.emit_span_lint(
    BUMPY_ROAD_FUNCTION,
    input.primary_span,
    rustc_lint::errors::DiagDecorator(|lint| {
        lint.primary_message(messages.primary().to_owned());
        lint.span_note(input.primary_span, messages.note().to_owned());
        // one span_label per highlighted item
        lint.help(messages.help().to_owned());
    }),
);
```

`clippy_utils` is vendored but unused by every lint's logic; do not reach for
`span_lint_and_then`.

**Localization.** `whitaker_common::i18n` wraps
`fluent_templates::static_loader!` over `common/locales/{en-GB,cy,gd}/`. One
`.ftl` file per lint, named after the lint slug, with the message keyed by the
slug and attributes `.note`, `.help`, and `.label`. A lint obtains its
localizer once per crate in `check_crate` (`DEC-016`):

```rust
let shared_config = SharedConfig::load();
self.localizer = get_localizer_for_lint(LINT_NAME, shared_config.locale());
```

and resolves the primary/note/help triple by passing a
`MessageResolution { lint_name, key, args }` to
`safe_resolve_message_set(&localizer, resolution, noop_reporter, fallback)`.
Labels go through the new `safe_resolve_label` of `DEC-012`.

**UI tests.** `crates/no_std_fs_operations/src/tests/ui.rs` is the locale-aware
template:

```rust
use serial_test::serial;
use whitaker_common::test_support::with_locale;

#[test] #[serial] fn ui() { run_with_locale("ui", None); }
#[test] #[serial] fn ui_runs_in_welsh() { run_with_locale("ui-cy", Some("cy")); }
#[test] #[serial] fn ui_runs_in_gaelic() { run_with_locale("ui-gd", Some("gd")); }

fn run_with_locale(directory: &str, locale: Option<&str>) {
    with_locale(locale, || {
        whitaker::run_ui_tests!(directory)
            .expect("UI tests should execute without diffs");
    });
}
```

`#[serial]` is mandatory. Never mutate the environment directly in a test; use
`whitaker_common::test_support::{with_locale, with_env_var,
with_env_var_removed}`.
Note that nextest runs each test in its own process, so the real serialization
comes from the `serial-dylint-ui` group in `.config/nextest.toml`, whose
membership is an explicit filter — the layout above matches the
`test(tests::ui::)` clause, so do not rename it.

**Behavioural tests.** Feature files at `<crate>/tests/features/*.feature`;
step definitions at `<crate>/tests/<name>_behaviour.rs`. Scenarios bind by
crate-relative path and zero-based index. Fixtures carrying a "world" struct
are wrapped in `#[whitaker_test_macros::allow_fixture_expansion_lints]`.

**Suite registration.** `suite/src/lints.rs` holds two parallel, order-coupled
arrays: `SUITE_LINTS` and `SUITE_LINT_DECLS`.
`suite/tests/registration.rs::then_decls_align` asserts they agree.
`suite/src/driver.rs:65-68` is the function to extend.

**Two hard-coded lint lists.** `installer/src/resolution.rs:17` (`LINT_CRATES`,
a Rust slice) and `Makefile:58` (`LINT_CRATES`, a Make variable that
additionally contains `whitaker_suite`).

**Gates.** `make check-fmt`, `make typecheck`, `make lint`, `make test`,
`make markdownlint`, `make nixie`. Note two limits the first draft got wrong.
`make lint-whitaker` runs the suite only over `WHITAKER_PACKAGES`
(`Makefile:81`), which contains no lint crate, because `cargo dylint`'s plain
check build cannot provide `rustc_private` plumbing — so `module_max_lines` is
*not* enforced on `cdylib` lint crates today, and files over 400 lines already
exist there. It *can* be enforced on the new plain-library crate, which is one
of `DEC-010`'s reasons. And `DOCTEST_EXCLUDES` excludes every crate in
`LINT_CRATES`, so doctests in the `cdylib` crate never run.

### The upstream specification

`docs/rfcs/rfc-0002-string-continuation-style.md` is the design of record. Read
it in full before starting — but read §Surprises & discoveries here first. Two
of its clauses are defective (`SURP-012`, `SURP-016`) and several others are
superseded.

### Skills and documents to load

Skills: `rust-router`, then `rust-unit-testing` and `rust-types-and-apis`;
`hexagonal-architecture` for `DEC-003`; `proptest`; `kani`; `verus`; `leta` for
navigation (prefer `leta show`/`leta refs` over reading whole files);
`execplans` for keeping this document current; `commit-message`;
`en-GB-oxendict`.

Documents: `AGENTS.md`; `docs/whitaker-dylint-suite-design.md` (entirely
late-pass oriented, with no early-pass guidance — `EP-M5` adds it);
`docs/developers-guide.md`, especially §Verus scope and trust boundary and
§Toolchain and parser maintenance runbooks; `docs/users-guide.md` §Available
Lints; `docs/documentation-style-guide.md`;
`docs/rust-testing-with-rstest-fixtures.md` and
`docs/rstest-bdd-users-guide.md` (both adapted upstream material citing paths
that do not exist here — trust `AGENTS.md` and crate precedent over their
examples); `docs/complexity-antipatterns-and-refactoring-strategies.md`;
`docs/rust-doctest-dry-guide.md`;
`docs/execplans/7-2-7-kani-verification-of-bounded-min-hasher-sketch-invariants.md`
for what a comparable Kani obligation actually cost.

## Conformance basis

Upstream artefacts, at the revisions current on this branch (based on
`harden-lint-config` at `9b758d1`):

- **RFC-0002** — `docs/rfcs/rfc-0002-string-continuation-style.md`, status
  *Proposed*. The design of record, with the defects recorded above.
- **ROADMAP-2.4.1** — `docs/roadmap.md` §2.4 String continuation style, first
  task. Depends on ROADMAP-2.1.1 (lint crate template, done) and ROADMAP-2.3.4
  (locale selection, done). Its sibling tasks 2.4.2 (the `log` and `tracing`
  facade allowlist) and 2.4.3 (promotion to machine applicability) are
  explicitly out of scope here and depend on this one.
- **SUITE-DESIGN** — `docs/whitaker-dylint-suite-design.md`.
- **AGENTS** — `AGENTS.md`.
- **STYLE** — `docs/documentation-style-guide.md`.

There is no Terms of Reference document; ROADMAP-2.4.1 plus RFC-0002 serve that
role.

Trace links:

```plaintext
ROADMAP-2.4.1 -> RFC-0002 §Continuation scanner -> EP-M1 -> INV-SCAN-1 -> crates/whitaker_string_literals/src/continuation/tests.rs
ROADMAP-2.4.1 -> RFC-0002 §Rewrite construction -> EP-M1 -> LEM-REWRITE-1 -> verus/string_continuation_rewrite.rs
ROADMAP-2.4.1 -> SURP-012 -> EP-M2 -> LEM-DEPTH-1 -> crates/string_continuation_style/ui/pass_literal_macro_capture.rs
ROADMAP-2.4.1 -> RFC-0002 §Ordinary string expressions -> EP-M2 -> crates/string_continuation_style/ui/fail_plain_join.rs
ROADMAP-2.4.1 -> Constraints §evaluated-value -> EP-M2 -> LEM-EMIT-1 -> crates/string_continuation_style/ui/fail_value_preserved.fixed
ROADMAP-2.4.1 -> RFC-0002 §Why the motivating example passes -> EP-M3 -> crates/string_continuation_style/ui/pass_implicit_format_capture.rs
ROADMAP-2.4.1 -> RFC-0002 §Suite integration -> EP-M5 -> suite/tests/registration.rs::then_early_pass_registered
ROADMAP-2.4.1 -> AGENTS §Documentation maintenance -> EP-M5 -> docs/users-guide.md §string_continuation_style
```

## Verification plan

The structure in `DEC-003` and `DEC-010` was chosen so that every pure
obligation is reachable without a compiler session — and, learning from the
review, so that the *adapter's* obligations are named too, since that is where
the byte offsets are.

### Axioms (assumed, not verified here)

Each is discharged behaviourally at `EP-M0a` and recorded in
`EV-M0-transcript`, rather than resting on a source citation that a toolchain
bump invalidates.

- **AXIOM-1.** `is_source_literal == true` implies the format string was
  written as a direct literal whose recovered snippet matches the parsed input.
  Basis `SURP-001`. Boundary-verified by `pass_generated_format_string.rs`.
- **AXIOM-2.** `FormatArgs::span` is the format-string literal token's span,
  and `Span::from_inner(InnerSpan::new(a, b))` yields the sub-span at byte
  offsets `a..b` from that token's start. Basis `SURP-002`. Boundary-verified
  by the byte-exact `.stderr` caret positions and by `LEM-SPAN-1`.
- **AXIOM-3.** `uncooked_fmt_str.1` is the raw source body, unmodified by the
  `println!` newline append. Basis `SURP-003`. Boundary-verified by
  `fail_println_join`, whose `.fixed` file would gain a stray fragment.
- **AXIOM-4.** After a continuation escape's newline, Rust discards every
  subsequent byte in `{' ', '\t', '\n', '\r'}`, in any order, until the first
  byte outside that set, excluding formfeed. Basis `SURP-016`. This is the rule
  the scanner implements; `INV-SCAN-3` tests it.
- **AXIOM-5.** `concat!()` yields a `&'static str` and, when it supplies a
  format string, disables implicit named capture. Basis RFC-0002 §Source basis.
  Boundary-verified by `pass_implicit_format_capture.rs`.
- **AXIOM-6.** rustc normalizes CRLF to LF before lexing, so adapter-supplied
  bodies contain LF only, and rustc un-normalizes byte offsets back to on-disk
  positions before `rustfix` sees them. Basis `SURP-007`. The second half is
  boundary-verified by the Windows continuous-integration job running the
  run-rustfix fixtures.
- **AXIOM-7.** `register_early_pass` causes the pass to run once per crate,
  after expansion, before lowering. Basis `SURP-005`. Note `SURP-015`'s
  caution: the plan does not *depend* on the once-per-crate property for
  correctness, only for cost.

### Pure-domain obligations

**INV-SCAN-1 — continuation detection is backslash-parity-correct.**

- Statement: a byte offset `i` begins a continuation escape if and only if the
  byte at `i` is `\`, the maximal run of consecutive backslashes ending at `i`
  has odd length, and the byte at `i + 1` is a source newline.
- Method: `rstest` parameterized cases over the finite boundary partition
  (runs of length 0 to 4, before LF, before CR, before tab, before
  end-of-body), plus a Kani harness.
- Rationale: the parity rule is where a naive implementation goes wrong, and
  the interesting alphabet is tiny.
- Domain and bound: Kani over bodies of length ≤ 5 drawn from
  `{'\\', '\n', 'a'}` — 364 paths. Grow only if it discharges quickly. Use a
  `#[cfg(kani)]` fixed-capacity sink `[Option<Continuation>; 3]` in place of the
  `Vec`, mirroring `whitaker_clones_core`'s `KANI_MAX_RECORDED_PAIRS` pattern,
  and derive the unwind bound from that capacity with a
  `const _: () = assert!(...)`. **Stated limit:** the alphabet excludes `'\r'`,
  `'\t'`, and space, so the Kani result is not exhaustive over `INV-SCAN-3`'s
  whitespace set. Those bytes are covered by parameterized cases and proptest
  only.
- Artefact: `crates/whitaker_string_literals/src/continuation/tests.rs` and
  `.../continuation/kani.rs`.
- Evidence: `cargo nextest run -p whitaker_string_literals continuation::`
  and `scripts/run-kani.sh string-literals`. Both must fail before the scanner
  exists.
- Non-vacuity: `"a\\\nb"` (odd run, is a continuation) and `"a\\\\\nb"` (even
  run, is a literal backslash then a real newline) must both be exercised and
  classified differently. Negative control **NV-SCAN-1**: replace the parity
  test with `is_backslash(prev)` and require Kani to produce a counter-example
  naming the even-run input.

**INV-SCAN-2 — recorded ranges are well-formed.**

- Statement: for every emitted `Continuation`,
  `escape_range.start < escape_range.end <= skipped_whitespace_range.start <=
  skipped_whitespace_range.end <= body.len()`;
  continuations are strictly ordered; and no two combined intervals overlap.
- Method: `proptest`, asserted on every scan in every property test through a
  shared `assert_scan_well_formed` helper. Deliberately **not** in the Kani
  harness: an O(n²) pairwise assertion over a symbolic-length container buys
  nothing over proptest and is exactly the shape that stalls the solver.
- Domain: generated bodies mixing ASCII, Unicode, escaped quotes, escaped
  backslashes, blank lines, and one to five continuations.
- Artefact: `crates/whitaker_string_literals/src/continuation/props.rs`.
- Evidence: `cargo nextest run -p whitaker_string_literals continuation::props`.
- Non-vacuity: the generator is construction-based, not filter-based, and a
  `prop_assert!(scan.len() >= 1)` guard fails loudly if it stops producing
  continuations. Negative control **NV-SCAN-2**: make the scanner emit
  `skipped_whitespace_range = escape_range` and require the ordering or
  disjointness assertion to reject it.

**INV-SCAN-3 — the skipped-whitespace range matches the language rule.**

- Statement: `skipped_whitespace_range` covers exactly the bytes rustc
  discards after the continuation's newline, per `AXIOM-4`.
- Method: `rstest` cases for the boundaries (immediately-following content,
  blank lines, whitespace-only trailing run, mixed tab and carriage return, end
  of body), plus a `proptest` differential against
  `rustc_lexer::unescape::unescape_str` (`SURP-011`), plus — the strongest
  layer — the run-rustfix fixtures of `LEM-REWRITE-2`, where the real compiler
  adjudicates.
- Rationale: this is the obligation most likely to be got subtly wrong, and it
  is the one where independent oracles exist at two levels of strength.
- Domain: as `INV-SCAN-2`, with the added generator requirement that at least
  one continuation is followed by non-empty indentation.
- Artefact: `crates/whitaker_string_literals/src/continuation/props.rs`.
- Non-vacuity: the generator emits non-empty indentation after every newline,
  so an implementation deleting only `escape_range` fails. Negative control
  **NV-SCAN-3**: that exact mutation must be rejected with a diff showing the
  retained spaces.

**INV-CLASS-1 — classification is total and mutually exclusive.**

- Statement: every continuation receives exactly one of `Join`,
  `LeadingLayoutTrim`, `TrailingLayoutTrim`; `Join` holds if and only if there
  is source content before the backslash on its physical line *and* source
  content after all consumed whitespace; when neither side has content,
  `LeadingLayoutTrim` wins.
- Method: `rstest` parameterized cases over the 2×2 content matrix plus the
  precedence tie, and an `exactly_one_of` assertion inside the `INV-SCAN-1`
  Kani harness (free, since the symbolic input is already there).
- Domain: the five rows of RFC-0002 §Continuation scanner's table, plus the
  Kani bound above.
- Artefact: `crates/whitaker_string_literals/src/classification/tests.rs`.
- Non-vacuity: each variant must be produced by at least one case, and the
  Kani assertion must be `exactly_one_of`, not `at_least_one_of`. Negative
  control **NV-CLASS-1**: swap the precedence so `TrailingLayoutTrim` wins the
  tie, and require the precedence case to fail.

**LEM-REWRITE-1 — splitting and re-concatenating equals removal.**

- Statement: let `body` be the literal body and `R` a sorted,
  pairwise-disjoint sequence of sub-ranges. Let `fragments` be the `|R| + 1`
  maximal sub-sequences of `body` lying outside `R`. Then
  `concat(fragments) == body with every range in R removed`.
- Method: Verus deductive proof over `Seq<u8>`, by induction on `|R|`,
  **inducting on the last range, not the first**. With `r_{n-1}` removed first,
  `body.subrange(0, r_{n-1}.start)` is untouched and no index-rebasing lemma is
  needed; inducting from the left would require one, and that is where these
  proofs stall in Z3.
- Rationale: this is the algebraic core of the suggestion, it must hold for
  every literal length and join count, and it is a pure statement about
  sequences. Note the honest limitation: Verus cannot verify the shipped
  `render(&str) -> String`, so this is a spec mirror, and the trust boundary is
  stated in the proof's module doc comment. It is the *supporting* argument;
  `LEM-REWRITE-2` and `LEM-EMIT-1` are what actually protect users.
- Artefact: `verus/string_continuation_rewrite.rs`, following
  `verus/clone_detector_candidate_pair.rs`.
- Evidence: `make verus`, which requires three edits to
  `scripts/run-verus.sh` — a new group arm in `proof_files_for_group`, an
  addition to the `all` arm, and a new case in the
  `all|decomposition|clone-detector)` dispatch. Before the proof body is
  written the lemma must fail with an open goal, not vacuously succeed.
- Non-vacuity: exhibit a concrete witness (`body = "abc"`, `R = [1..2]`,
  fragments `["a", "c"]`) inside the proof file as an `assert` Verus must
  discharge from the lemma. The proof must contain no `assume`. The `decreases`
  clause must be present and the base case must be `|R| == 0`. Negative control
  **NV-REWRITE-2**: weaken the disjointness precondition and confirm Verus
  rejects the proof.

**LEM-REWRITE-2 — the rewrite preserves the evaluated value.**

- Statement: unescaping the original body yields the same character sequence
  as unescaping each rewrite fragment and concatenating.
- Method: two independent layers. (a) A `proptest` differential against
  `rustc_lexer::unescape::unescape_str`. (b) The authoritative layer:
  `// run-rustfix` fixtures whose `.fixed` files carry
  `const _: () = assert!(bytes_eq(ORIGINAL, REWRITTEN));`. `SURP-014` shows
  `compiletest_rs` compiles the fixed code, so **rustc's own escaping
  implementation** adjudicates, with no shared lineage with our scanner.
- Rationale: layer (a) samples broadly with a same-family oracle; layer (b)
  is narrow but uses the real thing. Together they cover both "did we get the
  general case right" and "did we understand the rule at all".
- Domain: generated bodies containing Unicode above the basic multilingual
  plane, escaped quotes, escaped backslashes, `\u{...}` escapes, doubled
  braces, and one to five joins. Fixtures cover one case per scanner boundary.
- Artefact: `crates/whitaker_string_literals/src/rewrite/props.rs` and
  `crates/string_continuation_style/ui/fail_value_preserved.{rs,fixed,stderr}`.
- Non-vacuity: classify generated cases by join count and by whether any
  scalar above `U+FFFF` appears, and assert every class is hit with an explicit
  counter at the end of the run, not by eyeball. Negative control
  **NV-REWRITE-3**: make the rewriter split at a `LeadingLayoutTrim` as well as
  at joins, and require both layers to fail.

**LEM-APPLY-1 — the applicability gate is consulted and complete.**

- Statement: `ConcatRewrite::build` returns `Some` only when the original
  snippet lexes as exactly one cooked string token, the generated replacement
  lexes as exactly one `concat!` macro-call expression, every selected split is
  an interior join, and the context accepts a general expression. Re-lexing uses
  `rustc_lexer` (`SURP-011`).
- Method: `rstest` cases, one per failure condition, each failing exactly one
  conjunct with all others satisfied.
- Artefact: `crates/whitaker_string_literals/src/rewrite/tests.rs`.
- Non-vacuity: each condition must have a case that downgrades the result to
  `None`. Negative control **NV-APPLY-1**: hard-code `build` to return `Some`
  and require every case to fail. Note that the type shape of `DEC-003` makes
  this stronger than a field check: `PreferConcat(ConcatRewrite)` means, by
  construction, that a proven rewrite exists.

**LEM-FIX-1 — the rewrite is a fixed point.**

- Statement: applying the suggestion produces source on which the lint does
  not fire again.
- Method: free, from `SURP-014` — `compiletest_rs` fails the test if the
  recompiled fixed code "is still producing diagnostics". Every `fail_*`
  fixture therefore proves idempotence at no extra cost.
- Rationale: `cargo fix` re-runs the lint up to four rounds and reports an
  error blaming the user's code if it does not converge. Worth pinning the
  awkward shapes explicitly: a literal with both a leading layout trim and an
  interior join, and a literal with two adjacent continuations.
- Non-vacuity: **NV-FIX-1** — make the rewriter emit a fragment that itself
  contains an interior join, and require the recompile step to report residual
  diagnostics.

### Adapter obligations

These are the ones the first draft omitted, and they guard the twelve lines
that turn a byte offset into a write.

**LEM-SPAN-1 — body offsets map to source spans correctly.**

- Statement: `body_span(token_span, BodyOffset(o))` equals
  `token_span.from_inner(InnerSpan::new(o + prefix_len, ...))` where
  `prefix_len` is the literal's quote-prefix length, and the conversion is the
  only place that arithmetic occurs.
- Method: `BodyOffset` and `TokenOffset` newtypes make the shift a
  compiler-checked conversion rather than a remembered `+ 1`; in-process
  `rstest` cases in `crates/string_continuation_style/src/driver/tests.rs`
  drive the conversion directly; and the byte-exact `.stderr` caret positions
  pin it end to end.
- Rationale: this is the single place an off-by-one corrupts source. The
  `+ 1` convention is only sound because raw, byte, and C literals are excluded
  by construction (`prefix_len` is 2 for `b"…"` and `c"…"`), so the two type
  fixes reinforce each other.
- Non-vacuity: negative control **NV-REWRITE-1** — seed a deliberate
  off-by-one in the conversion and require both the unit cases and at least one
  `.stderr` caret to move.
- Note on coverage: `make coverage` instruments the adapter into the test
  binary but the adapter only executes inside a separate `rustc` subprocess, so
  without in-process tests these lines report as zero per cent and the
  changed-line gate blocks the pull request. Three crates already solve this
  with `src/driver*/tests.rs`; follow them.

**LEM-DEPTH-1 — wrapper depth is maintained across every containing node.**

- Statement: the `check_crate` analyser's depth is zero, at every emitting
  point, exactly when no enclosing abstract-syntax-tree node came from an
  expansion; the set of safe literal spans it records is therefore a subset of
  the literals that are genuinely unwrapped.
- Method: in-process `rstest` cases over synthetic visitor sequences exercising
  push/pop balance, plus one UI fixture per containing kind: a literal inside a
  `macro_rules!`-expanded `let` (the `shout!` shape in `SURP-018`), inside an
  expanded item, inside an expanded statement, inside a derive-generated impl,
  and inside a nested two-level expansion. All must be silent.
- Rationale: `SURP-012` makes this the load-bearing soundness gate, and it is
  the one part of the design the pure-domain verification cannot reach.
  `SURP-018` records why the analyser cannot simply reuse the lint's own
  enter/exit hooks: statements, locals, blocks, arms, and types have no `_post`
  hook, and the `shout!` shape's expanded ancestors are exactly those kinds.
- Non-vacuity: negative control **NV-DEPTH-1** — disable the analyser's
  recording and require `pass_literal_macro_capture.rs` to emit a diagnostic.
  This is the control that proves the whole class of `pass_*` fixtures is not
  vacuous.

**LEM-EMIT-1 — no suggestion is emitted without a run-time value check.**

- Statement: before attaching an applicability above `MaybeIncorrect`, the
  lint unescapes the recovered original snippet and the generated replacement's
  fragments with `rustc_lexer::unescape` and compares the resulting byte
  sequences. On mismatch it emits nothing.
- Method: in-process `rstest` cases feeding the emission path a deliberately
  corrupted rewrite and asserting silence.
- Rationale: this is the highest-value single item in the plan. It converts
  every span-arithmetic bug — including ones no test anticipated — from silent
  source corruption into a silent no-op. Cost is a few microseconds on a path
  that runs approximately never, because `DEC-015`'s cheap pre-filter has
  already eliminated almost every literal.
- Non-vacuity: negative control **NV-EMIT-1** — seed an off-by-one span and
  require the gate to suppress the diagnostic, with the `.stderr` showing
  nothing rather than showing a wrong suggestion.

### Silence fixtures need controls too

Roughly a dozen `pass_*` fixtures assert that the lint emits nothing. Against
an unimplemented `check_expr` every one of them passes, so as specified they
prove nothing. Each therefore gets a paired control: temporarily invert the one
gate it exercises — drop the `Captured` check for
`pass_implicit_format_capture`, accept `StrRaw` for `pass_raw_strings`, disable
the depth counter for `pass_literal_macro_capture`, and so on — and record that
the fixture then fails with a diagnostic. Run each control once, record the
transcript in §Artefacts and notes, and revert it.

### Deliberately not verified formally

Nothing in this plan's scope is a policy table over third-party macro grammars:
`DEC-002` removed the allowlist and `DEC-009` moved the facades to roadmap item
2.4.2. When 2.4.2 is planned it will need such a table, and it should record
there — as the first draft of this plan did — why the allowlist gets acceptance
fixtures rather than a proof: its correctness is a claim about third-party
crates' macro definitions, which change between their versions, so the safe
default of "an uncertain contract produces neither a diagnostic nor a
suggestion" carries the guarantee instead.

## Plan of work

### Stage A — understand and propose (no code changes)

Read RFC-0002 in full, then §Surprises & discoveries here. `DEC-009`,
`DEC-013`, and `DEC-014` are settled, so no decision blocks the work. Do not
write code until this plan is approved as a whole.

### Stage B — red tests and the behaviour specification

Write the feature file and the failing tests before any production code. The
specification driving `EP-M1` and `EP-M2`, at
`crates/whitaker_string_literals/tests/features/string_continuation.feature`:

```gherkin
Feature: Context-sensitive string continuation style

  Scenario: An ordinary source-line join prefers concat
    Given a cooked string expression with an interior continuation
    And the literal is in a general expression context
    When the continuation is classified
    Then the disposition is PreferConcat

  Scenario: An implicit format capture requires the direct literal
    Given a source-authored format string with an interior continuation
    And rustc classified one argument as Captured
    When the continuation is classified
    Then the disposition is RequireContinuation with reason ImplicitFormatCapture

  Scenario: A leading continuation expresses source layout
    Given a cooked string whose first token after the opening quote is a continuation
    When the continuation is classified
    Then the disposition is RequireContinuation with reason LeadingOrTrailingLayoutTrim

  Scenario: A byte string keeps its continuation
    Given a cooked byte string expression with an interior continuation
    When the continuation is classified
    Then the disposition is RequireContinuation with reason NonStringLiteralType

  Scenario: A raw string is not the lint's business
    Given a raw string expression containing a backslash before a newline
    When the continuation is classified
    Then the disposition is Ignore

  Scenario: Several joins produce one rewrite
    Given a cooked string expression with three interior continuations
    When the continuation is classified
    Then the disposition is PreferConcat
    And the rewrite has four fragments

  Scenario: A rewrite that would change the value is withheld
    Given a rewrite whose fragments do not unescape to the original value
    When the emission gate runs
    Then no suggestion is produced
```

Each stage ends with
`make check-fmt && make typecheck && make lint && make test`, run sequentially.
Do not proceed while any gate fails.

### Stage C — implementation with verification developed alongside

`EP-M0a` through `EP-M3`, in order. Each writes its Kani harness or Verus lemma
in the same commit as the code it constrains.

### Stage D — integration, tooling, documentation, and wider validation

`EP-M5`.

## Milestones and plateaus

### EP-M0a — Expansion-shape probe (prototyping, boxed at two hours)

- **Outcome.** A transcript answering the questions `DEC-002` and the axioms
  depend on. No repository change except this plan's living sections.
- **Method.** Three compiler flags, no code. On a scratch file outside the
  workspace containing `format!`, `println!`, `write!`, `assert!`, a
  `macro_rules!` capturing `$l:literal`, and a local `macro_rules! info`. Add
  `log::info!` and `tracing::info!` too: they are out of scope here, but the
  probe is the cheapest place to gather the evidence roadmap item 2.4.2 will
  need, and recording it now costs one extra line per flag:
  - `cargo rustc -- -Zunpretty=expanded` — does each form reach the abstract
    syntax tree as a `format_args!` node?
  - `cargo rustc -- -Zunpretty=expanded,hygiene` — what syntax context does the
    message literal carry, and does a `$l:literal`-captured literal differ
    observably from a directly written one? This is the direct probe for
    `SURP-012`.
  - `-Zmacro-backtrace` on a deliberately erroring literal — renders the
    expansion chain for free.
- **Acceptance evidence.** `EV-M0-transcript` in §Artefacts and notes, with one
  line per probe, plus a statement for each of `AXIOM-1` through `AXIOM-3` and
  `AXIOM-7` recording whether the observed behaviour matches.
- **Go/no-go.** If `SURP-012` reproduces — a `$l:literal`-captured literal
  presents with a root syntax context — `DEC-002`'s wrapper-depth gate is
  mandatory and `EP-M2` proceeds as written. If it does not reproduce, record
  that in §Surprises, simplify the gate accordingly, and note that RFC-0002
  §Ordinary string expressions step 1 needs no amendment after all.
- **Conformance check.** Does any observation falsify an axiom? If so, amend
  the RFC before `EP-M1`.
- **Recovery.** Delete the scratch file. It lives outside `crates/`
  specifically so the `crates/*` workspace glob does not sweep it into
  `make lint` and `make test` while the probe runs. Do not run
  `git checkout -- .`; that would discard the plan updates this milestone
  exists to produce.
- **Remaining gaps.** All implementation.
- **Compatibility decision.** None; nothing ships.

### EP-M1 — Pure domain crate

- **Outcome.** `crates/whitaker_string_literals/` exists as a plain library
  with no rustc compiler-internal dependency. It uses `rustc_lexer` for lexical
  validation and unescaping. The three pure modules — `continuation`,
  `classification`, `rewrite` — plus the `facts` value types are complete,
  documented with runnable doctests, and fully covered. Nothing consumes it yet.
- **Requirements discharged.** RFC-0002 §Continuation scanner (as corrected by
  `SURP-016`), §Rewrite construction. `INV-SCAN-1`, `INV-SCAN-2`, `INV-SCAN-3`,
  `INV-CLASS-1`, `LEM-REWRITE-1`, `LEM-REWRITE-2` layer (a), `LEM-APPLY-1`.
- **Acceptance evidence.** `EV-M1`:
  41 focused tests and 22 doctests pass; the Kani harness discharges at unwind
  bound 9; `make verus` discharges the proof suite including
  `verus/string_continuation_rewrite.rs`; every pure-layer negative control has
  been run and observed to fail for the stated reason. The full repository gate
  results are recorded in `EV-M1-FULL-GATES`.
- **Conformance check.** `cargo tree -e normal -p whitaker_string_literals`
  shows `rustc_lexer` as the sole direct runtime dependency and no
  compiler-internal rustc crate. Every module is under 400 lines, now
  gate-enforced via `WHITAKER_PACKAGES`. No `#[expect]` of a panic-class lint
  anywhere.
- **Recovery.** The crate is unconsumed; deleting the directory and reverting
  the workspace manifest and `WHITAKER_PACKAGES` returns the tree to its prior
  state.
- **Remaining gaps.** No abstract syntax tree is inspected; no diagnostic is
  emitted.
- **Compatibility decision.** None. New pre-1.0 crate, no consumers.

### EP-M2 — Plain cooked string literals

- **Outcome.** `crates/string_continuation_style/` exists as a `cdylib`
  adapter. `check_expr` handles `ExprKind::Lit` with a cooked
  `token::LitKind::Str` behind `DEC-015`'s cheap-first ordering and `DEC-002`'s
  wrapper-depth gate. A plain source-line join produces one warning with a
  note, a help, one secondary label per join, and a whole-literal `concat!()`
  suggestion whose applicability follows `DEC-013`. Byte strings, C strings,
  raw strings, layout trims, macro-captured literals, and generated source
  files produce silence. Diagnostics, including the suggestion descriptor, are
  localized in `en-GB`, `cy`, and `gd`.
- **Requirements discharged.** RFC-0002 §Ordinary string expressions,
  §Diagnostic, and the plain-literal rows of §Decision matrix. `LEM-SPAN-1`,
  `LEM-DEPTH-1`, `LEM-EMIT-1`, `LEM-FIX-1`, `LEM-REWRITE-2` layer (b).
- **Go/no-go before any suggestion ships.** Prove that `// run-rustfix` works
  end to end through `dylint_testing` on the first fixture. If it does not,
  that is a hard blocker on any applicability above `MaybeIncorrect`, not a
  footnote: escalate rather than shipping an unverified fixer.
- **Acceptance evidence.** `EV-M2`: fixtures `fail_plain_join`,
  `fail_multiple_joins`, `fail_join_across_blank_lines`, `fail_value_preserved`,
  `fail_trim_and_join`, `fail_adjacent_joins`, `pass_leading_layout_trim`,
  `pass_trailing_layout_trim`, `pass_byte_and_c_strings`, `pass_raw_strings`,
  `pass_real_newline`, `pass_literal_in_pattern`, `pass_literal_macro_capture`,
  `pass_expanded_item`, `pass_expanded_statement`, `pass_derive_generated_impl`,
  `pass_nested_expansion`, and `pass_generated_source_file` all pass, each
  `fail_*` with a `.fixed` file under `// run-rustfix`; `ui-cy`, `ui-gd`, and
  `ui-fallback` locale smokes pass; every silence fixture's paired control has
  been run and observed to fail. The UI runner explicitly configures
  `applicability = "machine"` for the rustfix proof; separate unit coverage
  keeps the shipped default at `MaybeIncorrect`. `EV-M2-cost`:
  `time cargo dylint --lib string_continuation_style` over one medium crate,
  before and after.
- **Conformance check.** Applying `fail_plain_join`'s suggestion produces
  source that compiles and evaluates identically — now verified by the harness
  rather than by hand. No lint fires on any pattern, attribute, or meta-item
  literal.
- **Recovery.** Revert `check_expr` to a no-op; the crate returns to a
  coherent silent state.
- **Remaining gaps.** Format strings are not inspected.
- **Compatibility decision.** None.

### EP-M3 — Source-authored format strings from compiler built-ins

- **Outcome.** `check_expr` also handles `ExprKind::FormatArgs`. Format strings
  from the built-in set in `DEC-002` are diagnosed when the format string is a
  source literal, contains no `FormatArgumentKind::Captured` argument, the
  expansion chain's outermost frame is in the set, and the crate shadows none
  of those names.
- **Amended condition: wrapper depth is not applied to the format path.**
  Measured on a direct `println!("alpha \<newline> beta{}", value)`, the depth
  the visitor observes is **five**, not zero. The `println!` facade chain —
  `println` → `print_to` → `format_args_nl` → the builtin — is composed
  entirely of expansions, and the builtin def-site-marks the expression it
  builds (`expand_format_args_impl` calls `ecx.with_def_site_ctxt(sp)` before
  `MacEager::expr`). Wrapper depth zero is therefore unsatisfiable for *any*
  format string, and applying it silently suppressed every format string in
  every crate.

  The condition it stood for — "nothing stands between the literal and the
  compiler" — is proved instead by the expansion chain of the enclosing
  expression. `outermost_macro_name` walks `Span::source_callee()` to the
  outermost non-root frame; a `println!` call reports `println` (verified). If
  that frame is one of the RFC's 18 format macros, then every frame between the
  user's invocation and the builtin is one of them, so no user macro-by-example
  sits in between. This is strictly stronger than depth zero for the format
  path, and it additionally closes the `$literal` hole the depth gate was
  introduced for: a wrapper macro forwarding its tokens to `println!` still
  leaves the literal token's own chain at root, but the builtin's def-site span
  walks out through `println`'s frame to the wrapper's, so the outermost frame
  is the wrapper and the name test fails closed.
- **Requirements discharged.** RFC-0002 §Format strings, §Why the motivating
  example passes, and the format-string rows of §Decision matrix.
- **Acceptance evidence.** `EV-M3`: `fail_positional_arguments`,
  `fail_explicit_format_arguments`, `fail_println_join`, `fail_write_join`,
  `fail_assert_message_join`, `pass_implicit_format_capture` (the exact
  pull-request-296 example, which must remain clean),
  `pass_implicit_width_capture`, `pass_implicit_precision_capture`,
  `pass_generated_format_string`, `pass_shadowed_println` (a crate defining its
  own `println!`, which must disable the lint entirely) all pass. The RFC's
  "must fail with a machine-applicable rewrite" example produces exactly the
  RFC's expected replacement, pinned by an `insta` snapshot of the *pure*
  generated `concat!` text — a second, independently blessable artefact, so
  that drift requires two files to be blessed in agreement.
- **Conformance check.** The capture predicate is
  `any(|a| matches!(a.kind, Captured(_)))` over `arguments.all_args()`,
  catching captured width and precision. `log::info!` and `tracing::info!`
  fixtures, if present, are silent.- **Recovery.** Remove the `FormatArgs` arm;
  `EP-M2` behaviour is intact.
- **Remaining gaps.** Integration.
- **Compatibility decision.** None.

### EP-M5 — Suite, installer, tooling, and documentation integration

- **Outcome.** `whitaker_suite` registers the early pass alongside its combined
  late pass. `cargo dylint list` shows the lint in both libraries. Proofs run
  in continuous integration. Documentation is complete and the roadmap item is
  ticked.
- **Requirements discharged.** RFC-0002 §Suite integration; AGENTS
  §Documentation maintenance; ROADMAP-2.4.1; `DEC-011`, `DEC-012`.
- **Acceptance evidence.** `EV-M5`: `suite/tests/registration.rs` passes,
  including a new `then_early_pass_registered` step that asserts *which* pass
  is registered, not merely how many — a count would also pass if the wrong
  pass were registered, and unlike a late pass omitted from
  `late_lint_methods!`, an omitted `register_early_pass` line is not a compile
  error. `make publish-check` succeeds. `make markdownlint` and `make nixie`
  pass. `cargo nextest show-config test-groups --profile ci` shows the new
  crate's UI test in `serial-dylint-ui`. The new `proofs` job passes.
- **Conformance check.** Both `LINT_CRATES` lists agree. `SUITE_LINTS` and
  `SUITE_LINT_DECLS` are index-aligned. Every discovery is reconciled with
  RFC-0002. `bumpy_road_function`'s fixtures are unchanged after the `DEC-012`
  migration.
- **Recovery.** Revert the suite and installer edits; the standalone lint crate
  remains usable.
- **Remaining gaps.** None. Plan closes.
- **Compatibility decision.** None. Whitaker is at `0.2.7` and the suite's lint
  list is not an external commitment.

## Concrete steps

All commands run from the repository root on branch
`2-4-1-string-continuation-style-post-expansion-early-lint.md`.

Log every gate run so truncated output can be reviewed:

```bash
make test 2>&1 | tee "/tmp/test-whitaker-$(git branch --show-current).out"
```

### Step 0 — baseline measurement

Before any change:

```bash
time make test 2>&1 | tee "/tmp/baseline-whitaker-$(git branch --show-current).out"
```

Record the wall-clock as `EV-BASELINE` in §Artefacts and notes. The
`Tolerances` wall-clock trigger is relative to this number.

### Step 1 — workspace changes

Edit `Cargo.toml`:

- `[workspace.dependencies]`: add `googletest`, `pretty_assertions`, and
  `serial_test = "4.0.1"` (matching the four existing per-crate pins exactly —
  do not write `"3"`, which would silently downgrade them). Record the resolved
  `googletest` version here once `cargo add --dry-run` reports it.
- Add `[profile.release] overflow-checks = true`.
- Migrate all **four** crates pinning `serial_test` locally —
  `conditional_max_n_branches`, `function_attrs_follow_docs`,
  `module_must_have_inner_docs`, `no_std_fs_operations` — to
  `serial_test = { workspace = true }`.

Edit `Makefile`: add `whitaker_string_literals` to `WHITAKER_PACKAGES` so the
suite lints the new pure crate and the 400-line ceiling is gate-enforced there.

> **Amended 2026-10-18, at execution.** The `Makefile` edit moves to Step 2,
> committed together with the crate it names. `WHITAKER_PACKAGES` feeds
> `cargo -p ...` selection, and a name that matches no package is a hard
> `error: package ID specification ... did not match any packages` — not a
> warning. Committing it in Step 1 would leave a tree in which `make lint`
> fails until Step 2 lands, which breaks the "commit after each change, and gate
> each commit" rule in `CLAUDE.md`. Step 1 therefore contains only the
> `Cargo.toml` changes, which `cargo metadata` resolves on their own.

Expected:

```plaintext
$ cargo metadata --format-version 1 >/dev/null && echo ok
ok
```

Commit: `Add test-assertion dependencies and enable release overflow checks`.

### Step 2 — scaffold both crates

`crates/whitaker_string_literals/` (plain library, copy
`crates/whitaker_clones_core/Cargo.toml`'s shape):

```plaintext
crates/whitaker_string_literals/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── facts.rs
│   ├── continuation/{mod.rs,kani.rs,props.rs,tests.rs}
│   ├── classification/{mod.rs,tests.rs}
│   └── rewrite/{mod.rs,props.rs,tests.rs}
└── tests/
    ├── features/string_continuation.feature
    └── string_continuation_behaviour.rs
```

`crates/string_continuation_style/` (cdylib adapter, copy
`crates/no_unwrap_or_else_panic/Cargo.toml`'s shape):

```plaintext
crates/string_continuation_style/
├── Cargo.toml
├── src/
│   ├── lib.rs
│   ├── diagnostics.rs
│   ├── driver/{mod.rs,depth.rs,facts.rs,literal.rs,span.rs,tests.rs}
│   ├── lib_ui_tests.rs
│   └── tests/{mod.rs,ui.rs}
├── ui/    ui-cy/    ui-gd/    ui-fallback/
```

`src/driver/tests.rs` is not optional: without in-process driver tests the
adapter reports zero per cent under `make coverage`, which runs on every pull
request against changed lines. Three crates already solve this the same way.

Verify:

```plaintext
$ cargo check -p whitaker_string_literals
    Finished `dev` profile
$ cargo check -p string_continuation_style --features dylint-driver
    Finished `dev` profile
```

Commit: `Scaffold the string-literal domain and lint crates`.

### Step 3 — EP-M1, red first

Write `crates/whitaker_string_literals/src/continuation/tests.rs` with the
`INV-SCAN-1` boundary cases before writing the scanner. Confirm the red:

```plaintext
$ cargo nextest run -p whitaker_string_literals continuation::
error[E0433]: failed to resolve: use of undeclared crate or module `continuation`
```

Then implement, and confirm green. Repeat for `classification` and `rewrite`.

Add the Kani harness and the Verus proof in the same commits as the code they
constrain, together with their runner edits:

- `scripts/run-kani.sh`: a new `run_string_literal_harnesses()` with an
  explicit harness-name list and
  `--manifest-path "${REPO_ROOT}/crates/whitaker_string_literals/Cargo.toml"`,
  a new `string-literals)` case arm, **and** a call in the no-argument path at
  lines 83-87 so `make kani` picks it up. Note the existing catch-all `*)` arm
  falls through to `run_decomposition_harnesses`, which would `cd common` and
  silently match nothing — an unknown group does not error.
- `Makefile`: a `kani-string-literals` target beside `kani-clone-detector`,
  and a `verus-string-literals` target beside `verus-clone-detector`.
- `scripts/run-verus.sh`: three edits — the new group arm in
  `proof_files_for_group`, the addition to the `all` arm, and the new case in
  the `all|decomposition|clone-detector)` dispatch.

Run each pure negative control once, record the observed failure in §Artefacts
and notes, then revert it.

### Step 4 — EP-M2 and EP-M3 fixtures

For each `fail_*` fixture: write the `.rs` file, add `// run-rustfix` as the
first line, write the `.fixed` file by hand with a `const _: () = assert!(...)`
value assertion, run the UI test, and create the `.stderr` from the observed
output.

**Blessing is manual.** `dylint_testing` gives `compiletest_rs` a default
config with `bless: false` and exposes no override; `TRYBUILD=overwrite` does
nothing. The report prints a line of the form `Actual stderr saved to PATH`;
copy that file over your `.stderr`. Read it first. A blessed-but-wrong
expectation is worse than a failing test, and the toolchain-bump scenario is
exactly where that discipline fails under time pressure — which is why `EP-M3`'s
`insta` snapshot exists as a second, independently blessable artefact.

```bash
cargo nextest run -p string_continuation_style --all-features ui 2>&1 \
  | tee "/tmp/ui-whitaker-$(git branch --show-current).out"
```

For each `pass_*` fixture, run its paired gate-inversion control once, record
the failure, and revert.

### Step 5 — integration

Edit, in this order:

1. `suite/Cargo.toml` — add `dep:string_continuation_style` to the
   `dylint-driver` feature and the path dependency with
   `features = ["dylint-driver", "constituent"]`.
2. `suite/src/lints.rs` — append to `SUITE_LINTS` and `SUITE_LINT_DECLS` at the
   same index; extend the doctest's expected name list. Give `LintDescriptor` a
   `pass: PassKind { Early, Late }` field so the early-pass assertion in step 4
   below derives from the same source rather than from a literal.
3. `suite/src/driver.rs` — insert `store.register_early_pass(...)` into
   `register_suite_lints`, between `register_lints` and `register_late_pass`.
   Update the doctest's `get_lints().len()` from 9 to 10.
4. `suite/tests/features/suite_registration.feature` and
   `suite/tests/registration.rs` — add a scenario and a
   `then_early_pass_registered` step asserting which pass is registered.
5. `installer/src/resolution.rs` — add `"string_continuation_style"` to
   `LINT_CRATES`.
6. `Makefile` — add `string_continuation_style` to the `LINT_CRATES` variable.
7. `.config/nextest.toml` — confirm the new crate's UI test matches the
   `serial-dylint-ui` filter and add a crate-specific `slow-timeout` override.
   Record `cargo nextest show-config test-groups --profile ci` as evidence.
   **Discharged as `DEC-019`: membership confirmed, the crate-specific override
   refused.** Two of this item's premises were wrong. The UI tests do not live
   in a `tests/ui.rs` integration target; this crate reaches them through
   `src/lib.rs`'s `#[path = "../tests/support/tests.rs"]`, which declares
   `#[path = "ui.rs"] mod ui;`, so the four entries are
   `tests::ui::{ui, ui_cy, ui_gd, ui_fallback}` in the **lib** target and the
   existing `test(tests::ui::)` clause in the broad override matches all of
   them. And a second, crate-specific `slow-timeout` override could not take
   effect even if it were added: nextest applies the **first** override that
   matches, per setting, so anything positioned after the broad entry is inert
   for `slow-timeout`, while positioning it before that entry breaks
   `tests/nextest_ui_filter.rs` (which reads the first `serial-dylint-ui`-
   grouped override and requires `retries.count >= 1` on it) and
   `nextest_profile_test.py` (which requires exactly one override per exact
   filter string per profile).
8. `.github/workflows/ci.yml` — add the `proofs` job of `DEC-011`.
   **Delivered instead as `.github/workflows/proofs.yml`, as `DEC-020`.** A job
   could not be added to `ci.yml`: `ci_telemetry_test.py` holds that file's job
   set to the three suite lanes and requires the shared start/report telemetry
   pair as the second step of every job, which a hosted proof lane has no
   endpoint for; `lane_deduplication_contract_test.py` reads every job in the
   tree for a second execution of the Rust suite; and `DEC-011` asks for a
   path-filtered trigger, which `ci.yml`'s unconditional triggers cannot
   express. The separate workflow carries the same two commands (`make kani`,
   `make verus`) with the trigger `DEC-011` names.
9. `common/src/i18n/helpers.rs` and `common/src/i18n/diagnostics.rs` — add
   `safe_resolve_label` and `normalize_fluent_output` per `DEC-012`; migrate
   `bumpy_road_function`.
10. `common/tests/i18n_quality/suite.rs` — generalize
    `localized_help_attributes_are_complete`, which today checks only `.help`,
    to assert that every attribute present on an en-GB message is present and
    non-empty in every secondary locale. Without this, a missing `.label`
    translation renders English, gets blessed into a `ui-cy` golden, and the
    fixture then enforces the bug. This retroactively protects
    `bumpy_road_function` too.
11. `common/locales/{en-GB,cy,gd}/string_continuation_style.ftl` — the message,
    `.note`, `.help`, `.label`, and `.suggestion`. The `.label` takes no
    arguments. Put a one-line comment at the head of each file naming the
    dependent fixture directories.
12. `README.md` — the lint table row and the "ships nine standard lints" count.
13. `docs/users-guide.md` — a `### string_continuation_style` subsection
    covering what fires, what does not, the `DEC-013` configuration table, and
    `RUST_LOG=string_continuation_style=debug` for asking the lint why.
14. `docs/developers-guide.md` — a section on writing early passes here
    (`EarlyContext` has no `TyCtxt`; the `is_source_literal` guarantee; the
    wrapper-depth pattern and why `is_root()` is insufficient; locale
    serialization), **and** an addition to the toolchain-bump runbook naming
    this crate: which `rustc_ast` items are load-bearing
    (`FormatArgs::{span, is_source_literal, uncooked_fmt_str}`,
    `FormatArgumentKind::Captured`), that the `EP-M0a` probe must be re-run and
    `EV-M0-transcript` re-recorded on every bump, and that a change in
    `is_source_literal` semantics silently converts firing cases into silence —
    the failure direction no test catches.
15. `docs/whitaker-dylint-suite-design.md` — an addendum on early-pass
    registration.
16. `docs/adrs/adr-0019-early-lint-pass-position-proof.md` — a new Architectural
    Decision Record for `DEC-002`, written in the Y-Statement form of the
    existing ADRs. *Number corrected from the draft's `adr-005`: ADRs 001–009
    all exist, and 005 is the shared CV-005 contract library.* This is the
    repository's first `EarlyLintPass`, the decision weighs four architectures,
    it is hard to reverse because every later early pass inherits it, and
    `AGENTS.md` requires an ADR for substantive decisions. Reference it from
    `docs/whitaker-dylint-suite-design.md`.
17. `docs/contents.md` — index the new ADR; it lists all four existing ones.
18. `docs/repository-layout.md` — note the new pure-domain crate.
19. `docs/rfcs/rfc-0002-string-continuation-style.md` — move status from
    *Proposed* to *Accepted*, and add the approval date to §Revision history.
    The substantive revision landed on 2026-08-21, before implementation; only
    the status transition is outstanding. Re-read it first and confirm nothing
    discovered during implementation has made it stale.
20. `docs/roadmap.md` — tick item 2.4.1. Items 2.4.2 and 2.4.3 already exist
    and stay open.

Then:

```plaintext
$ make publish-check 2>&1 | tee "/tmp/publish-check-whitaker-$(git branch --show-current).out"
...
$ cargo dylint list | grep string_continuation_style
string_continuation_style
```

## Validation and acceptance

Run all four gates after every milestone, sequentially — the build cache makes
sequential runs faster overall:

```bash
make check-fmt 2>&1 | tee "/tmp/check-fmt-whitaker-$(git branch --show-current).out"
make typecheck 2>&1 | tee "/tmp/typecheck-whitaker-$(git branch --show-current).out"
make lint      2>&1 | tee "/tmp/lint-whitaker-$(git branch --show-current).out"
make test      2>&1 | tee "/tmp/test-whitaker-$(git branch --show-current).out"
```

Delegate full gate runs to the `scrutineer` subagent. When it reports a
failure, read the cited log rather than re-running the gate.

Red-Green-Refactor evidence per domain module:

- **Red.** `cargo nextest run -p whitaker_string_literals <module>::` fails
  with an unresolved-item or assertion error naming the missing behaviour.
- **Green.** The same command passes after the minimal implementation.
- **Refactor.** The same command, then the four gates, all pass after cleanup.

Behaviour-driven evidence:

- **Red.** `cargo nextest run -p whitaker_string_literals behaviour` fails
  because the step definitions are unimplemented.
- **Green.** The same command passes; each scenario maps to one `#[scenario]`.

Verification evidence:

- `scripts/run-kani.sh string-literals` reports `VERIFICATION:- SUCCESSFUL`,
  with the explored bound recorded and the excluded alphabet stated.
- `make verus` reports `verification results:: N verified, 0 errors` for
  `verus/string_continuation_rewrite.rs`.
- Every `NV-*` control has been run and its failure transcript recorded.

Quality criteria — what "done" means:

- **Tests.** `make test` passes with the whole workspace green.
- **Verification.** All pure and adapter obligations discharged by their named
  artefacts, with non-vacuity controls observed.
- **Fixer.** Every `fail_*` fixture applies, recompiles, and produces no
  residual diagnostics under `// run-rustfix`.
- **Lint and typecheck.** `make check-fmt`, `make typecheck`, `make lint` exit
  zero. Whitaker lints the new pure crate clean, `module_max_lines` included.
- **Documentation.** `make markdownlint` and `make nixie` pass.
- **Performance.** `EV-M2-cost` recorded; `make test` within the `Tolerances`
  growth budget relative to `EV-BASELINE`.
- **Security.** None applicable.

Quality method: `scrutineer` runs the gates; request a CodeRabbit review
through it before marking the plan complete, and action every finding.

## Idempotence and recovery

Every step is re-runnable. UI-fixture blessing overwrites `.stderr` files in
place, so review the diff before committing; `git checkout -- crates/…/ui/`
restores the committed expectations.

Commit after each milestone and after each numbered edit in Step 5, so that
`git bisect` and time-travel review both work. Nothing writes outside the
repository except disposable log files under `/tmp`.

Each milestone's Recovery entry names the single revert that returns the tree
to the previous plateau.

## Artefacts and notes

Required entries:

- `EV-BASELINE` — `make test` wall-clock before Step 1.
- `EV-M0-transcript` — the `EP-M0a` probe output, with a per-axiom statement.
- `EV-REBASE-VALIDATION` — rebase, exact-candidate gates, and lease-push
  evidence.
- `EV-STEP2-SCAFFOLD` — crate compile checks and exact-candidate gates for the
  scaffold commit.
- `EV-M1` — scanner, classification, and rewrite tests and proof results.
- The observed failure of each `NV-*` control, including one per silence
  fixture.
- `EV-M2-cost` — `cargo dylint` timing over one medium crate, before and after.
- The `insta` snapshot of the RFC's motivating-example rewrite.
- `cargo nextest show-config test-groups --profile ci` output.
- The `make publish-check` tail showing the lint in `cargo dylint list`.

### `EV-REBASE-VALIDATION` (2026-10-26)

The PR targets `harden-lint-config` at
`afb1e4ac1387aff8e51fa7bbeb62d94f0f6c8970`. The local branch already had that
commit as its base, so the `zdiff3` rebase completed without replaying or
conflicting changes. `git range-diff` matched all ten commits, and the semantic
diff and whitespace checks passed.

The initial post-rebase `make test` run completed 1,630 tests and failed one
nested build because `cc` could not start (`EAGAIN`). Read-only diagnosis found
the Lody service at 16,138 of 16,384 tasks. After task headroom recovered, one
full rerun passed: 1,652 nextest tests passed, five were skipped, and workspace
doctests passed. `make check-fmt`, `make typecheck`, `make lint`,
`make markdownlint`, and `make nixie` also passed. Logs are under `/tmp` with
the `whitaker-2-4-1-string-continuation-style-post-expansion-early-lint.md`
prefix; the passing test rerun is
`test2-whitaker-2-4-1-string-continuation-
style-post-expansion-early-lint.md.out`.

The exact-lease push updated PR #355 from
`7ee807d9a68629ee88b614223d39d05f30d8a0c5` to
`cb5d94e3bb0265f14f44fcb193d7455acfe245bd`. The remote-tracking ref and PR head
were read back at the pushed commit.

`cargo metadata --format-version 1` resolved `googletest` to `0.14.3` and
`pretty_assertions` to `1.4.1`.

### `EV-STEP2-SCAFFOLD` (2026-10-26)

Commit `ea36d5e9a503cdb1e7fe8b0b60d9fc96c1f56376` adds the planned two-crate
skeleton, the `WHITAKER_PACKAGES` entry, and the Cargo lockfile changes. The
focused checks passed: `cargo check -p whitaker_string_literals` (1 s) and
`cargo check -p string_continuation_style --features dylint-driver` (25 s).

The complete sequential gate run then passed: `make check-fmt` (7 s),
`make test` (2,095 s; 1,652 nextest tests passed, 5 skipped, doctests passed),
`make typecheck` (578 s), `make lint` (888 s; rustdoc, Clippy, and Whitaker /
Dylint), `make markdownlint` (18 s), and `make nixie` (1 s). Logs are under
`/tmp` with the
`79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-
continuation-style-post-expansion-early-lint.md-3.out`
prefix; focused check logs use `-3.out`, and Make gate logs use `-2.out`.

Two initial adapter checks stopped before the full gate sequence. The first
reported that the no-op `EarlyLintPass` lacked its `LintPass` supertrait; the
second reported `missing_docs` on the generated accessor. The final scaffold
uses `rustc_session::impl_lint_pass!` within a small module that carries a
single `missing_docs` expectation, following the existing lint crates' macro
isolation pattern.

### `EV-M1` (2026-10-26)

The restored candidate passes `cargo nextest run -p whitaker_string_literals`
(41/41) and `cargo test -p whitaker_string_literals --doc` (22/22).
`make kani-string-literals` verifies the bounded scanner harness at unwind
bound 9: 632 checks, zero failures, 25 unreachable checks, in 304.3 seconds.
`make verus` passes all proof groups, including seven verified obligations and
zero errors for the new rewrite proof. `rustc_lexer` is the sole direct runtime
dependency; all Rust source and proof files are below 400 lines (the largest is
`rewrite/mod.rs` at 337).

The pure-layer negative controls were observed as follows:

- **NV-SCAN-1:** the unrestricted parity mutation did not finish within 15
  minutes and was cancelled. With the same harness constrained to four bytes:
  `a`, two backslashes, and LF, the defective scanner made Kani fail the
  independent continuation-count assertion (1 of 633 checks failed, 160.7
  seconds).
- **NV-SCAN-2:** setting the skipped range equal to the escape range failed
  `escape_range.end <= skipped_whitespace_range.start` on `alpha`, backslash,
  LF, space, `alpha`.
- **NV-SCAN-3:** omitting consumed whitespace made the evaluated-value
  property fail: the original produced `alphaalpha`, while the rewrite produced
  `alpha alpha`.
- **NV-CLASS-1:** swapping the empty-content tie precedence failed case 3,
  which expected `LeadingLayoutTrim` and received `TrailingLayoutTrim`.
- **NV-REWRITE-2:** weakening the sorted/disjoint recursive precondition made
  Verus reject the proof at the assertion that the earlier ranges fit inside
  the shortened prefix.
- **NV-REWRITE-3:** making the pure classifier and rewriter split at leading
  layout trim failed the assertion that the leading continuation remains in the
  first fragment. The compiler-fixture layer of this control belongs to EP-M2
  and has not been run.
- **NV-APPLY-1:** hard-coding `ConcatRewrite::build` to return `Some` made all
  eight build-dependent test cases fail. The five independent `concat!`-grammar
  cases passed because they do not call `build`.

The controls were temporary mutations and have been reverted. The unrestricted
NV-SCAN-1 timeout is retained above so the successful targeted counterexample
is not mistaken for a completed unrestricted run. Logs are under
`/tmp/pr355-nv-*-20261026.out` and `/tmp/pr355-m1-*-final-20261026.out`.

### `EV-M1-FULL-GATES` (2026-10-26)

The first full lint run identified three Dylint findings in `scan_into`,
`ConcatRewrite::build`, and `is_concat_macro_expression`. Private helpers now
separate backslash-run scanning, build guards, macro-head recognition, and
macro-argument validation. No lint suppressions were added. The updated
candidate passed the six requested repository gates in order:

- `make check-fmt`: passed; log
  `/tmp/check-fmt-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-4.out`.
- `make test`: passed, 1,693 passed and 5 skipped; doctests passed, including
  22/22 for `whitaker_string_literals`; log
  `/tmp/test-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-5.out`.
- `make typecheck`: passed; log
  `/tmp/typecheck-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-5.out`.
- `make lint`: passed, including rustdoc, Clippy, and Whitaker; log
  `/tmp/lint-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-4.out`.
- `make markdownlint`: passed with no errors; log
  `/tmp/markdownlint-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-4.out`.
- `make nixie`: passed; log
  `/tmp/nixie-79835686-da6f-44b3-8bc2-5c7544bdeec4-2-4-1-string-continuation-style-post-expansion-early-lint.md-4.out`.

### `EV-M0-transcript` (2026-10-18)

Probe crate: `/tmp/string-cont-probe`, outside the workspace so `crates/*` does
not sweep it into a gate. Toolchain
`nightly-2026-05-28-x86_64-unknown-linux-gnu` (rustc 1.98.0-nightly
`57d06900f 2026-05-27`), built with Cargo's configured admission wrapper and no
override.

Probe source (abridged to the cases that decided anything):

```rust
macro_rules! capture_literal { ($l:literal) => { $l }; }
macro_rules! forward_literal_to_println { ($l:literal) => { println!($l) }; }
macro_rules! forward_literal_to_format { ($l:literal) => { format!($l) }; }
macro_rules! local_info { ($($t:tt)*) => { format!($($t)*) }; }
macro_rules! take_ident { ($i:ident) => { fn $i() {} }; }
macro_rules! body_ident { () => { fn body_fn() {} }; }
take_ident!(rootfn);
body_ident!();
fn main() {
    let _direct = format!("direct format \
                           join");
    println!("direct println \
              join");
    let mut buf = String::new();
    let _ = write!(buf, "direct write \
                         join");
    assert!(true, "direct assert \
                   join");
    let _captured = capture_literal!("captured literal \
                                      join");
    forward_literal_to_println!("forwarded println \
                                 join");
    let _forwarded = forward_literal_to_format!("forwarded format \
                                                 join");
    let _local = local_info!("local macro \
                              join");
    log::info!("log \
                join");
    tracing::info!("tracing \
                    join");
}
```

One line per probe:

- `cargo rustc -- -Zunpretty=expanded` — **all five built-ins and both
  forwarding forms reach the AST as `format_args!` carrying the joined
  literal**: `format_args!("direct format join")`,
  `format_args!("direct println join\n")`, `format_args!("direct write join")`,
  `format_args!("direct assert join")`,
  `format_args!("forwarded println join\n")`,
  `format_args!("forwarded format join")`, and
  `format_args!("local macro join")`. The `$l:literal` capture used *plainly*
  (`let _captured = $l;`) stays `ExprKind::Lit` with the continuation intact.
  `log::info!` and `tracing::info!` also surface `format_args!("log join")` and
  `format_args!("tracing join")`, forwarded through
  `$crate::__private_api::format_args` and
  `$crate::__macro_support::format_args` respectively — relevant to roadmap
  item 2.4.2, not this plan.
- `cargo rustc -- -Zunpretty=expanded,hygiene` — **string literals are not
  annotated**, so the literal's own context is not directly observable
  (`SURP-017`). The captured-identifier control is: `fn rootfn /* 2842#0 */`
  against `fn body_fn /* 2841#5 */`. A call-site metavariable arrives at the
  root context; a macro-body token is marked. The same `format!`-with-capture
  probe expands a `$l:literal` format string to an *argument*:
  `format_args!("{0}", "captured {} join")` — so `EP-M3`'s path cannot be
  reached through a captured literal at all.
- `-Zmacro-backtrace` on deliberately malformed literals — renders
  `in this expansion of body_written!` for a literal written in a macro body,
  and no expansion chain for a captured metavariable (its diagnostic is
  reported at the call site). This matches the reading `DEC-002` relies on.

Per-axiom statements:

- **AXIOM-1 — matches.** `is_source_literal` is true only for direct
  literals: every built-in that received a source-written literal produced
  `format_args!` with the literal as its format string, while a
  `$l:literal`-captured literal used as a format string produced an ordinary
  format *argument* instead.
- **AXIOM-2 — matches.** The `format_args!` node printed by
  `-Zunpretty=expanded` carries the recovered, joined literal, so `fmt_span` is
  that literal token's span. Byte-offset behaviour will be exercised
  boundary-wise by `LEM-SPAN-1` and the `.stderr` carets.
- **AXIOM-3 — matches.** `format_args!("direct println join\n")` shows the
  cooked symbol has the appended newline while the literal body the scanner
  would read does not (`SURP-003`).
- **AXIOM-7 — matches.** Post-expansion output contains `format_args!` nodes
  for every built-in and the pass runs over the expanded AST; the
  once-per-crate claim remains a cost property, not a correctness one
  (`SURP-015`).

**Go/no-go:** `SURP-012` reproduces in the form that matters. A call-site
metavariable keeps the root context (`rootfn#0`), and the only observable mark
is on the container (`body_fn#5`). `DEC-002`'s wrapper-depth gate is mandatory
and `EP-M2` proceeds as written. No observation falsifies an axiom, so RFC 0002
needs no further amendment for this milestone.

### `EV-M0-transcript` re-recorded (2026-12-11, `nightly-2026-11-26`)

The toolchain bump runbook re-runs the probe on every move of the pin. The
probe crate is the one above, with an added `captured_into_format` macro, built
with `cargo rustc -- -Zunpretty=expanded` under `nightly-2026-11-26` (rustc
1.102.0-nightly `6c709eb42 2026-11-25`), outside the workspace.

- Every built-in and both forwarding forms still reach the AST as
  `format_args!` carrying the joined literal:
  `format_args!("direct format join")`, `format_args!("direct println join\n")`,
  `format_args!("direct write join")`, `format_args!("direct assert join")`,
  `format_args!("forwarded println join\n")`,
  `format_args!("forwarded format join")` and
  `format_args!("local macro join")`. `log::info!` and `tracing::info!` still
  surface `format_args!("log join")` and `format_args!("tracing join")`.
- The `$l:literal` capture used plainly (`let _captured = $l;`) stays an
  ordinary literal with the continuation intact.
- A `$l:literal` captured into `format!("{}", $l)` expands to
  `format_args!("{0}", "captured {} join \ ...")`: the literal is an argument,
  not the format string, as before.
- `-Zunpretty=expanded,hygiene`: `fn rootfn /* 3351#0 */` against
  `fn body_fn /* 3350#5 */`. A call-site metavariable arrives at the root
  context and a macro-body token is marked, as before.

AXIOM-1, AXIOM-2, AXIOM-3 and AXIOM-7 still match, so `is_source_literal` has
not changed meaning on this nightly, and `DEC-002`'s wrapper-depth gate remains
mandatory.

### `EV-BASELINE`

Measured 2026-10-18 on the pre-change tree (`HEAD` = `7ee807d9`), via
`make test 2>&1 | tee /tmp/baseline-whitaker-<branch>.md.out`.

**The run did not complete.** It was stopped at the harness's two-hour cap
having passed 1636 of 1652 tests with zero failures. The sixteen outstanding
tests were all in the `serial-dylint-ui` group (`no_std_fs_operations` and three
`module_must_have_inner_docs` locale cases among them), each waiting on a
compile slot in a pool saturated by three other agents' workspaces. Their
cumulative wall-clock time is therefore *not* in the figure below; the true
uncontended baseline is larger.

Observed figures:

- Wall-clock at termination: `1h53m` of test execution.
- Sum of per-test durations for the 1635 reported `PASS` lines: **307.7 min**.
  This overstates elapsed time (tests overlap); it measures total serialized
  cost, which is the quantity that matters for the `serial-dylint-ui` group.
- Longest five tests, all UI harnesses: 2910.6 s, 2441.8 s, 1696.0 s, 1695.9 s,
  1695.9 s. Every one is dominated by admission queueing, not execution.

Consequence for the `Tolerances` wall-clock trigger: the trigger compares
against a number that is an artefact of host contention rather than of this
repository. A post-change `make test` run under a saturated pool will exceed
this figure by an amount that says nothing about the new crate.

Decision recorded: treat the trigger as **advisory only** for this plan, and
evaluate it against (a) the count of tests, (b) the sum of per-test durations
for non-UI tests, and (c) the number and total duration of `serial-dylint-ui`
entries — three figures that are comparable across runs even when the host is
not. Escalation under the tolerance still applies if any of those moves
materially, and in particular if the new crate adds more than two
`serial-dylint-ui` entries, since each one serializes behind every other.

A clean uncontended baseline was not obtainable: the pool has been full for
every observation in this session, and re-running would duplicate a queue that
three other agents are already in, which `CLAUDE.md` forbids. This substitutes
the decomposition above and states the limitation rather than fabricating a
single number.

## Interfaces and dependencies

### Domain — `crates/whitaker_string_literals` (no rustc imports)

The types make illegal states unrepresentable rather than relying on tests to
notice them. Note in particular that the offset origin is stated once, in the
`LiteralBody` doc comment, and never re-derived.

In `src/facts.rs`:

```rust
/// The raw source bytes of a cooked literal, quotes excluded.
///
/// Every offset produced by this module is relative to the start of this
/// slice, never to the enclosing literal token. The adapter converts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LiteralBody<'a>(&'a str);

/// A byte offset into a [`LiteralBody`].
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct BodyOffset(usize);

/// What the adapter observed about one literal.
///
/// Raw, byte, and C literals are excluded by construction: the scanner is
/// only reachable through the `Cooked` variant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiteralFacts<'a> {
    Cooked { body: LiteralBody<'a>, context: LiteralContext },
    /// `b"..."` or `c"..."`. Carries no body; nothing to scan.
    NonStringLiteral,
    /// `r"..."`, `br"..."`, `cr"..."`. Continuations are not interpreted.
    Raw,
}

/// The grammatical position of a cooked literal. Adapter capability is not
/// modelled here: when the adapter cannot do its job it declines by
/// returning `None` rather than encoding its own failure as a context.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiteralContext {
    Expression,
    SourceFormatString { capture: CaptureStatus },
    GeneratedFormatString,
}

/// Whether any format argument was implicitly captured. Not a `bool`: this
/// is the one bit separating "emit a machine-applicable fix" from "emit
/// nothing", and it is computed by the adapter from
/// `FormatArgumentKind::Captured`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaptureStatus { NoneObserved, Present }
```

In `src/continuation/mod.rs`:

```rust
pub struct Continuation {
    pub escape_range: core::ops::Range<BodyOffset>,
    pub skipped_whitespace_range: core::ops::Range<BodyOffset>,
    pub kind: ContinuationKind,
}

pub enum ContinuationKind { Join, LeadingLayoutTrim, TrailingLayoutTrim }

impl<'a> LiteralBody<'a> {
    /// Scans for continuation escapes. Total: never panics, never slices.
    pub fn scan(self) -> Vec<Continuation>;
}
```

In `src/classification/mod.rs`:

```rust
pub enum ContinuationDisposition<'a> {
    /// A proven rewrite. Construction of `ConcatRewrite` is the proof.
    PreferConcat(ConcatRewrite<'a>),
    RequireContinuation(RequiredReason),
    Ignore,
}

/// Only reasons the decision matrix can actually produce. RFC-0002's
/// `GeneratedFormatString` and `UnrecoverableSourceSpan` variants are absent:
/// the matrix routes both to `Ignore`, so as `RequireContinuation` variants
/// they were unreachable, and two encodings of one outcome cannot be
/// distinguished end to end because both produce silence.
pub enum RequiredReason {
    ImplicitFormatCapture,
    NonStringLiteralType,
    LeadingOrTrailingLayoutTrim,
    GeneratedSourceFile,
}

/// The single policy entry point. Pure: same facts in, same disposition out.
pub fn classify<'a>(facts: &LiteralFacts<'a>) -> ContinuationDisposition<'a>;
```

In `src/rewrite/mod.rs`:

```rust
/// A rewrite that has passed the applicability gate.
///
/// Fields are private and there is exactly one constructor, so
/// `fragments.len() == join_offsets.len() + 1` holds by construction rather
/// than by assertion, and the lifetime ties the fragments to the body they
/// came from so they cannot be rendered against a different literal.
pub struct ConcatRewrite<'a> {
    fragments: Vec<&'a str>,
    join_offsets: Vec<BodyOffset>,
}

impl<'a> ConcatRewrite<'a> {
    /// The only constructor. `None` when the applicability gate fails.
    pub fn build(body: LiteralBody<'a>, joins: &[Continuation]) -> Option<Self>;

    pub fn fragments(&self) -> &[&'a str];
    /// Byte offsets of each selected join's backslash, for secondary labels.
    pub fn join_offsets(&self) -> &[BodyOffset];

    /// Renders the replacement text at the given source indentation.
    pub fn render(&self, indent: usize, newline: Newline) -> String;
}

/// The line ending to emit in a multi-line replacement. Detected by the
/// adapter from the source file's dominant ending; emitting LF into a CRLF
/// checkout produces mixed endings inside the hunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Newline { Lf, CrLf }
```

There is deliberately no `RewriteApplicability` enum. The domain never produces
anything but a proven rewrite, so a two-variant enum with one reachable variant
would carry no information; `DEC-013`'s configuration decides the rustc
`Applicability` at the single `span_suggestion` call site.

`render` takes an indentation because a replacement that ignores the original
literal's column breaks `cargo fmt --check` after every fix run — which, for a
rollout plan whose step three is "apply machine fixes across repositories",
means every fixed repository needs a follow-up formatting commit. Prefer a
single-line `concat!("alpha ", "beta")` when it fits within the formatter's
width, and fall back to the indented multi-line form otherwise.

### Adapter — `crates/string_continuation_style` (`dylint-driver` only)

- `src/driver/mod.rs` — the `EarlyLintPass`, config and localizer lifecycle
  (`check_crate`, per `DEC-016`), and dispatch. The lint declaration lives in a
  private `declaration` module per the `conditional_max_n_branches` pattern.
- `src/driver/depth.rs` — the wrapper-depth analyser of `DEC-002` as amended by
  `SURP-018`: a `rustc_ast::visit::Visitor` run from `check_crate` with its own
  push/pop, producing the safe-literal span set, the built-in name set, and the
  crate-scoped shadow kill switch.
- `src/driver/facts.rs` — construction of `LiteralFacts` from `ExprKind::Lit`
  and `ExprKind::FormatArgs`, under `DEC-015`'s cheap-first ordering.
- `src/driver/literal.rs` — the single shared predicate for a plain cooked
  literal containing a source-line join, `plain_join_literal`, consulted by both
  `depth.rs` and `facts.rs` so the span one records and the span the other
  looks up cannot drift apart. It returns the `token::Lit` it matched, so the
  rewrite path binds the symbol without re-testing `ExprKind` where the
  unreachable arm would invite the two copies to diverge again. The
  expansion-depth and module-path exclusion tests deliberately stay with the
  callers, because they describe the walk position rather than the expression.
- `src/driver/span.rs` — the sole owner of the offset conversion:

  ```rust
  /// Byte offset relative to a literal token, quotes included.
  struct TokenOffset(u32);

  /// The only place body-relative offsets become token-relative. `prefix_len`
  /// is 1 for `"…"`; the `b"…"`/`c"…"` cases never reach here because
  /// `LiteralFacts::NonStringLiteral` excludes them.
  fn to_token(offset: BodyOffset, prefix_len: u32) -> Option<TokenOffset>;

  /// Maps a body offset range onto a source span. Returns `None` on any
  /// arithmetic failure, which the caller maps to silence.
  fn body_span(token: Span, range: Range<BodyOffset>) -> Option<Span>;
  ```

- `src/diagnostics.rs` — converts a disposition plus recovered spans into a
  localized `cx.emit_span_lint` call, and runs `LEM-EMIT-1`'s value check
  before attaching any applicability. Emits `debug!(target: LINT_NAME, ...)` at
  two points: the classification boundary, recording the disposition and any
  `RequiredReason`, and the applicability gate, recording which condition
  withheld the suggestion. Those two lines turn every "why didn't it fire"
  report into self-service through `RUST_LOG=string_continuation_style=debug`.

### Dependencies

`crates/whitaker_string_literals`: `rustc_lexer` (workspace). Nothing else.
Dev-dependencies: `rstest`, `rstest-bdd`, `rstest-bdd-macros`, `proptest`,
`insta`, `googletest`, `pretty_assertions`, `whitaker_test_macros`.

`crates/string_continuation_style`, all `optional = true` under `dylint-driver`:
`dylint_linting`, `rustc_ast`, `rustc_lint`, `rustc_session`, `rustc_span`,
`fluent-templates`, `log`, `serde`, `whitaker-common`, `whitaker` (with
`features = ["dylint-driver"]`), and `whitaker_string_literals`. Do not add
`clippy_utils`; no lint here uses it. Dev-dependencies: `whitaker_test_macros`,
`whitaker-common`, `whitaker`, `rstest`, `dylint_testing`, `googletest`,
`pretty_assertions`, `serial_test`, `camino`, `tempfile`.

Both crates set `[lints] workspace = true` and additionally deny
`arithmetic_side_effects`.

## Revision note

### CodeRabbit review disposition (2026-11-05)

Review `4454907888` on head `02a9bc5a` raised eight actionable comments. Each
was verified against the code before action rather than actioned wholesale; one
was refuted and seven were confirmed.

- `driver/depth.rs` (attribute values). **Confirmed.** `WrapperDepth` overrides
  `visit_expr` but not `visit_attribute`, so an expression inside an
  attribute's meta-item tree reaches the positive set. Nothing outside `#[cfg]`
  is reachable, because the walker drops all but the first `cfg` attribute
  before macro expansion, and rustfix matches on literal text, so the finding
  is Minor rather than Major. Fixed by skipping attribute interiors in both the
  wrapper walk and `check_expr`, with a `pass_attribute_value` fixture.
- `tests/support/ui.rs` (four tests race on one generated file). **Refuted.**
  `.config/nextest.toml` matches all four locale tests with `test(tests::ui::)`
  and assigns them the shared `serial-dylint-ui` group, whose `max-threads = 1`
  serializes them across processes. The empirical evidence agrees: all four
  passed in the same run. No change made.
- `tests/support/ui.rs` (create the target directory). **Confirmed.** Fixed
  together with the item below, which moves the single creation into `ui()`.
- `docs/developers-guide.md` (two example-flag recovery paths). **Confirmed.**
  The page contradicts itself: it says `stage_example` owns all flag recovery
  while the surrounding prose documents the vendored `Test::example` decoder.
- `docs/roadmap.md` (2.4.1 scope). **Confirmed as a defect, and corrected.**
  An earlier revision of this disposition claimed the roadmap item and RFC
  0002's test plan had been narrowed to the implemented scope. That claim was
  false: `docs/roadmap.md` still promises "plain cooked string expressions
  **and source-authored format strings from compiler built-in macros**" for
  2.4.1, and RFC 0002 still lists the format-string fixtures as 2.4.1 work.
  Both documents were right and this implementation was short. `EP-M3` is
  therefore actioned here, not deferred to a later roadmap item.
- `scripts/run-kani.sh` (use `KANI_LIMITED_RUNNER`). **Confirmed.** Every other
  harness group routes through the resource-limited runner; this one did not.
- `src/testing/ui/example/mod.rs` (`# Errors` completeness). **Confirmed, then
  superseded.** `stage_example` could return `EmptyCrateName`,
  `MetadataFailed`, and `LibraryBuildFailed` through its helpers, and only
  `ExampleStagingFailed` was documented. Rather than complete the docs for a
  duplicate runner, the whole module was deleted: the vendored `Test::example`
  already owns example-flag recovery, and the equivalent-helper policy in
  `AGENTS.md` says reuse it. The same deletion retires the finding below.
- `src/testing/ui/example/mod.rs` (remove directory entries). **Confirmed, then
  superseded.** `is_built_artefact` matched `.dSYM` bundles, which
  `fs::remove_file` cannot delete, so staging could fail before the build
  started. The surviving `Test::example` path never removes build output — it
  rebuilds with unique compiler metadata — so the hazard has no call site.

On 2026-11-05, recorded the rebase onto `main` (previously
`harden-lint-config`), the two repair commits it required, the retirement of
`lint-whitaker` on `main`, and the four passing gates on the rebased candidate.
`EP-M2` was marked complete because its UI matrix passes end to end.

On 2026-11-05, `EP-M3` and `EP-M5` were also closed. `EP-M3`'s acceptance
evidence is in `EV-M3`, `EP-M5`'s in `EV-M5`, and both are listed in §Progress.
The plan's content is complete; the `Status` line stays `APPROVED` rather than
`COMPLETE` until the final gate run and merge on the tree that carries all of
it, because this file is one of the files that run validates.

On 2026-11-01, recorded the owner's instruction to resume after the source-size
threshold was reached. The 900-line cap remains in force; EP-M3 is staged after
EP-M2 and test modules are kept under `tests/support` through path modules. The
M2 wrapper-depth matrix covers expanded lets, items, statements,
derive-generated implementations, and nested expansion. Diagnostic wording,
including the suggestion descriptor, is translated in all three locales. The
adapter uses the pure domain classifier and value-preservation gate. The UI
harness now enables machine applicability only for rustfix verification; the
production default remains manual. Pattern literals are omitted from the
positive candidate set. Formatting passes. Compiler-backed validation and
generated diagnostic goldens remain pending because build admission cannot be
queried.

### `EV-M3` (2026-11-05)

`EP-M3` is implemented and its UI matrix passes. `check_expr` dispatches
`ExprKind::FormatArgs` to `format_args_rewrite`, which requires
`is_source_literal`, a cooked `LitKind::Str` uncooked body containing a join, a
safe span from the wrapper walk, an outermost expansion frame named in the
RFC's 18-name set, and no `FormatArgumentKind::Captured` argument. The capture
predicate is checked over `arguments.all_args()`.

The fourteen `EV-M3` fixtures pass under
`cargo nextest run -p string_continuation_style --all-features`: five `fail_*`
fixtures with byte-exact `.stderr` and `.fixed` goldens
(`fail_positional_arguments`, `fail_explicit_format_arguments`,
`fail_println_join`, `fail_write_join`, `fail_assert_message_join`) and nine
silent `pass_*` fixtures (`pass_implicit_format_capture`,
`pass_implicit_width_capture`, `pass_implicit_precision_capture`,
`pass_generated_format_string`, `pass_shadowed_println`, plus the four
pre-existing EP-M2 pass fixtures). Package total: 65 tests, 65 passed.

**The format path does not use wrapper depth.** A probe measured depth **five**
at the `FormatArgs` hook for a direct
`println!("alpha \<newline> beta{}", value)`, because the facade chain
(`println` → `print_to` → `format_args_nl` → builtin) is entirely expansions
and the builtin def-site-marks the expression. Applying depth zero suppressed
every format string. The chain test replaces it and is strictly stronger; see
the amended `EP-M3` outcome.

**Inverted-gate control.** With `shadows_builtin_macros` removed from
`check_crate`, `pass_shadowed_println.rs` reports at `23:23` instead of passing
silently, proving the fixture is not vacuous. The detector was then restored
and the suite returned to 65/65.

**Snapshot.** `snapshots_the_rfc_header_rewrite` in
`crates/whitaker_string_literals/src/rewrite/tests.rs` pins the pure generated
text for the RFC's §Must fail with a rewrite example. The accepted snapshot is
byte-identical to the RFC's stated expected replacement:

```text
concat!(
            "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\n",
            "Content-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
        )
```

**Open tolerance breach.** `crates/string_continuation_style/src/` is **1232**
lines against the 900-line cap (258 comment, 126 blank, 848 code). `HEAD`
before this milestone was already 921, so the cap was breached before `EP-M3`
and this milestone added 311. `DEC-017` requires stopping and presenting
options rather than raising the limit; the options are put to the owner
separately.

### `EV-M5` (2026-11-05)

`EP-M5` is integrated; all twenty Step 5 items are discharged, two of them as
recorded decisions rather than as the item specified.

**Suite and installer.** `suite/Cargo.toml` carries
`dep:string_continuation_style` in the `dylint-driver` feature and the path
dependency with `features = ["dylint-driver", "constituent"]`.
`suite/src/lints.rs` appends the descriptor to `SUITE_LINTS` and the lint to
`SUITE_LINT_DECLS` at the same index (both 10th, before the experimental
entry), and `LintDescriptor` now carries `pass: PassKind { Early, Late }` so
the early-pass assertion derives from the same source. `suite/src/driver.rs`
registers the early pass between `register_lints` and `register_late_pass`, and
its doctest pins `get_lints().len()` at 10. `suite/tests/registration.rs` adds
`then_early_pass_count` and `then_early_pass_is_string_continuation`; the
second asserts *which* pass is registered, because a count would pass equally
with the wrong one, and an omitted `register_early_pass` line is not a compile
error. `installer/src/resolution.rs` and `Makefile`'s `LINT_CRATES` both list
`string_continuation_style`.

**Localization.** `safe_resolve_label` and `normalize_fluent_output` live in
`common/src/i18n/{helpers,diagnostics}.rs` per `DEC-012`, with unit coverage in
`common/src/i18n/tests.rs`; `bumpy_road_function`'s diagnostic path migrates to
`safe_resolve_label`. `localized_help_attributes_are_complete` is generalized to
`localized_attributes_are_complete`, which checks every en-GB attribute
against every secondary locale instead of `.help` alone — the omission that
would otherwise bless English text into a `ui-cy` golden.
`common/locales/{en-GB,cy,gd}/string_continuation_style.ftl` carry the message,
`.note`, `.help`, `.label` and `.suggestion`.

**Documentation.** `README.md` says ten standard lints and lists the new row;
`docs/users-guide.md` gains the configuration table and the
`RUST_LOG=string_continuation_style=debug` recipe; `docs/developers-guide.md`
gains §Writing an early pass (which includes the toolchain-bump runbook's probe
step), §Early-pass maintenance, and the timeout sizing for these fixtures;
`docs/whitaker-dylint-suite-design.md` gains the early-registration addendum;
`docs/adrs/adr-0019-early-lint-pass-position-proof.md` is new and is indexed
from `docs/contents.md` and referenced from the design document;
`docs/repository-layout.md` names the pure-domain crate and the adapter/domain
split; RFC 0002 moves to *Accepted* with a revision history; `docs/roadmap.md`
ticks 2.4.1.

**Tooling.** `.github/workflows/proofs.yml` runs `make kani` and `make verus`
nightly, on dispatch, and on pull requests that touch a proof, the pure domain
crate, or a verifier script. See `DEC-020` for why it is not a `ci.yml` job.
`make test-workflow-contracts` passes over the whole contract suite with the
new workflow present: 795 passed in 73.52 s, log
`/tmp/test-workflow-contracts-whitaker-2-4-1-string-continuation-style-post-expansion-early-lint.out`.

**Nextest.**
`cargo nextest show-config test-groups --profile ci -p
string_continuation_style --all-features`
lists `tests::ui::ui`, `tests::ui::ui_cy`, `tests::ui::ui_fallback` and
`tests::ui::ui_gd` under `serial-dylint-ui`, matched by the broad override's
`test(tests::ui::)` clause. No crate-specific `slow-timeout` was added; see
`DEC-019`.

### `EV-SHADOW-GLOB` (2026-11-05)

The glob hole accepted by `DEC-002` is closed. A review finding observed that
`use some_crate::*;` can bind a `concat`, and a glob-imported `concat` does not
merely shadow the built-in — it makes the bare name *ambiguous*, so the
suggested `concat!(...)` fails with E0659 at the call site the lint rewrote.
That is the false positive `DEC-002`'s bias exists to prevent, so a
source-written glob now silences the lint.

**Reproduction.** A two-crate workspace reproduced the diagnostic exactly:
`shady` exports `macro_rules! concat` behind `#[macro_export]`, `app` writes
`use shady::*;` and calls `concat!("alpha ", "beta")`, and rustc reports
`error[E0659]: concat is ambiguous`. The single-crate shape does *not*
reproduce it, because `#[macro_export]` hoists the name to the crate root and
`use other::*` then has nothing local to collide with.

**The trap.** The first implementation treated every `UseTreeKind::Glob` as
shadowing, and all twelve `fail_*` UI fixtures went silent. Instrumenting the
arm showed why: the compiler injects the standard prelude as a real glob use
tree into every crate before the user's items.

```text
GLOBDBG prefix=Path { span: no-location (#1), segments: [{{root}}, std, prelude, rust_2015] } span=no-location (#1)
GLOBDBG prefix=Path { span: no-location (#1), segments: [std, prelude, rust_2024] } span=no-location (#1)
```

`rustc_builtin_macros::standard_library_imports::inject` builds both the extern
crate and the `use …::prelude::rust_20xx::*` item on `DUMMY_SP`, so a real
predicate distinguishes the two without any name matching. The rule is therefore
`!tree.span().is_dummy()`: a source-written glob, including one a macro
produced, carries a real location.

**Tests.** Three unit cases in `tests/support/shadow_tests.rs` cover the two
span shapes (`a_source_glob_shadows_because_it_can_make_concat_ambiguous`,
`a_source_glob_nested_inside_a_use_tree_shadows`,
`the_injected_prelude_glob_does_not_shadow`), and `ui/pass_glob_import.rs` is
the end-to-end case: a crate with `use helpers::*;` and a join that would
otherwise report. Control: with the `use helpers::*;` line removed, the same
fixture reports at 25:23, so the silence is caused by the glob and not by the
fixture being inert. The full UI matrix is 31/31, and
`cargo test -p string_continuation_style --all-features --lib` is 67/67.

**Docs.** `docs/users-guide.md`,
`docs/adrs/adr-0019-early-lint-pass-position-proof.md` and the `shadow.rs`
module comment all restate the rule: a source glob counts, the injected prelude
does not, and the reason is E0659 rather than shadowing proper.
