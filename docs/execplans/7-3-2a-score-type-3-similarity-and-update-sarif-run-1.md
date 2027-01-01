# 7.3.2a Resolve Type-3 calibration for SARIF Run 1

Status: DRAFT

Branch: `7-3-2a-score-type-3-similarity-and-update-sarif-run-1`

## Purpose / big picture

A reviewer needs to know why unrelated Rust functions can score above the
default Type-3 cut-off before trusting a near-miss report. Reproduce the nine
labelled comparisons, show what the current defaults permit, and obtain a
recorded maintainer ruling on both the feature and threshold. Success means
that a reader can reproduce the evidence and trace the published policy to that
ruling. A green test suite alone cannot settle calibration.

**Stop before execution.** The owner must explicitly approve, for example
“Approve the 7.3.2a ExecPlan for evidence collection and conditional
documentation”. That authorizes the work below without deciding the calibration
question. Only the owner can make the two rulings in EP-M2. No owner-only
command or special host access is required.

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
tests the recorded K1 separation criterion and checks the existing API. EP-M2
reconciles the owner decision with those sources under the
[documentation style guide](../documentation-style-guide.md). Recheck these
sources at each boundary. Stop if newer approvals supersede this work.

Use `codegraph-mcp` for exploration, `rust-router` and `hexagonal-architecture`
for boundaries, `kani` and `verus` for proof scope, `firecrawl-mcp` for
external gaps and `execplans` to maintain this record. Use the
[developers' guide](../developers-guide.md) for proof coverage and the
[users' guide](../users-guide.md) for observable Run 1 semantics.

## Constraints

Keep every fixture, label, default, feature, guard, classification row,
fingerprint, parser pin and proof unchanged. No new corpus, dependency, helper,
API, cache, schema, lint or speculative abstraction. Preserve accepted
decisions and completed plans. Leave the roadmap untouched during planning and
whenever the owner decision or evidence is incomplete.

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

### Proof boundary

Retain `verus/clone_detector_type3_cosine.rs`. P1–P6 cover the exact
comparison, rescaling, square-root brackets, forward printed-score honesty,
Cauchy–Schwarz and the million bound. The latter follows from bounding `D²` by
`A B`. Review runtime bracket checks and shared witnesses as sampled links to
the mathematical model. Parser output, labels, library arithmetic and
serialization remain outside that proof. No theorem establishes that a feature
captures human similarity. No new proof milestone or solver changes follow from
a policy record.

Keep the existing `rstest` boundary rows and `proptest` comparison against the
large-integer oracle. The developers' guide records the symbolic `u128`
multiplication timeout. A Kani group pass gives no threshold-order proof. For
any separately authorized arithmetic change, first restate the model and
production relationship, then prove affected unbounded claims in Verus without
assumptions, admissions or external proof bodies. Require
`make verus-clone-detector` to include the Type-3 file with zero errors and
`make verus` for full acceptance alongside all code gates. A skipped proof or a
timeout is incomplete evidence.

## Plan of work and acceptance

### EP-M1 Reproduce the decision evidence

After approval, start clean and record `base=$(git rev-parse HEAD)`. Use Bash
at repository root for both milestones. Keep the same shell and save each log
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

The 940,000 floor is a regression check outside the valid default range. For a
fresh measurement in a clean worktree, temporarily add one test-only diagnostic
after each existing `measured` binding to print `pair.label` and `measured`.
Preserve both assertions. Review and save the two-hunk diff with the log. Use
[Cargo's capture option](https://doc.rust-lang.org/cargo/commands/cargo-test.html)
to see passing rows.

```bash
probe=crates/whitaker_clones_core/src/run1/calibration_tests.rs
patch=$(mktemp "/tmp/k1-$suffix.XXXXXX")
git diff -- "$probe" > "$patch"
(
    trap 'result=$?; git apply -R --check "$patch" && git apply -R "$patch" || exit 1; exit "$result"' EXIT
    record_gate k1 "${core[@]}" --lib calibration_tests -- --no-capture --test-threads=1
)
```

Require each row once. Compare with these historical rows in fixture order.

- Unrelated loop/builder 859,713, accessor/parser 795,947, fold/filter
  907,084, match/if 626,212, builder/iterator 748,637 and write/read 929,516.
- Near-miss statement-added 982,289, statement-reordered 1,000,000 and
  guard-added 942,074.

Check the exact values against the labelled log. Count scores at or above
850,000 independently. Expect 3/6 and 3/3 respectively. Report strict K1 as
**failed**, even on exit zero. The first, third and sixth unrelated rows
falsify a claim that the default separates the sample. Stop on any missing,
duplicate, changed or unscorable row. Remove only the temporary diagnostics
even on failure. If reversal conflicts, preserve the patch and resolve only
those lines manually. Verify `git diff --exit-code` and `git status --short`
show a clean tree before recording the evidence.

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

### EP-M2 Record the ruling and close only on acceptance

Give the owner the revision, labelled results, failed strict criterion and C2
evidence. Ask for two independent rulings.

1. For K1, keep strict separation and defer closure, or explicitly retain
   trigram productions at `17/20` and accept the three unrelated crossings as a
   documented exception. State the reason for the trade-off.
2. For [C2][c2], accept the compile-time bound, eight concrete rows and
   oracle properties in place of the Kani harness, or identify the further
   evidence required and defer closure.

[c2]: 7-3-2-score-type-3-similarity-and-update-sarif-run-1.md#kani-coverage-of-the-threshold-comparison

Record the owner's actual wording, rationale, date and durable reference
separately for each decision. Check for an intervening explicit C2 ruling first
and reuse it if applicable. Plan approval cannot supply either ruling. If the
owner defers, rejects the exception, or wants different evidence, leave 7.3.2
open. Filtering plumbing kinds changes the feature and needs fresh calibration.
Raising Type-2 to permit a higher Type-3 changes Run 0 recall and potentially
alert identity. Return either proposal for separate scope and approval before
any experiment or implementation.

On acceptance, document the exception in a new sequential ADR with the required
sections, link it from `docs/contents.md` and the clone design, and preserve
ADR 0021 with the style guide's dated amendment banner and amendment section.
Update the design's pending wording and explain the sample limitation beside
Run 1 in the users' guide and maintained translations. Keep proof scope in the
design and C2 practice in the developers' guide consistent. No interface or
migration changes follow. Only then prepare the 7.3.2 checkbox and rationale,
leaving all other items unchanged. Include closure only in the gated final
change.

Run the following sequentially on that candidate. Repeat EP-M1's three
unmodified test commands after formatting and before final acceptance.

```bash
record_gate fmt make fmt
record_gate check-fmt make check-fmt
record_gate markdownlint make markdownlint
record_gate nixie make nixie
git status --short
git add -p -- docs
git diff --cached --check
git diff --cached --numstat "$base"
```

Require clean formatting, spelling, Markdown and diagram checks, working links,
no unrelated edits and no change in test outcomes. Stage the new ADR explicitly
with `git add -- <new-adr-path>` before the interactive staging step. Inspect
the complete staged diff. Publish the evidence and ruling together in one
reversible documentation commit. If the owner pauses after EP-M1, preserve the
evidence in this plan as a separate documentation checkpoint with the same
documentation gates.

## Test strategy and interfaces

There is no new runtime contract. For a separately approved change, begin with
a failing named `rstest` case (including exact equality and one micro below),
use `googletest` matchers for verdicts and `pretty_assertions` for structured
diffs, then extend the existing behavioural and pipeline suites before making
it pass. Use the [fixture guide](../rust-testing-with-rstest-fixtures.md) for
shared inputs and the [BDD guide](../rstest-bdd-users-guide.md) for scenario
wiring. Check public examples against the
[doctest guide](../rust-doctest-dry-guide.md) and review any new helper against
the
[refactoring guide](../complexity-antipatterns-and-refactoring-strategies.md).
No new reusable component or compile-time API requires fixtures here.

A future lint belongs to the
[Dylint design](../whitaker-dylint-suite-design.md) and
[test hygiene guidance](../lints-for-rstest-fixtures-and-test-hygiene.md). At
its selected compiler stage use pre-baked SARIF with a current-crate positive,
unrelated-file negative, exact source span and diagnostic help. Check refined
precedence over token fallback and any offered fix directly. Running lint alone
gives no such evidence. Defer those fixtures to 7.7.2.

For any approved retained code changes, run the formatting gates above, then
`make typecheck` (locked workspace check, all targets and features),
`make lint` (Python, skills, rustdoc, Clippy and Whitaker), and `make test`
(warmed nextest with exclusions, core and driver lanes) in order through
`record_gate`. Use `make test-doc` separately for doctests. Require zero exit
status and no suppressed warnings. These full code gates and pinned proof-host
checks are separate from documentation acceptance.

## Tolerances (exception triggers)

The earlier 7.3.2 retrospective records 55 files and about 7,100 lines against
42 and 4,200 because it underestimated tests and fixtures. This follow-up
reuses those tests. Against `$base`, count whole files once by purpose and sum
additions plus deletions from the staged statistics. Exclude ExecPlans only.
Allow zero committed code (including tests and scripts), zero configuration
(including lockfiles) and at most 240 lines of documentation churn. That allows
100 for the ADR, 80 for links, amendment, design and roadmap, and 60 for guides
and translation updates. No transfers between categories. The disposable probe
is limited to two diagnostic statements in one test file. Stop before exceeding
a limit, record alternatives and effects here and seek owner direction.

## Risks

Small samples can favour a feature by chance. Publish the exact sample limits
and avoid claims about general recall. A parser change may move scores.
Preserve discrepant rows with the revision and investigate before asking for a
decision. A green broad suite can skip the intended tests. Require names and
counts in each log.

## Idempotence and recovery

Reuse evidence only for the same inputs and revision. On a failed check, retain
the log, correct the cause within scope and rerun affected checks sequentially.
Never regenerate snapshots or alter labels to obtain a pass. If the ruling
changes after publication, revert the closure commit with
`git revert <closure-commit>` through normal review, reopen 7.3.2 and preserve
the decision history. No stored data needs migration.

## Progress

- [x] 2027-01-01 22:47 UTC. Reconciled the roadmap, ADR and prior evidence.
- [x] 2027-01-01 22:47 UTC. Reviewed calibration and verification boundaries.
- [ ] Obtain explicit plan approval.
- [ ] EP-M1. Attach the labelled scores and regression evidence.
- [ ] EP-M2. Record both rulings and gate any authorized closure.

## Surprises & discoveries

The shipped fixture checks can pass while strict K1 fails. The previous plan's
retrospective calls calibration the remaining issue, but its later C2 revision
explicitly records an unapproved verification substitution.

## Decision log

On 2027-01-01, separate the empirical decision from approval of the C2
verification method. Neither evidence source can answer the other question. Use
one disposable measurement probe to avoid adding a permanent second calibration
suite.

## Outcomes & retrospective

Planning identified an empty intersection between separating thresholds and
valid defaults with Run 0 fixed. No measurement has been rerun and no policy
has been approved in this plan. Keep this record current at each milestone with
the revision, commands, results, deviations and decision links.

## Revision note

The first draft incorporates independent calibration and verification reviews.
It separates the two rulings and specifies recovery from a failed measurement
before any closure work.
