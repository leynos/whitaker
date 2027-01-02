# 6.3.3 Create the `brain_trait` Dylint lint

Status: APPROVED — 2027-01-02. The owner approved the plan as a whole,
including the proposed interpretation of the gate in the decision log.

Branch:
`6-3-3-brain-trait-dylint-lint-crate-under-crates-brain-trait-walking-trait`

## Purpose / big picture

A maintainer who opts into `brain_trait` should see which trait asks too much
of implementors, how many methods they must supply and how much complexity the
defaults hide. A trait with 30 required methods should produce one diagnostic
on its name even with no bodies. A trait with 19 methods and arbitrarily
complex defaults should stay silent under the shipped defaults.

This living ExecPlan is the only planning change. The owner must explicitly
approve this plan before implementation. Approval includes the proposed
interpretation of the gate below. No owner-only build, installation or proof
run is required. Leave the roadmap open until implementation is accepted.

## Conformance basis

At `14dd18ec71ae67d2e777edc340713e17482953d7` on `main`,
[roadmap 6.3.3](../roadmap.md#63-brain_trait-lint) is open. Its prerequisites
6.1.3 (accepted
[ADR 0015](../adrs/adr-0015-brain-trust-lint-driver-interfaces.md)), 6.3.2
(evaluation) and 6.4.2 (advice rendering) are complete. Reuse 6.3.1 (metrics)
and 6.2.4 (the sibling driver and shared capture core). Follow the
[brain trust design](../brain-trust-lints-design.md), especially decisions
6.2.4, 6.3.1 and 6.3.2, ADR 0015 including its November amendment, ADR 0013 on
generated code and [ADR 0014](../adrs/adr-0014-per-lint-experimental-opt-in.md)
on per-lint selection. No separate terms of reference govern this increment.

ADR 0015 requirements BTD-REQ-02 and BTD-REQ-04 lead to EP-M1 and EP-M2
(inventory, evaluation, lifecycle and compiler evidence). EP-M2 covers the
diagnostic half of BTD-REQ-03 and EP-M3 verifies selection and documents the
language boundary in BTD-REQ-05. BTD-REQ-01 location conversion and the machine
output portions remain with 6.5.1.

## Constraints

Keep compiler types in the driver. Preserve published metric APIs, scoring,
thresholds and clustering. Do not implement SARIF, the location resolver,
`whitaker.toml` mapping (6.6.1), Fluent catalogues (6.6.2), the wider paired UI
matrix (6.6.3), or the combined guide work (6.7.1). Deliver this lint's own
compiler regressions and user guidance now. Leave those tasks, the expectation
macro, promotion and changes to other lint semantics out of scope.

## Tolerances (exception triggers)

One lint crate and one gate proof group are proposed. Allow private policy, the
existing shared core, necessary registration and test infrastructure. Stop and
set status to BLOCKED for a public leaf API change, new production dependency
beyond sibling wiring, new shared crate, changed scoring or trust boundary, or
a conflict with accepted decisions. Record evidence, alternatives and affected
requirements here. Obtain owner approval before deviating.

## Risks

A body-only walk loses required methods. A count of all items escalates large
sets of associated types. A late diagnostic at the crate root ignores local
levels. Use the mixed profile, boundary and node-level tests below. Shared
compiler admission can delay builds. Queue once, retain the shared cache and
wrappers, and distinguish waiting from a terminal result.

## Progress

- [x] 2027-01-01 22:39 UTC. Confirmed the branch base, open task, completed
  prerequisites, current Make targets and sibling conventions. Incorporated
  Wyvern findings and formal methods and compiler integration review.
- [x] 2027-01-02. Owner approved the plan, including the interpretation of
  the gate in the decision log.
- [ ] EP-M1. Establish the compiler-free policy and verify the gate.
  - [x] 2027-01-02. Created `crates/brain_trait/` (manifest, feature-free
    `policy/`, tests, feature file, behaviour harness) and refreshed
    `Cargo.lock`.
  - [x] 2027-01-02. Policy unit tests pass: `cargo test --offline -p
    brain_trait --no-default-features --lib` reports `110 passed`. Behaviour
    scenarios pass: `--test policy_behaviour` reports `9 passed`.
  - [x] 2027-01-02. Three insta snapshots blessed after individual review
    (`warned_trait`, `all_required_denied`, `all_default_denied`); no pending
    snapshot files remain.
  - [x] 2027-01-02. `verus/brain_trait_gate/mod.rs` plus `faults.rs` verified
    with `--no-cheating`: `14 verified, 0 errors`. Seeded fault lemmas reject
    dropping deny admission (3 errors) and strict boundaries (7 errors) in
    scratch mutation runs. Production mutation controls: dropping
    `methods_deny` admission failed 5 unit tests and gave proptest
    counterexamples (`methods_warn=2, methods_deny=0, method_count=0`);
    strict boundaries failed 16 unit tests and 3 behaviour scenarios (mixed
    warning at 20 methods). Both restored and re-run green.
  - [x] 2027-01-02. `scripts/run-verus.sh` `brain-trait` group, Makefile
    `verus-brain-trait` target and contract tests added (`8 passed`).
  - [x] 2027-01-02. Design doc, developers' guide and ADR 0015 dated
    clarification updated.
  - [x] 2027-01-02. Milestone gates exit zero: `make lint` (interrogate,
    skill manifests, ruff, rustdoc, Clippy and Whitaker Dylint),
    `make typecheck`, and `make test` (the warmed nested-build pass `22
    passed`, the main nextest pass `4191 passed, 14 skipped`, the
    feature-free core pass `196 passed`, and the root-lib pass `514
    passed, 1 skipped`). `make check-fmt`, `make markdownlint`, `make
    nixie`, `make test-workflow-contracts` (`1231 passed`) and the
    proof targets also exited zero. Logs:
    `/tmp/lint-…-walking-trait.out`,
    `/tmp/typecheck-…-walking-trait.out` and
    `/tmp/test-…-walking-trait.out`.
  - [x] 2027-01-02. Run the milestone gates sequentially and commit.
- [ ] EP-M2. Exercise the standalone late lint through the compiler.
- [ ] EP-M3. Verify suite selection, document behaviour and close 6.3.3.

## Surprises & discoveries

ADR 0015 capture rule 3 describes default complexity alone as a trigger. The
shipped `evaluate_brain_trait` requires both warning conditions. The type
lint's independent complexity trigger does not apply to traits. The shared
`format_note` explains burden only for positive required counts and gives no
numeric burden. The primary omits zero complexity and total items. These
omissions matter for all-default and all-required interfaces.

- 2027-01-02. The initial baseline `make test` (before the new crate compiled)
  failed at `warm-test-builds`: after `crates/brain_trait/` was added mid-run,
  the `--locked` nextest step refused the stale `Cargo.lock`. The lock was
  refreshed with `cargo metadata --format-version 1 --offline` (28 added
  lines). The plan asked to retain `brain_trait_metrics_behaviour` and
  `brain_trait_evaluation_behaviour` results; those two `whitaker-common` tests
  are run directly instead and recorded below.
- 2027-01-02. Representation boundary checked: `TraitMetricsBuilder::build`
  (`common/src/brain_trait_metrics/metrics.rs:263`) counts from its item vector
  and sums CC with plain `+=` `usize` arithmetic and no truncation. Every count
  and sum is bounded by the HIR inventory read, so no compiler-derived input
  can reach overflow. No policy code truncates a count. This is recorded in the
  design doc and no public API change was needed.

## Decision log

- 2027-01-01. Preserve the ADR's no-missed-findings rule. Propose a dated
  clarification in EP-M1 retaining the accepted text and explaining the count
  filter for the shipped conjunction. If a future rule fires on complexity
  alone, admit every subject until the proof is revised.
- 2027-01-01. Follow `brain_type` with one experimental Warn lint. Preserve
  the evaluator's Deny disposition and explain escalation in a note. Rust lint
  levels control build failure. Add the missing numbers in the driver. Keep
  clustering for reportable subjects within the configured cap.
- 2027-01-01. Expert review narrowed the proof to disposition preservation
  and separated standalone diagnostics from suite activation evidence.

## Outcomes & retrospective

Planning only. No driver, tests or proofs have run for the proposed feature.
Update this section and the progress, risks, decisions and evidence at each
milestone. Record residual limitations before marking this plan complete.

## Context and orientation

Start at `docs/contents.md` and `docs/repository-layout.md`. Dylint loads a
compiler plugin. A late pass sees Rust's high-level intermediate representation
(HIR), including declarations with no body. Read
`common/src/brain_trait_metrics/{metrics,evaluation,diagnostic}.rs`,
`crates/brain_type/src/{policy,driver}/` and the shared core described in
[the developers' guide](../developers-guide.md). Use CodeGraph MCP for
navigation, Rust Router, Hexagonal Architecture and the crate design guidance
for boundaries, and Kani, Verus and Rust Verification for evidence selection.
All five requested technical skills were available. Use ExecPlans for updates
and Firecrawl MCP for external gaps. The [Dylint UI builder][ui] documents
source directories and flags. The workspace patch under `vendor/dylint_testing`
and the sibling harness govern local behaviour.

Read these companion references under `docs/` at the named milestones.

- EP-M1 uses `complexity-antipatterns-and-refactoring-strategies.md` for
  cohesion and `rust-testing-with-rstest-fixtures.md` for shared setup.
- EP-M2 uses `rstest-bdd-users-guide.md` for scenario bindings and
  `lints-for-rstest-fixtures-and-test-hygiene.md` for fixture isolation.
- EP-M3 uses `whitaker-dylint-suite-design.md` for registration,
  `whitaker-clone-detector-design.md` for the separate output pipeline,
  `rust-doctest-dry-guide.md` for executable examples, `users-guide.md` for
  opt-in syntax and `documentation-style-guide.md` for ADR amendments.

## Verification plan

### Abstract model and representation

For one eligible local trait take the finite sequence of authored direct
declarations, once per definition. Partition it into required functions R,
provided functions D, associated types T and constants K. Include functions
without receivers. Inherited methods, implementations, aliases, generated
declarations and excluded test items contribute nothing. A constant with an
initializer remains a constant. Define m = |R| + |D|, items = m + |T| + |K|,
burden = |R| and c as the sum of cognitive complexity (CC) over D only. A
required function has a profile and contributes zero CC.

Let w, d and k be the warning method count, escalation method count and warning
CC respectively. For non-negative values the full result is Deny when m ≥ d,
otherwise Warn when m ≥ w and c ≥ k, otherwise Pass. Defaults are 20, 30 and 40
respectively. No ordering of thresholds is required. The shallow and deep
inventories must describe the same partition. Each count and sum in the
mathematical model must fit its runtime representation. Derive m by counting
eligible methods within the inventory length. Check the shipped aggregation
behaviour at the representation boundary and stop if overflow could invalidate
the relation. Never truncate a count to fit.

### Invariants, provisional lemmas and trust

Prove that a shallow decision to skip when m < w and m < d preserves the full
disposition for every possible deep sum. Derive this from the independent rules
by cases on escalation and warning. Then show that returning Pass on skip and
evaluating survivors equals unconditional evaluation. Connect the executable
comparison to this specification for all `usize` inputs. Cover zero thresholds,
equal thresholds and d < w. Admission can still yield Pass. No claim of optimal
filtering is needed.

Use Verus for this unbounded semantic argument over the model. Prefer verifying
the actual predicate. If the pinned sidecar uses a separate model, state the
exact correspondence and limit the proof claim to that model. Compiler
enumeration, provenance, CC events, the common evaluator and rendering remain
executable test obligations. The proof cannot certify them. Keep the trusted
base to the recorded verifier, standard specifications and explicitly
identified premises. No admissions, assumptions masquerading as proofs,
external bodies or weakened preconditions. Defer solver tactics and supporting
lemmas until the verification conditions are known.

Use Proptest for generated mixed inventories, permutations, varying CC and
thresholds. Compare the production gated path with unconditional builder
evaluation and an independent tally. Check associated-item insertion changes
only item totals among the measurements, and no skipped subject requests a
body. Exercise all three dispositions with fixed witnesses. Kani adds little to
this comparison and cannot establish compiler behaviour. No new Kani,
formatting proof or compile-fail contract is proposed.

## Plan of work and milestone acceptance

Start each milestone with the failing test or counterexample. Record the
intended failure, implement the smallest correction and refactor under green
tests. Run the common sequence below at every milestone. Each command in this
section runs from the repository root through the logging helper.

### EP-M1. Establish policy and gate evidence

Run `make test` before changes and retain the existing
`brain_trait_metrics_behaviour` and `brain_trait_evaluation_behaviour` results.
Create `crates/brain_trait/` under the workspace's `crates/*` glob. Mirror the
sibling manifest, feature-free policy, driver feature and constituent mode.
Refresh `Cargo.lock`. Use the existing threshold builder and evaluator. Parse
`[brain_trait]` in `dylint.toml` with `methods_warn`, `methods_deny`,
`default_cc_warn`, `excluded_crates`, `excluded_paths` and
`max_methods_for_advice` (128). Follow the sibling's tracing and fallback for
malformed tables and unknown keys. Check exclusions before capture.

In `src/policy/` keep an ordered accumulator with consuming finalization. Use a
narrow capture callback for admitted declarations. Exercise it with an injected
fake and verify the resulting metrics. In `rstest` tables cover (m, c) pairs
(19, 40), (20, 39), (20, 40), (29, 0), (30, 0) and (30, 40) giving Pass, Pass,
Warn, Pass, Deny and Deny. Include empty, reversed and zero settings, invalid
configuration, reset across crates and equal names in different modules. Use
`googletest` matchers for individual fields and `pretty_assertions` for
complete ordered results, with failure messages. Use workspace versions or
caret dev-dependencies for missing test tools. Run
`cargo test --locked -p brain_trait --no-default-features --lib` and require
the tables and generated comparisons to run and pass.

Add `verus/brain_trait_gate/mod.rs` following `verus/brain_type_gate/`. Extend
`scripts/run-verus.sh`, its group inventory and the Makefile with a new
`make verus-brain-trait` and include it in `make verus`. Pin the reviewed
nonzero verified count and fail on missing obligations. Validate with
`mbake validate Makefile`, `make verus-brain-trait` and `make verus`. Require
zero errors, the full inventory and no unexpected trust or skips. Record pin,
options, count and scope. Use the pinned no-cheating mode where supported.
Temporarily drop admission via d, then change an inclusive boundary to strict.
Require a relevant counterexample for each mutant in the proof predicate and
failing bridge tests for the production variants. Restore and rerun before
committing. Document the gate, representation, proof limits and dated ADR
clarification in the design and developers' guide.

### EP-M2. Emit a finding from a real trait

Add the late pass behind `dylint-driver` in `src/driver/`. Clear state first in
`check_crate`, then initialize settings and the localizer. Capture only
`ItemKind::Trait` in `check_item`. Retain the declaration's `HirId` (compiler
node identity), name, identifier span and definition path. Keep item kinds,
names and spans, plus definition and body IDs and line counts for provided
methods. No profiles, body walks or diagnostics during capture. Apply shared
`PathExclusions`, crate-anchored paths, test-attribute checks and
`is_generated` on authored identifiers consistently in both phases.

In `check_crate_post` consume the accumulator once. For admitted traits
re-enter the declaration by its node ID. Enumerate signatures once, including
written input and return types. Resolve bodies only for provided functions.
Reuse `whitaker_lint_core::brain_trust` events, sinks and nesting, `hir::sonar`
and `async_fn_body`. Audit sibling type lowering and walking before extracting
just the common parts into the existing core. Document ownership and permitted
consumers. Descend through generated nodes without charging them. Preserve
authored loops, nesting and question-mark charges.

Feed `TraitMetricsBuilder` via `add_required_method`, `add_default_method`,
`add_associated_type` and `add_associated_const`. Pass the shared provenance
decision to the default builder. Keep the four sinks for complexity, method
information, method profiles and foreign references aligned. Test ADR 0015 VP-9
at the resulting profiles through the production capture path. Use
`required(Input) -> Output` and `provided(Other) -> ResultType` alongside a
type and a constant. Assert exact written types on both profiles, no synthetic
implicit return, two methods, four items and zero required CC. Removing the
declaration walk or signature recording must independently fail this test.

Evaluate once per survivor. For each finding build `BrainTraitDiagnostic`, reuse
`format_primary_message`, `format_note` and `format_help`, and add a numeric
note with total items, implementor burden including zero and CC when omitted.
For Deny name the reached `methods_deny` limit. Call `suggest_decomposition`
once for a reportable, in-cap trait using all method profiles. Use
`format_decomposition_note` for sub-trait advice. Test empty advice, three-area
and three-name truncation, at-cap inclusion, above-cap omission with
explanation and zero disabling clustering. Keep metric notes independent. Emit
via `TyCtxt::emit_node_span_lint` at the trait identifier in ADR order
(definition path, name, file, line, column). Never invent an automatic edit for
an interface split.

Bind `tests/features/brain_trait.feature` in `tests/behaviour.rs` with
`rstest-bdd` for a mixed warning, a silent near miss, escalation, exclusions
and advice omission. Snapshot normalized diagnostic fields with `insta` for
mixed, all-required and all-default findings. Assert numeric fields and
disposition separately. Inspect changes individually before accepting them.

Use one serialized `tests/ui.rs::ui` with the sibling's normal `ui/` and
`ui-test/` lanes and fixture-specific `.dylint.toml` files. Pair positives with
reviewed `.stderr` files. Assert exactly one diagnostic per eligible trait, its
name underline, lint level, numbers, notes, help and no fix. Require clean
compilation and no findings for negatives.

- `fail_mixed.rs` has 18 required functions, two defaults each containing
  20 sibling single-condition branches, a type and a constant. Expect 20
  methods, 22 items, CC 40 and burden 18. In `pass_boundaries.rs` remove one
  branch or one required function in separate traits. Also include 29 required
  functions plus associated items and an inheriting empty trait.
- `fail_escalation.rs` uses 30 required functions and a second trait with
  30 trivial defaults. Expect two escalation notes, CC zero and burdens 30 and
  zero. `fail_level.rs` sets module-level deny around one positive beside a
  warning sibling. Verify each level at its own declaration.
- `pass_excluded.rs` uses otherwise positive excluded paths and generated
  methods. Pair with an included sibling control in `fail_authored.rs`. Lower
  thresholds there to isolate an authored async loop and nested question mark
  against generated control flow. Pin the hand-scored CC using the shared event
  table. In `ui-test/pass_cfg.rs` add enough test-only methods to cross the
  boundary if counted. Run with `--test` and prove those declarations are
  present in that compilation.

Enrol nested builds in the existing warm-up with matching features, flags,
target and profile. Update both profiles in `.config/nextest.toml`,
`tests/workflow_contracts/nextest_overrides.py` and the lint core's
`tests/nextest_ui_filter.rs`. Match the sibling's feature-free doctest lane in
`make test-doc`. Run `make warm-test-builds`, `make test`,
`make test-workflow-contracts` and `make test-doc`. Require named scenario,
profile, UI and filter results, no new snapshot files awaiting review and no
cold builds or downloads inside tests. The common test gate counts once.

### EP-M3. Deliver suite integration and guidance

Wire the optional dependency through `suite/Cargo.toml` with constituent and
driver features. Add the descriptor, declaration and separately selected late
pass in `suite/src/driver.rs`. Update `EXPERIMENTAL_LINTS` in common and the
installer's `EXPERIMENTAL_LINT_CRATES`. Extend `suite/tests/registration.rs`
and the existing nested suite smoke test. Compile the same 30-method positive
with no selection, only `brain_type`,
`[whitaker] experimental = ["brain_trait"]` and the all-experimental build.
Expect zero, zero, one and one `brain_trait` findings respectively. Check the
negative in the enabled suite, configuration overrides, exclusions and
unchanged sibling selection. Run `make test NEXTEST_PROFILE=ci` to include slow
installer tests and require registration, inventory parity and actual compiler
output. Repeat both proof commands from EP-M1 on the final tree.

Update the brain trust and suite designs, developers' guide (ownership, reuse,
warm-up, proof inventory and limits) and users' guide with maintained
translations (opt-in, defaults, examples, exclusions, burden, advice and
escalation). Record substantive departures in a linked ADR after approval. Run
`make test-doc` and `make test-workflow-contracts`. Review the complete diff
and evidence. Only then mark 6.3.3 complete and rerun applicable gates on the
final candidate. Keep every other roadmap checkbox unchanged.

## Concrete steps and validation

Use the pinned `nightly-2026-05-28` with the components in
`rust-toolchain.toml`, repository Dylint setup and shared Cargo cache. The
proof host additionally needs the pinned verifier via `make install-verus` if
absent. Run proof targets separately from ordinary gates. A timeout, missing
tool, skipped proof or empty test filter is incomplete evidence.

Use Scrutineer for sequential gates. In Bash run one command per invocation,
giving repeated runs distinct action names. Stop at the first failure.

```bash
set -euo pipefail
run_logged() {
    local action=$1
    shift
    "$@" 2>&1 | tee "/tmp/$action-$(get-project)-$(git branch --show-current | tr / -).out"
}
run_logged fmt make fmt
run_logged check-fmt make check-fmt
run_logged typecheck make typecheck
run_logged lint make lint
run_logged test make test
run_logged markdownlint make markdownlint
run_logged nixie make nixie
```

For the planning document alone run the formatting, Markdown (including
spelling) and Mermaid gates plus `git diff --check`. For EP-M1 through EP-M3
require all commands above to exit zero. Typecheck uses locked Cargo check
across workspace targets and features. Lint covers Python, skill manifests,
rustdoc, Clippy and Whitaker. Test warms nested builds, runs Nextest with
exclusions and separate core and driver coverage. Doctests, workflow contracts
and proofs are separate. Verify the named tests actually ran and inspect spans
and snapshot differences before declaring success.

## Artefacts, checkpoints and recovery

Record the revision, commands, exit codes, log paths, failing controls and
reviewed diagnostics in the implementation PR. Keep this plan current. Check
`git diff --check`, the complete diff, the 400-line code limit and the
conformance basis before each atomic gated commit. Push each commit. Use the
repository checkpoint marker only for intermediate commits as specified by
AGENTS.md. Omit it at milestone completion.

Re-run from the last green milestone after correcting a failure. Preserve logs
and failing fixtures. Never bless unexplained output, increase timeouts to hide
a cold build or bypass admission. To withdraw a published change, revert
dependent commits newest first, including registration, lockfile, proof wiring
and roadmap status as applicable. Re-run the affected gates. The planning
commit can be reverted alone. Never rewrite shared history.

[ui]: https://docs.rs/dylint_testing/latest/dylint_testing/ui/struct.Test.html

## Revision note

2027-01-01. Initial draft incorporates the shipped warning conjunction, numeric
burden gap and independent suite selection checks. Implementation awaits
explicit approval.

2027-01-02. Owner approved the plan; implementation started with EP-M1.
