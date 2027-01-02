# 7.3.2a Resolve Type-3 calibration for SARIF Run 1

Status: DRAFT

Branch: `7-3-2a-score-type-3-similarity-and-update-sarif-run-1`

## Purpose / big picture

Reduce misleading Type-3 clone reports without losing useful near-misses. First
measure the shipped trigram scorer on a broader labelled corpus (Option E).
Only if held-out results support it, seek approval to calibrate the AST
threshold independently of token similarity (Option C). Prove the threshold
comparison in Verus (C2) under the resulting contract.

**Stop before implementation.** “Approve the revised 7.3.2a ExecPlan”
authorizes the evidence work and C2 proof. Only the maintainer can approve a
new policy and default after EP-M2. Approval of this plan selects no threshold.
No owner-only shell command is needed.

## Context and orientation

At `14dd18ec71ae67d2e777edc340713e17482953d7` on `main`, 7.3.2a names this
follow-up. The [roadmap](../roadmap.md#73-ast-refinement-type-3) has one open
7.3.2 entry. Its prerequisite 7.3.1 is checked. The token pass (Run 0) already
supplies candidates and accepted pairs. The abstract syntax tree (AST) pass in
`crates/whitaker_clones_core/src/run1/` already refines them and emits Static
Analysis Results Interchange Format (SARIF) Run 1. Keep scoring in
`refine_candidate_pairs` and serialization at `emit_run1`. The shared
`whitaker_sarif` model owns no clone policy.

[ADR 0021](../adrs/adr-0021-type-3-refinement-semantics-for-sarif-run-1.md)
accepted reclassification of both token rules. Its calibration outcome still
requires a decision. Its later decisions defer the realistic differing-hash
measurement to 7.3.3 despite the earlier “Open measurement” wording. Leave
exact Type-1 acceptance and recall measurement (7.3.3), the CLI (7.4.1) and
deterministic goldens (7.7.1) dependent on 7.3.2. The lint (7.5.1) depends
separately on 7.1.1. Its UI tests (7.7.2) await 1.2.1 and 7.5.1. Keep bounded
tree edit deferred under D9.

## Conformance basis

Use the revision above for the roadmap, ADR 0021 calibration table and
[design](../whitaker-clone-detector-design.md) sections “Scoring and acceptance
(Type-3)”, “SARIF update (Run 1)” and “Implementation decisions (7.3.2)”. EP-M1
establishes the baseline, EP-M2 tests K1, EP-M3 discharges C2 and EP-M4
implements any approved policy. EP-M5 reconciles these sources under the
[documentation style guide](../documentation-style-guide.md). Recheck these
sources at each boundary. Stop if newer approvals supersede this work.

Use `codegraph-mcp` for exploration, `rust-router` and `hexagonal-architecture`
for boundaries, `kani` and `verus` for proof scope, `firecrawl-mcp` for
external gaps and `execplans` to maintain this record. Use the
[developers' guide](../developers-guide.md) for proof coverage and the
[users' guide](../users-guide.md) for observable Run 1 semantics.

## Constraints

Keep Run 0, the nine historical labels, parser pin, scoring feature, exact
cosine, evidence guards, classification tables, SARIF schema and identity rules
stable. No Type-2 retuning, new dependency, public API, CLI or lint. Leave
7.3.2 unchecked until EP-M5. Keep the Option D experiment in 7.3.4 outside this
plan. Preserve accepted decisions and historical ExecPlans.

## Verification plan

### Abstract model and invariants

For two finite multisets of canonical trigram productions, align counts by the
union of keys, filling missing counts with zero. Let `D` be their dot product
and `A` and `B` their squared lengths. For positive lengths the score is
`D / sqrt(A B)`. With non-negative counts and threshold `n/d` in the unit
interval, `d > 0`, clearing positive denominators and squaring preserves order.
Hence acceptance includes equality at `d² D² >= n² A B`. Never apply that test
to a zero vector. Integer `BigUint` products avoid overflow. `CosineMicros`
floors a million times the score. For an integral threshold in millionths the
floor preserves the threshold comparison. Floating-point SARIF rendering cannot
decide acceptance.

[ADR 0021 Table 3](../adrs/adr-0021-type-3-refinement-semantics-for-sarif-run-1.md#calibration-outcome-the-type-3-feature)
records these ranges in millionths.

| Feature              | Six unrelated   | Three near-misses |
| -------------------- | --------------- | ----------------- |
| Depth-weighted kinds | 984,762–999,590 | 998,158–1,000,000 |
| Unweighted kinds     | 868,092–982,173 | 975,809–1,000,000 |
| Trigram productions  | 626,212–929,516 | 942,074–1,000,000 |

Strict K1 requires every unrelated score below the threshold and every
near-miss at or above it. The first two ranges overlap across labels. Trigrams
would separate this sample at integer thresholds from 929,517 through 942,074
inclusive. Validation requires `type1 > type2 > type3`. With Type-2 at `9/10`,
even 900,000 is inadmissible. Changing Type-3 alone cannot work. At `17/20`
(850,000), three unrelated pairs pass the score test. These are fixture scores,
not a population error rate or a count of emitted findings.

### K1 policy and evidence

Token Jaccard and AST cosine measure different representations. Check all
callers for a semantic dependence on their numeric ordering. An independent
Type-3 threshold must leave token candidates, verdicts and keys unchanged. On
fixed conclusive evidence, increasing the threshold can only remove
differing-hash additions or turn reclassifications into carries. Equal-hash and
inconclusive rows remain invariant. Test these relations across generated
thresholds and input permutations with `proptest`. Use labelled observations
for usefulness. Arithmetic proofs cannot establish clone intent.

### C2 proof sketch before implementation

The [earlier C2 probe][c2] timed out after 600 seconds under Kani 0.67. That
leaves feasibility unresolved. Verus supersedes the proposed harness. The
compile-time bound, eight `rstest` rows and `BigUint` oracle properties remain
regression checks. None discharges C2. Preserve P1–P6 in
`verus/clone_detector_type3_cosine.rs` for cosine arithmetic.

[c2]: 7-3-2-score-type-3-similarity-and-update-sarif-run-1.md#kani-coverage-of-the-threshold-comparison

Model a fraction `a/b` by its observations `floor(k a / b)` for every positive
natural scale `k`. Define strict superiority by a strictly larger observation
at some scale, equality by agreement at all scales. Admit non-negative
numerators and positive denominators. Use mathematical integers with ordinary
non-negative division. No floating point.

Provisional obligations for arbitrary operands follow.

- Establish that `a/b` exceeds `c/d` exactly when `a d > c b`. The common
  scale `b d` witnesses strict order. Conversely, if `a d <= c b`, scaling
  preserves that inequality. Use the quotient bounds on both sides to exclude a
  larger left observation at any positive scale. Derive equality and reversed
  order, including unreduced representations.
- Relate every supported `usize` to its natural value. Prove widening
  preserves it and multiplication is exact because each operand is at most
  `2^64 - 1` and its square is below `2^128`. Enforce the width premise at the
  target boundary. Prove absence of overflow before using the products.
- Show the executable `run1::classify::exceeds` returns true exactly for
  strict superiority, including the actual operand projections, casts before
  multiplication and strict comparison. Show that validation of already valid
  ratios rejects precisely a failed required ordering, naming the first
  offending pair. For Option C only Type-1 must exceed Type-2. Otherwise retain
  both comparisons in their current order.
- Establish the separate Type-3 check accepts exactly ratios representable
  in millionths by quotient and remainder, including the scaled product bound.
  Prove divisibility of the scaled numerator by the denominator if and only if
  a millionth representation exists. `SimilarityThreshold::validate` admits
  `0 < numerator <= denominator`. Show how `validate_pass_config` checks all
  three before ordering and then decimal validation. Test error plumbing and
  invalid inputs at that boundary.

Prefer proving the production operations directly. Require a production link
for both predicate selection and decimal validation. A shared executable kernel
is acceptable if the production wrapper passes the same operands and its
refinement is established. Source resemblance, copied arithmetic or passing
sampled tests alone cannot establish that relationship. Record compiler widths,
trusted primitives and any unverified caller checks. No `assume`, `admit`,
external proof bodies, weakened premises or unchecked arithmetic. Defer solver
tactics and auxiliary lemmas until obligations are visible.

## Plan of work and acceptance

### EP-M1 Reproduce the decision evidence

After approval, start clean and record `base=$(git rev-parse HEAD)`. Use Bash
at repository root for all milestones. Keep the same shell and save each log
with the revision and any probe diff before reusing a name.

```bash
set -eo pipefail
suffix="$(get-project)-$(git branch --show-current | tr / -)"
record_gate() {
    local action=$1
    shift
    "$@" 2>&1 | tee "/tmp/$action-$suffix.out"
}
core=(cargo test --locked -p whitaker_clones_core --all-features)
record_gate unit "${core[@]}" --lib run1::
record_gate behaviour "${core[@]}" --test run1_sarif_behaviour
record_gate pipeline "${core[@]}" --test run1_pipeline
```

Require zero failures and non-empty selections. Check the compile-time
`WIDENING_IS_LOSSLESS` bound, eight widening cases (zero, one, defaults,
maximum and operand order) and `BigUint` oracle properties in the unit run for
C2, the threshold-order check. Confirm equal or inverted thresholds and
non-millionth Type-3 inputs are rejected.

In `src/run1/calibration_tests.rs` relative to the core crate,
`unrelated_pairs_stay_below_one` checks only below 1,000,000 and
`near_misses_reach_the_threshold` checks at least 940,000. Neither prints all
passing scores. The
[previous record](7-3-2-score-type-3-similarity-and-update-sarif-run-1.md#k1-calibration)
names `report_alternative_features`. Never count an empty filter as a
reproduction. Keep the rejected features' values as historical evidence.

The 940,000 floor is a regression check. In EP-M2 extend the existing
calibration tests to report the nine rows through `cosine_micros`, retaining
both assertions.

Require each row once. Compare with these historical rows in fixture order.

- Unrelated loop/builder 859,713, accessor/parser 795,947, fold/filter
  907,084, match/if 626,212, builder/iterator 748,637 and write/read 929,516.
- Near-miss statement-added 982,289, statement-reordered 1,000,000 and
  guard-added 942,074.

In EP-M2 check the exact values against the labelled log. Count scores at or
above 850,000 independently. Expect 3/6 and 3/3 respectively. Report strict K1
as **failed**, even on exit zero. The first, third and sixth unrelated rows
falsify a claim that the default separates the sample. Stop on any missing,
duplicate, changed or unscorable row. Preserve the logs and investigate drift
before interpreting expanded measurements.

Check the classification unit tables for both token rules against equal hashes,
differing hashes at and below threshold, and inconclusive evidence. Carry each
accepted result once, preserving `whitakerFragment`. Only differing hashes at
or above threshold reclassify to `WHK003` with `tokenRuleId`. For an unaccepted
physical pair, equal hashes add `WHK002`, differing hashes meeting threshold add
`WHK003`, and insufficient evidence adds nothing. Invalid spans abort instead
of yielding partial output.

Use the existing `rstest-bdd` scenarios and `run1_pipeline` end-to-end tests as
integration evidence. Require
`pipeline_produces_run_one_with_an_added_near_miss`,
`merged_log_keeps_run_one_first` and `run_one_json_snapshot` to pass. Inspect
the normalized `insta` output for provenance and field shape. Check
`refinement`, `astHashesEqual`, the 64-digit `astHash`, absent versus zero
`cosine`, permutation stability and empty input against semantic assertions.
Redacted snapshots cannot prove digest values. Reject snapshot drift. No
consumer CLI exists for this milestone.

### EP-M2 Expand and evaluate the corpus (Option E)

Use `crates/whitaker_clones_core`. Reuse `src/run1/calibration_tests.rs` for
the nine original comparisons. Extend `tests/run1_pipeline_support` for real
source spans, candidate generation and SARIF. Add a proposed
`tests/run1_calibration.rs` integration target. Keep the nine examples and
existing pipeline fixtures in development only.

Before looking at scores, freeze a versioned manifest of redistributable Rust
examples with source revision, licence, span, pair ID, project and edit family,
token length, split, label and rationale. Label from shared intent and known
edit history independently of detector output. Treat coincidental shared
structure as unrelated. Review ambiguous cases blind, log exclusions before
scoring and keep all derivatives of a source together. Split by project and
clone family. Reject leakage, duplicate pairs, malformed spans, missing labels
and empty strata with negative tests.

Proposed minimum per split is 30 near-misses and 30 unrelated pairs from at
least three projects. Include insertions, deletions, reorderings and
replacements, plus similar signatures, loops, builders, parsers and error
handling. Cover small, medium and large fragments (under 100, 100–299 and at
least 300 tokens). Include real Run 0 candidates as well as curated pairs that
Run 0 might miss. Report each stratum separately. These are exploratory
minimums, with no claim of population representativeness.

Run the proposed tests from the workspace root. First show a deliberately
mislabelled expected count fails and that missing rows cannot pass. Restore the
expectation and use [Cargo capture][capture] for the labelled report.

[capture]: https://doc.rust-lang.org/cargo/commands/cargo-test.html

```bash
record_gate k1 "${core[@]}" --lib calibration_tests -- --no-capture --test-threads=1
record_gate development "${core[@]}" --lib calibration_development -- --no-capture
record_gate development-api "${core[@]}" --test run1_calibration development
record_gate holdout "${core[@]}" --lib calibration_holdout -- --ignored --no-capture
```

Run the last command only after freezing the candidate and decision rule. Use
proposed `tests/fixtures/run1_calibration/{development,holdout}.json` relative
to the core crate. Freeze manifest and source digests before scoring. Keep
holdout files sealed outside the checkout until evaluation, then place them at
those paths and retain them for reproducibility. Use an explicitly selected
ignored test to prevent accidental early evaluation. Fail on missing data,
digest mismatch, zero selected cases or any count discrepancy. Keep the replay
inside crate unit tests for access to `run1::tables`. The integration target
exercises only public entry points. Keep development and holdout test names
outside the historical `calibration_tests` filter. Use the same frozen Run 0
outputs and trigram evidence for each comparison. Measure raw scores for all
scorable pairs and report eligibility failures separately. For pipeline
estimates replay the existing classification tables in test code using exact
production score comparisons. Check replay against real Run 1 at `17/20`
including inconclusive cases. Mark results outside the current validator as
projections until EP-M4. Never bypass production validation.

Compare 850,000, 900,000, 930,000 and 940,000 millionths on development data.
For each labelled physical pair count a Type-3 prediction once if any result is
`WHK003`. Also report additions and reclassifications by original rule, changed
fragment keys and missing candidates. Count missed positives in end-to-end
recall even when candidate generation or lowering fails. For each split and
each measurement report true and false positives, true and false negatives,
precision `TP/(TP+FP)`, recall `TP/(TP+FN)` and false-positive rate
`FP/(FP+TN)`. Undefined denominators block selection. Provide per-pair deltas
and uncertainty from resampling whole projects, flagging the limitations of few
projects. Keep unlabelled findings separate.

Require strict historical K1 separately. The proposed decision rule requires
fewer false positives and preservation of every baseline true positive
independently for each measure in each split. A lost true positive or new false
positive in any stratum vetoes the change. Choose the qualifying development
candidate with fewest pipeline false positives, breaking ties towards the lower
threshold. Compare only that frozen choice with baseline on the holdout. Stop
selection on insufficient evidence, leakage or any failed criterion. Never tune
on the holdout. A revised experiment needs fresh independent validation data.

Present the report and ordering-dependency audit. The owner alone can say
“Approve Option C with trigram productions at N millionths”, substituting the
supported value. Record rationale, date and link. Without that approval retain
all defaults, keep 7.3.2 open and skip the policy change. Seek more data when
evidence is insufficient. Refer only reproducible residual scoring errors on
eligible pairs to 7.3.4. Route candidate or lowering misses separately. That
spike depends on this evaluation, even if 7.3.2 cannot close. It cannot ship a
feature change.

### EP-M3 Prove C2 for the selected contract

Proceed independently on the current contract if K1 is deferred. If the policy
changes later, repeat affected proofs and tests. First check whether the pinned
Verus runner can verify the production `const fn` comparison and `run1::widen`
without changing the crate's public surface. Use `src/run1/classify.rs`,
`src/run1/mod.rs` and `src/run0/score.rs` as the production boundary. Try the
smallest shared pure comparison if necessary. Keep it private to validation and
its proof. If direct verification or a proved production bridge fails, record
the gap and stop for revised scope. A detached model cannot close C2.

Add the proposed `verus/clone_detector_threshold_order.rs` root to the
clone-detector group in `scripts/run-verus.sh` and update its inventory and
selection tests. Verify the arithmetic first, then the selected ordering
predicate. If C is approved, land the policy-dependent change and proof
together in EP-M4. Keep each intermediate commit valid under the policy it
ships.

```bash
record_gate proof-clones make verus-clone-detector
record_gate proof-full make verus
record_gate workflow make test-workflow-contracts
```

Run these checks on the pinned proof host before changes for a baseline and
after each proof or predicate change. Require the new root after enrolment, a
non-zero verified count attributable to it in both runs, existing cosine proofs
and all expected groups, with zero errors. Verify runner selection in the
workflow contracts. Record revision, pin, scope, counts and trust audit.
Exercise equal `1/2` and `2/4`, strict order both ways, one, maximal operands
and a non-decimal third. Temporarily replace `>` with `>=` and transpose a
product operand separately. Also invert the decimal remainder check and omit
the second ordering comparison (reintroduce it under C). Require a failed
verification condition for each fault at the production boundary. Restore each
patch and rerun clean. Skips, timeouts and unrelated build failures give no
evidence. Run the ordinary gates too.

### EP-M4 Apply Option C only on approval

Record the decision in a new sequential ADR under `docs/adrs/` before changing
behaviour. Amend ADR 0021 according to the style guide, preserving its
historical rationale. Link the new record from the design and contents. Explain
why no downstream contract needs cross-pass ordering.

Start with red tests through `refine_candidate_pairs` and the existing
`scenario_misordered_thresholds` boundary. Keep invalid individual ratios,
equal or inverted token thresholds and non-decimal Type-3 values rejected
before lowering. Accept representable Type-3 values below, equal to and above
Type-2, including one. Check error precedence on multiple failures. Remove the
Type-2 versus Type-3 comparison in `validate_threshold_order`. Update affected
callers and set the approved default in `src/run1/config.rs`. Keep explicit
`17/20` valid for users wanting previous behaviour. Preserve Type-1 and Type-2
defaults, range and millionth checks, and exact inclusive scoring.

Repeat EP-M1 commands with the revised cross-pass expectations, including
`equal_neighbours_are_rejected` and
`invalid_thresholds_are_rejected_before_lowering`. Add the public holdout test
and run it explicitly.

```bash
record_gate holdout-api "${core[@]}" --test run1_calibration holdout -- --ignored
```

Repeat EP-M2 reports using real public Run 1 with only the frozen candidate and
explicit baseline. Require agreement with projections, identical Run 0 outputs
and keys, and an explanation for every SARIF delta. Exercise one micro below,
at and above the threshold, rule provenance, spans, hash presence and empty
input. Extend `rstest-bdd` and `insta` coverage for changed outcomes only.
Review each snapshot against semantic assertions. Repeat all EP-M3 checks and
all ordinary gates. Stop if real outcomes invalidate selection. Never reselect
on validation results.

### EP-M5 Document and close

Update the design's scoring, configuration and proof boundaries, the
developers' guide's proof inventory and the users' guide, migration notes and
maintained translations for the changed default, newly valid settings,
old-default override and alert impact. Record calibration provenance and
limitations, accepted policy, C2 proof scope and remaining trust. Update stale
Kani omission guidance without reviving the harness. If only C2 lands, document
just that outcome and keep K1 pending. Only mark 7.3.2 done when both
obligations and all acceptance evidence are complete. Leave 7.3.3 and 7.3.4
unchecked.

### Gates and checkpoints

For each milestone with code or proof changes run all commands sequentially.
For documentation alone run the first four and the Git checks. Stage only
reviewed paths, including new files, before counting. Save logs against the
candidate revision and corpus manifest. Require zero exit codes, clean spelling
and diagrams, no unrelated edits and no suppressed warnings.

```bash
record_gate fmt make fmt
record_gate check-fmt make check-fmt
record_gate markdownlint make markdownlint
record_gate nixie make nixie
record_gate typecheck make typecheck
record_gate lint make lint
record_gate test make test
record_gate doctest make test-doc
git diff --cached --check
git diff --cached --numstat "$base"
git status --short
```

Use separate gated commits for corpus and measurement, verified comparison,
approved policy and closure. Push each. Apply the repository checkpoint marker
only between completed milestones. At each boundary review the complete diff,
update this plan and confirm the evidence still matches the approved scope.

## Test strategy and interfaces

For each changed contract begin with a failing named `rstest` case (including
exact equality and one micro below), use `googletest` matchers for verdicts and
`pretty_assertions` for structured diffs, then extend the existing behavioural
and pipeline suites before making it pass. Use the
[fixture guide](../rust-testing-with-rstest-fixtures.md) for shared inputs and
the [BDD guide](../rstest-bdd-users-guide.md) for scenario wiring. Check public
examples against the [doctest guide](../rust-doctest-dry-guide.md) and review
any new helper against the
[refactoring guide](../complexity-antipatterns-and-refactoring-strategies.md).
No new public compile-time API requires trybuild fixtures.

A future lint belongs to the
[Dylint design](../whitaker-dylint-suite-design.md) and
[test hygiene guidance](../lints-for-rstest-fixtures-and-test-hygiene.md). At
its selected compiler stage use pre-baked SARIF with a current-crate positive,
unrelated-file negative, exact source span and diagnostic help. Check refined
precedence over token fallback and any offered fix directly. Running lint alone
gives no such evidence. Defer those fixtures to 7.7.2.

The workspace type check covers all targets and features. Lint covers Python,
skills, rustdoc, Clippy and Whitaker. Tests use warmed nextest, core and driver
lanes. Doctests and formal checks run separately.

## Tolerances (exception triggers)

The earlier 7.3.2 retrospective records 55 files and about 7,100 lines against
42 and 4,200 because it underestimated tests and fixtures. This draft replaces
the zero-code plan. Proposed cumulative limits from
`git diff --cached --numstat "$base"` count additions plus deletions by
whole-file purpose. Exclude only ExecPlans. Allow 5,000 code lines (2,500 for
source examples and manifests of labelled pairs, 1,000 for measurement and
tests, 1,200 for proofs and runner scripts, 300 for production), 100
configuration lines for proof selection and test settings, and 500
documentation lines for the ADR, design, guides, translations and roadmap.
These estimates reuse the existing fixtures, score kernel and proof runner. No
transfers between categories. Stop before exceeding limits or changing
dependencies, public interfaces or trust. Record alternatives and seek owner
direction.

## Risks

Small samples can favour a feature by chance. Publish the exact sample limits
and avoid claims about general recall. A parser change may move scores.
Preserve discrepant rows with the revision and investigate before asking for a
decision. A green broad suite can skip the intended tests. Require names and
counts in each log.

## Idempotence and recovery

Reuse evidence only for identical inputs and revision. Preserve prior reports.
On failure revert only the offending experiment or mutation and repeat affected
checks. If policy must be withdrawn, use `git revert` on closure and policy
commits newest first, restore both ordering checks and the old default, and
rerun EP-M1 and EP-M3. Flag newly admitted settings that will again be invalid.
Regenerate derived SARIF from source. Preserve the corpus and decision history,
reopen 7.3.2 and avoid rewriting history.

## Progress

- [x] 2027-01-01 22:47 UTC. Reconciled the roadmap, ADR and prior evidence.
- [x] 2027-01-01 22:47 UTC. Reviewed calibration and verification boundaries.
- [x] 2027-01-02 01:53 UTC. Revised K1, C2 and the subsequent spike.
- [ ] Obtain explicit approval of the revised plan.
- [ ] EP-M1. Confirm baseline.
- [ ] EP-M2. Evaluate Option E and record the K1 disposition.
- [ ] EP-M3. Prove C2 and its production connection.
- [ ] EP-M4. Apply Option C only if supported and approved.
- [ ] EP-M5. Reconcile documentation and closure evidence.

## Surprises & discoveries

The shipped fixture checks can pass while strict K1 fails. The historical Kani
timeout left the comparison unproved. Current validation checks all three
ratios before comparing neighbours, so decoupling does not require weakening
range validation.

## Decision log

On 2027-01-01 the first draft proposed owner acceptance of two exceptions. On
2027-01-02 the owner requested broader calibration before conditional
decoupling, a separate feature experiment and substantive Verus verification.
This supersedes both exception paths. No numeric default was selected.

## Outcomes & retrospective

The revised draft identifies separate empirical and mathematical acceptance
criteria. No experiment, policy change or verification run has taken place.
Update this record with actual outcomes at each milestone.

## Revision note

The second draft replaces the disposable probe with reproducible calibration
and adds a production-linked proof. Option D remains separate so an
inconclusive result cannot silently expand implementation scope.
