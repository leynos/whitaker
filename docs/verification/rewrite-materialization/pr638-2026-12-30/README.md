# Rewrite-materialization spike verification evidence for PR 638

This record captures the repair-round evidence for PR 638 on branch
`14-1-1-spike-contract-for-borrow-only-clone-removal`. The approved ExecPlan
[`docs/execplans/14-1-1-spike-contract-for-borrow-only-clone-removal.md`]( ../../../execplans/14-1-1-spike-contract-for-borrow-only-clone-removal.md)
is `Status: COMPLETE` and is a historical document under `AGENTS.md`; later
evidence is recorded here rather than by revising the completed plan.

## Repository state and exact-head note

All evidence below was collected on 2026-12-30 from the repair-round working
tree on the branch above. The repair round was committed as `d6927f7d5`; a
follow-up commit `1dd5ef3e3` cleared the hosted CodeScene findings by
decomposing `main` and `corpus_digest`, splitting `gate_compiler`, merging
duplicated tests, and wrapping string-heavy test helper arguments, after which
the spike gates were re-run on that head. A later assessment of `b2001d117`
raised seven implementation findings (control probe under Polonius, compiler
identity through Cargo, per-invocation isolation, empty corpus refusal,
deadline-bounded stream collection, bounded nested compiler runs, and unused
backend dependencies); those repairs and their gate results are recorded in
"Assessment repair round" below. The evidence therefore describes the committed
head that carries this record, with the caveat that the repository commit and
tree identifiers are only meaningful after the repair commit exists.

## Seeded-fault evidence

Each seeded fault was made as an uncommitted edit, exercised with the focused
test command shown, and reverted from a byte-for-byte backup checked with
`sha256sum -c`. The revert was verified after every run. No proptest regression
file created by a seeded fault was retained: spelling mistakes in seeded-fault
runs must not become committed test data.

### Capture precedence

Fault: in `spikes/rewrite-materialization/crates/spike_contract/src/capture.rs`
(`validate_capture`), `check_file_digest` and `capture.range.validate_in` were
swapped, so a reversed range was reported before a stale file digest.

Command:

```sh
CARGO_TARGET_DIR="$PWD/target/rewrite-spike" cargo nextest run \
  --manifest-path spikes/rewrite-materialization/Cargo.toml --locked \
  --no-tests=fail -p spike_contract \
  -E 'test(a_stale_file_digest_outranks_a_reversed_range) | test(the_highest_precedence_fault_is_reported)'
```

Result: both tests failed. The concrete test reported
`spike.capture.range.invalid` instead of `spike.capture.stale.file`; the
property shrank to `faults = [StaleFile, ReversedRange]`. The property also
printed its generated fault classes in the test's class-coverage assertion; the
deterministic class-coverage test is recorded below.

Transcript: `/tmp/seed-capture-precedence-14-1-1.out` during the repair run.

### No panic on generated offsets

Fault: in `spikes/rewrite-materialization/crates/spike_contract/src/range.rs`
(`ByteRange::slice`), checked `str::get` was replaced with direct indexing
`&source[self.start..self.end]` while validation was ignored.

Command:

```sh
CARGO_TARGET_DIR="$PWD/target/rewrite-spike" cargo nextest run \
  --manifest-path spikes/rewrite-materialization/Cargo.toml --locked \
  --no-tests=fail -p spike_plan -E 'test(generated_offsets_never_panic)'
```

Result: the property panicked with out-of-bounds and non-character-boundary
indices, including `start byte index 18446744073709551615`,
`end byte index 9 is not a char boundary; it is inside '🦀'`, and
`start byte index 5 is not a char boundary; it is inside '🦀'`. The property
also asserted that the domain generated mid-character offsets, so the
boundary-splitting class was present.

### Canonical order: allowing a gap of one

Fault: in `spikes/rewrite-materialization/crates/spike_plan/src/canonical.rs`
(`check_adjacent`), the overlap boundary was changed to
`first.range.end > second.range.start.saturating_add(1)`, allowing
`e_i = s_{i+1} + 1`.

Command:

```sh
CARGO_TARGET_DIR="$PWD/target/rewrite-spike" cargo nextest run \
  --manifest-path spikes/rewrite-materialization/Cargo.toml --locked \
  --no-tests=fail -p spike_plan \
  -E 'test(canonicalization_agrees_with_the_pairwise_oracle) | test(every_plan_of_up_to_three_edits_agrees_with_the_oracle)'
```

Result: the bounded exhaustive oracle test failed on
`[TextEdit { range: ByteRange { start: 0, end: 2 }, replacement: "" },
TextEdit { range: ByteRange { start: 1, end: 1 }, replacement: "x" }]`,
which the oracle rejects and the faulted implementation accepted. The property
`canonicalization_agrees_with_the_pairwise_oracle` passed in this particular
run; the exhaustive test is what caught the fault.

### Canonical order: removing the shared-start rule

Fault: in `check_adjacent`, the shared-start branch was removed so equal starts
fell through to the overlap check.

Command:

```sh
CARGO_TARGET_DIR="$PWD/target/rewrite-spike" cargo nextest run \
  --manifest-path spikes/rewrite-materialization/Cargo.toml --locked \
  --no-tests=fail -p spike_plan \
  -E 'test(canonicalization_agrees_with_the_pairwise_oracle) | \
      test(every_plan_of_up_to_three_edits_agrees_with_the_oracle) | \
      test(a_refused_plan_names_the_oracle_violation) | test(refused_shapes)'
```

Result: four tests failed. `refused_shapes::case_5_shared_start` and
`case_6_shared_start_with_zero_width` reported `spike.plan.edit.overlap` where
`spike.plan.edit.shared_start` was expected; the exhaustive oracle test failed;
and `a_refused_plan_names_the_oracle_violation` shrank to
`edits = [GeneratedEdit { start: 7, end: 7, replacement: "" }, GeneratedEdit
{ start: 7, end: 7, replacement: "" }]`
and reported `spike.plan.edit.no_op` where the oracle expected
`spike.plan.edit.shared_start`. The
`canonicalization_agrees_with_the_pairwise_oracle` property again passed in the
seeded run; the concrete refused-shape cases and the violation-key property
caught the fault.

### Application cursor off by one

Fault: in `spikes/rewrite-materialization/crates/spike_plan/src/apply.rs`
(`apply_file`), `cursor = edit.range.end` became
`cursor = edit.range.end.saturating_add(1)`.

Command:

```sh
CARGO_TARGET_DIR="$PWD/target/rewrite-spike" cargo nextest run \
  --manifest-path spikes/rewrite-materialization/Cargo.toml --locked \
  --no-tests=fail -p spike_plan \
  -E 'test(forward_application_equals_end_to_start) | \
      test(application_preserves_untouched_bytes) | \
      test(every_accepted_plan_applies_and_preserves_untouched_bytes) | \
      test(applies_the_expected_output)'
```

Result: 8 of 11 tests failed, including `case_7_touching_edits` (`Ok("XYf")`
instead of `Ok("XYef")`), `case_5_insertion_at_start`, the exhaustive
application test, the untouched-byte property, and
`forward_application_equals_end_to_start` (which shrank to
`(body, edits) = ("日", [GeneratedEdit { start: 0, end: 0, replacement: "x" }])`).

### Verus adjacency hypothesis

Fault: in `verus/rewrite_edit_plan/model.rs`, `adjacent_disjoint` was weakened
from `first.end <= second.start` to `first.end <= second.start + 1`; the file
was restored and the restored proof re-run.

Command: `make verus-rewrite-edit-plan`.

Result: seeded fault `verification results:: 17 verified, 1 errors`, with
assertion failures at `verus/rewrite_edit_plan/disjoint.rs`; restored
`verification results:: 18 verified, 0 errors`. Full transcripts were kept
during the repair run in
`/tmp/verus-seeded-adjacency-14-1-1-spike-contract-for-borrow-only-clone-removal.out`
and
`/tmp/verus-restored-14-1-1-spike-contract-for-borrow-only-clone-removal.out`.

## Class counts

The class counts are asserted by deterministic, fixed-seed tests rather than
inferred from a property run:

- `spike_contract::capture_precedence::property::the_property_covers_every_fault_class`:
  manually drives `fault_set()` with `TestRunner::deterministic()` for 64 draws
  and asserts that all six fault classes were generated: `StaleSnippet`,
  `StaleFile`, `ReversedRange`, `MacroExpansion`, `UndeclaredRole`, and
  `DuplicateName`.
- `spike_plan::plan_properties::concrete::every_shape_class_is_generated`:
  drives `plan_strategy()` with a deterministic runner for 2,000 draws and
  asserts that all ten shape classes were generated: `EmptyPlan`, `Touching`,
  `ZeroWidth`, `SameStart`, `StrictOverlap`, `OutOfBounds`, `MidCharacter`,
  `NoOp`, `Identity`, and `DuplicateRange`.
- `spike_plan::plan_properties::no_panic::the_no_panic_domain_generates_mid_character_offsets`:
  drives the no-panic strategy for 256 draws and asserts that at least one
  generated offset splits a multi-byte character.

The full spike test gate (below) shows all three tests passing.

## Gate timings and host conditions

The host was not quiet during these runs: the shared compile-admission status
reported `capacity 4, held 4, healthy, caching through sccache` with queued
requests from other worktrees. These durations are therefore not the quiet-host
`make test` timing the completed plan asked a maintainer to investigate; they
are indicative only.

| Gate                                                 | Result                         | Observed time | Notes                                                                             |
| :--------------------------------------------------- | :----------------------------- | ------------: | :-------------------------------------------------------------------------------- |
| `make verus-rewrite-edit-plan`                       | 18 verified, 0 errors          | 2 s           | One `verus` invocation                                                            |
| `make spike-rewrite-check` (format, rustdoc, Clippy) | pass                           | 45 s          | Warm target directory; admission queue was active                                 |
| `make spike-rewrite-test`                            | 300 passed, 0 failed           | 112 s         | Nextest default profile; the 60 s hang test and the real nested compiles dominate |
| `make spike-rewrite-fixtures`                        | pass; four fixtures consistent | 252 s         | Real compiler runs under admission                                                |
| Focused `report_snapshots` run                       | 2 passed                       | <2 s          | Includes the 3-run determinism pipeline and own002 diff                           |

On `1dd5ef3e3` the test count is 300 rather than 302 because the CodeScene
repair folded the two canary-unavailability cases and the two hang/flood cases
into single table-driven tests. The re-run gates on that head were
`make spike-rewrite-check` (format, rustdoc, Clippy; pass),
`make spike-rewrite-test` (300 passed, 0 failed; 112 s),
`make spike-rewrite-fixtures` (pass; four fixtures consistent),
`make check-fmt` and `make spelling` (pass), and the hosted CodeScene check
(pass; six quality gates).

The earlier full local `make spike-rewrite-test` on the unmodified `0567144fa`
head took roughly 82 minutes under heavier admission load. The current
repair-round run took 125 seconds once the spike targets were warm; the
difference is the admission queue and the cached fixture compiles, not a change
in test count. The fixture table and the `compare` report both passed every
gate on the repaired tree:

```plaintext
toolchain: rustc commit 57d06900f (matches every fixture manifest)
probe: control accepted by both profiles; canary nll=rejected{E0499} polonius-next=accepted
bor001-conditional-lookup  before nll=accepted polonius-next=accepted | after nll=rejected{E0499} polonius-next=accepted
bor002-remove-reinsert     before nll=accepted polonius-next=accepted | after nll=accepted polonius-next=accepted
own001-clone-only-borrow   before nll=accepted polonius-next=accepted | after nll=accepted polonius-next=accepted
own002-owned-param         before nll=accepted polonius-next=accepted | after nll=accepted polonius-next=accepted
4 fixtures consistent: declared edits reproduce every expected output byte for byte; no new warnings
```

The fixture edits made during the repair are recorded here because they change
fixture data, not only tests:

- `bor002-remove-reinsert` had a `map_err(CounterError::Parse)` constructor
  pointer where a closure was required; `map_err(|_| CounterError::Parse)`
  compiles under both profiles. Manifest digests and ranges were re-measured.
- `own002-owned-param` had `render_label(name.clone())` reachable from
  `alpha::total` through a `name: &str` parameter; both `before/` and `after/`
  now use `alpha::total(name: String)` and `alpha::total(name.to_owned())` at
  the public wrapper so that the private parameter narrowing, the two
  `item.name` call sites, and the `name` call site all type-check. Manifest
  digests and the `clone_arg.0` range were updated.

## Assessment repair round

The ExecPlan assessment of `b2001d117`
(`14-1-1-execplan-b2001d117-20261230T1634Z`, reply comment `8230292701`) found
seven implementation defects and asked for a budget remeasure and a quiet-host
`make test` overhead measurement. The proof assessment
(`14-1-1-proof-b2001d117-20261230T1634Z`, reply comment `8230365912`) returned
"yes, for the stated sequence model" and named no proof-specific defect. The
repairs made in this round are:

1. **Control under Polonius.** `probe` now compiles the control package under
   `-Zpolonius=next` as well as under the selected NLL flags and requires both
   to be accepted; a control rejection makes the probe `Unavailable` with a
   cause naming the control.
   `a_polonius_control_rejection_makes_the_probe_unavailable` in
   `profile/tests.rs` accepts the canary under Polonius while rejecting the
   control, proving the canary's acceptance alone is not enough.
2. **Compiler identity through Cargo.** `CargoExecutor::compiler_commit` no
   longer reads an inherited `RUSTC` executable. The executor writes the probe
   packages, and the identity query runs `rustc -vV` directly in the same
   scrubbed environment, then parses `commit-hash:`. The round-27 revision ran
   `cargo rustc --offline --quiet --manifest-path <control>/Cargo.toml -- -vV`;
   the round-30 assessment showed that form enters Cargo's compile path and
   writes the control package's `Cargo.lock` and build directories, so the
   direct `rustc -vV` query replaced it (round 31). The round-32 revision
   resolved the compiler from the composition root's `RUSTC`/sibling rules; the
   round-33 repair below binds it to the compiler the scrubbed nested builds
   resolve (`rustc` on `PATH`). The read-only query is verified by
   `the_toolchain_commit_query_writes_nothing` and
   `the_real_rustc_identity_query_writes_nothing` in
   `profile/identity_tests.rs`.
3. **Per-invocation isolation.** A new `profile::Invocation` owns a
   `tempfile::TempDir` under `<target>/runs/invocation-*`; packages, compile
   targets, and backend outcome files are all written under it, and the CLI's
   `compare` and `fixtures` commands each create one. The default target
   directory for a direct invocation with `CARGO_TARGET_DIR` unset is now
   `target/rewrite-spike` (previously `target/`). Unit tests cover disjoint
   invocation directories and the default; `compare_e2e` exercises the CLI path.
4. **Empty corpus refusal.** `load_corpus` returns
   `HarnessError::Inconsistent` when no fixture directory holds a
   `manifest.toml`; `SpikeReport::is_eligible` also requires a non-empty
   fixture list. `an_empty_corpus_is_refused` (loader),
   `an_empty_corpus_can_never_be_eligible` (report), and
   `an_empty_corpus_is_refused_before_a_backend_runs` (`compare_e2e`) cover the
   loader, eligibility, and CLI exit code 2.
5. **Deadline-bounded stream collection.** The bounded runner now shares one
   start-referenced deadline between waiting for the direct child and joining
   both stream-reader threads; readers are detached at expiry rather than
   joined indefinitely.
   `a_descendant_holding_the_pipe_cannot_outlive_the_deadline` spawns
   `/bin/sh -c "(sleep 3) & exit 0"` with a 150 ms deadline and asserts the run
   returns in under two seconds with a deadline diagnostic.
6. **Bounded nested compiler runs.** `cargo check`, `cargo fmt --check`, and
   the compiler-identity call all go through the shared bounded runner with
   `COMPILE_DEADLINE` (one hour). Spawn, deadline, cap, and reader failures
   become `CompileReport::failure` and `classify` reports `Inconclusive` with
   the cause, so a stalled compile is an inconclusive result rather than a hung
   gate. `a_stalled_compile_becomes_an_inconclusive_deadline_outcome` uses a
   fake `cargo` that sleeps past a 50 ms deadline.
7. **Backend dependency list.** `spike_test_backends/Cargo.toml` now depends
   only on `spike_contract`, removing the unused direct `serde` and `rstest`
   entries; `Cargo.lock` was regenerated offline.

Gate results for this round, run sequentially on this working tree while the
shared compile-admission pool was full (`capacity 4, held 4, healthy`):

| Gate                           | Result                          | Observed time |
| :----------------------------- | :------------------------------ | ------------: |
| `make spike-rewrite-check`     | pass                            | 2.5 s         |
| `make spike-rewrite-test`      | 310 passed, 0 failed, 0 skipped | 269.6 s       |
| `make spike-rewrite-fixtures`  | pass; four fixtures consistent  | 340 s         |
| `make verus-rewrite-edit-plan` | 18 verified, 0 errors           | 2.7 s         |

The fixture output is unchanged from the table above, including the Polonius
control acceptance and `bor001`'s `nll=rejected{E0499} polonius-next=accepted`.

### Budget remeasure at this round

Measured against `git merge-base origin/main HEAD` (`bfda74f9f`), excluding the
ExecPlan file and the generated spike `Cargo.lock`, with each file assigned to
the category its `Tolerances` definition names (the two new files
`profile/invocation.rs` and `process_tests.rs` are included). The `Measured`
column counts **net** lines (additions minus deletions), matching the plan's
tolerance definition; `b2001d117` (710 documentation lines) and `b2322714e`
(836) were measured net, and the earlier `f872c623e` documentation figure of
1,152 was an additions figure, corrected here to the net 1,107:

| Category      | Budget | Measured at `b2001d117` | Measured at `b2322714e` | Measured in this round | Status            |
| ------------- | ------ | ----------------------: | ----------------------: | ---------------------: | ----------------- |
| Files         | 120    | 141                     | 143                     | 164                    | **over by 44**    |
| Code          | 6,000  | 18,229                  | 18,809                  | 23,993                 | **over by ~300%** |
| Fixture data  | 1,200  | 1,106                   | 1,106                   | 1,106                  | within budget     |
| Configuration | 450    | 323                     | 319                     | 323                    | within budget     |
| Documentation | 600    | 710                     | 836                     | 1,856                  | over by 1,256     |

**Owner-authorized exception (2027-01-02).** The owner raised the ceilings for
files, code, and documentation to **200 files, 30,000 code net lines, and 3,000
documentation net lines**, and asked for a record of how the budget was spent
and what was done to reduce duplication, NIH, and unnecessary code. Fixture
data (1,200) and configuration (450) are unchanged. The raised ceilings are
recorded in the ExecPlan's `Tolerances` section and in its dated addendum
(D15). The final repaired head measures **167 files, 25,242 code, 1,106 fixture
data, 315 configuration, and 2,524 documentation net** against the raised
ceilings: files within 200, code within 30,000, documentation within 3,000.
(The figure was 2,232 at `f96b3f3c5` before the round-32/round-33 code and
record changes; its earlier 2,179 was measured before the round-31 record text.
The 2,280 figure was the round-32 head before the round-33 identity tests; the
round-33 head measured 2,329, the round-34 head 2,367, the round-35 head 2,408,
the round-36 head 2,465, and the round-37 head 2,524. Each figure is measured
with the same script that counts each round.) The table above preserves the
twenty-seventh-round measurement under the original ceilings for history; the
twenty-ninth-round figures and the reduction record are under "Twenty-ninth
repair round" below.

The `Measured in this round` column is the twenty-seventh-round working-tree
measurement against `bfda74f9f`: 164 files, code 23,993, fixture data 1,106,
configuration 323 and documentation 1,856 net, the last including this record,
measured after the four new fixture files (`loader_entry_open.rs`,
`loader_entry_open_tests.rs`, `loader_identity.rs`, `loader_identity_tests.rs`)
were added to Git's index with intent-to-add. At the twenty-third-round head
`2a97c7214` the figures were 159 files, 22,983 code, 1,106 fixture data, 323
configuration and 1,641 documentation net (`corpus_check_tests.rs`,
`loader_checks.rs`, `loader_tree.rs`, `loader_checks_tests.rs`,
`loader_sources.rs` and `loader_sources_tests.rs` are new files, extracted from
`loader.rs` and `loader_tests.rs` to keep every file under 400 lines, so the
file count rose from 151 to 157). At the tenth-round head `7ce5fcde9` the
figures were 151 files, 20,862 code, 1,106 fixture data, 323 configuration and
1,202 documentation net; at the ninth-round head `8c03c1eba` they were 151
files, 20,748 code, 1,106 fixture data, 323 configuration and 1,179
documentation net.

Code by area: `spike_harness/src` 12,557, `spike_contract/src` 3,327,
`spike_cli/tests` 2,465, `spike_plan/src` 1,418, `spike_plan/tests` 1,061,
Verus 964, `spike_cli/src` 939, `spike_contract/tests` 683,
`spike_test_backends/src` 386, root wiring 136, `spike_harness/tests` 93.
Fixture data: four fixtures 682, insta snapshots 350, test data 58, proptest
regressions 16 (1,106 total). The tolerance overruns are reported, not
absorbed; as the plan requires, they remain an **owner decision** and are not
self-approved by the implementation agent. Documentation grew from 1,107 net at
`f872c623e` and 1,158 net at `d23c4a67f` through the round records added here
and in the spike README, and was already over budget at the previous head. The
twenty-eighth-round working tree, which adds the snapshot-redaction test code
and the developers' guide and record text, measures 164 files, 24,029 code,
1,106 fixture data, 323 configuration and 2,034 documentation net; the
twenty-ninth-round working tree measures 163 files, 23,812 code, 1,106 fixture
data, 315 configuration and 2,034 documentation net after the descriptor-
relative open replaced two platform-specific paths and the unused
`googletest`/`pretty_assertions` dev-dependencies were removed. The table's
`Measured in this round` column remains the twenty-seventh-round measurement.

Historical round measurements at the committed heads (net lines, excluding the
ExecPlan file and the spike `Cargo.lock`): the twelfth-round head `83a074a92`
measured 153 files, code 21,391, fixture data 1,106, configuration 323 and
documentation 1,299; the thirteenth-round head `49a4feacf` measured 155 files,
code 21,820, fixture data 1,106, configuration 323 and documentation 1,338; the
fourteenth-round head `e53947020` measured 155 files, code 21,923, fixture data
1,106, configuration 323 and documentation 1,364; the fifteenth-round head
`04c278922` measured 157 files, code 22,147, fixture data 1,106, configuration
323 and documentation 1,401; the sixteenth-round head `5970aff7c` measured 157
files, code 22,271, fixture data 1,106, configuration 323 and documentation
1,425; the seventeenth-round head `70fc254f1` measured 157 files, code 22,309,
fixture data 1,106, configuration 323 and documentation 1,469; the
eighteenth-round head `1d633645a` measured 157 files, code 22,391, fixture data
1,106, configuration 323 and documentation 1,487; the nineteenth-round head
`c49a63fc0` measured 157 files, code 22,401, fixture data 1,106, configuration
323 and documentation 1,516; the twentieth-round head `832ccd365` measured 157
files, code 22,513, fixture data 1,106, configuration 323 and documentation
1,545; the twenty-first-round head `dd942fa1b` measured 158 files, code 22,689,
fixture data 1,106, configuration 323 and documentation 1,580; the
twenty-second-round head `e327bbbe7` measured 159 files, code 22,809, fixture
data 1,106, configuration 323 and documentation 1,609. The per-round section
figures below were measured in each round's working tree before its own record
edit and are superseded by these committed-head figures.

### Third assessment repair round

The refreshed ExecPlan assessment of `b2322714e`
(`14-1-1-execplan-b2322714e-20261230T2015Z`, reply comment `8233607531`)
confirmed that the earlier seven findings were addressed and raised five
further implementation findings (bounded outcome reading, process-group
termination, immediate stream-cap reporting, retained inconclusive causes, and
exact 100-run evidence), plus the documentation-count discrepancy and the open
quiet-host measurement. The refreshed proof assessment
(`14-1-1-proof-b2322714e-20261230T2015Z`, reply comment `8233688072`) repeated
"yes, for the stated sequence model" and named no proof defect. The repairs
made in this round are:

1. **Bounded outcome-file reading.** `process/mod.rs::read_outcome` rejects a
   non-regular outcome path through `symlink_metadata`, checks the metadata
   length against `OUTCOME_CAP`, and reads through a helper thread with
   `take(OUTCOME_CAP + 1)`, joined under the same start-referenced deadline as
   the child. `a_non_regular_outcome_is_refused_without_blocking` creates a
   FIFO with `mkfifo` and asserts a malformed-outcome refusal without blocking;
   `an_oversized_outcome_file_is_refused` writes a 1.1 MiB outcome and asserts
   the cap diagnostic.
2. **Terminate timed-out compiler descendants.** The bounded runner starts the
   child in its own process group (`CommandExt::process_group(0)`) and kills
   the group through `/bin/kill -s KILL -- -<pid>` (falling back to `kill`) on
   deadline, cap, or reader failure before killing and reaping the child.
   `a_timed_out_command_terminates_its_descendants` runs
   `/bin/sh -c "sleep 30 & echo $! > \"$1\"; wait"` with a 400 ms deadline and
   asserts the recorded descendant pid disappears from `/proc`.
3. **Report stream-cap breaches when they occur.** Reader threads send their
   results over `mpsc` while the parent polls `try_wait`; the runner drains
   delivered results before each poll, so a flood-then-hang is refused as a cap
   breach instead of waiting for the deadline.
   `a_stream_cap_breach_is_reported_before_a_hanging_child_times_out` writes
   well over a 64-byte cap and sleeps for five seconds, then asserts the cap
   refusal arrives before two seconds.
4. **Preserve inconclusive causes.** `gate_determinism` renders an
   inconclusive run as `run {run}: {key}: {error}`, and the formatting gate
   moved to `pipeline/formatting.rs`, keeping the bounded runner's cause in the
   inconclusive detail. `an_inconclusive_determinism_run_keeps_its_cause` and
   the formatting tests under `pipeline/formatting.rs` assert the cause is
   present and that an absent cause reads cleanly.
5. **Reconcile determinism count with the plan.**
   `Determinism::is_evidential` now requires
   `agreed_runs == runs == EVIDENTIAL_RUNS` and `SpikeReport::is_eligible`
   requires `determinism_runs == EVIDENTIAL_RUNS`. The not-evidential note and
   `compare` error now say `exactly 100 required`; the report snapshot and
   `compare_e2e` assertion were refreshed.
   `only_exactly_100_runs_is_evidential`,
   `only_exactly_100_runs_can_make_a_report_eligible`, and
   `a_100_run_agreement_has_no_evidential_note_and_101_does` cover 3, 99, 100,
   and 101.

| Gate                           | Result                          | Observed time |
| :----------------------------- | :------------------------------ | ------------: |
| `make spike-rewrite-check`     | pass                            | 8.6 s         |
| `make spike-rewrite-test`      | 322 passed, 0 failed, 0 skipped | 87.0 s        |
| `make spike-rewrite-fixtures`  | pass; four fixtures consistent  | 7.3 s         |
| `make verus-rewrite-edit-plan` | 18 verified, 0 errors           | ~3 s          |

The third-round working tree also passed `make check-fmt`, `make markdownlint`,
`make nixie`, and `make spelling` (the latter on 175 Markdown files including
the updated spike README); a local `cs delta bfda74f9f --output-format json`
reported no findings after the helper split. The hosted CodeScene check of
`91c0c7213` then failed one critical gate on
`process/bounded.rs::wait_with_streams` ("Bumpy Road Ahead"); commit
`74b4dd237` split the per-iteration poll into `poll_child`. On that head
`make spike-rewrite-check` passed, `make spike-rewrite-test` passed 320 tests
(0 failed, 0 skipped; the count is two lower because the three determinism
evidence tests were folded into one table-driven test), and a local
`cs check process/bounded.rs` reports health 10.00.

## Fourth assessment repair round

The assessment of `91c0c7213` (`14-1-1-execplan-91c0c7213-20261230T2139Z`,
reply comment `8235510440`) returned "Do not treat the ExecPlan as complete
yet" with three findings: check the result of process-group signalling and fall
back on failure, close the outcome-path check-then-open race, and address the
hosted CodeScene failure on `wait_with_streams`. The proof assessment
(`14-1-1-proof-91c0c7213-20261230T2139Z`, reply comment `8235546743`) again
answered "yes, for the stated sequence model" with no proof defect. Commit
`74b4dd237` split the poll loop into `poll_child`, clearing the Bumpy Road
Ahead finding. Commit `b4cef21ce`, amended as `4b2fb67f7`, addresses the
remaining two findings:

1. **Checked process-group signalling.** `process/terminate.rs::signal_group`
   tries `/bin/kill` and then `kill`, checking each exit status so a program
   that starts but fails does not suppress the fallback. When neither succeeds
   the failure is returned as a cleanup diagnostic, which the bounded runner
   attaches to the original failure as `CommandFailure::Cleanup` and
   `HarnessError::Cleanup` (`spike.harness.process.cleanup`); the direct child
   is still killed and reaped.
   `a_failing_signal_program_falls_back_to_the_next` uses fake signal scripts
   to prove the fallback runs and clears the warning, and
   `an_unsuccessful_signal_is_reported` asserts the diagnostic names the group
   and both failures.
2. **No-follow, non-blocking outcome open.** `process/outcome.rs` opens the
   outcome once with `O_NOFOLLOW | O_NONBLOCK` on Unix (via a target-gated
   `libc` dependency), treats `ELOOP` as a non-regular refusal, validates the
   opened descriptor's metadata as a regular file within `OUTCOME_CAP`, and
   reads at most `OUTCOME_CAP + 1` bytes on a helper thread joined against the
   shared deadline. A symlink, FIFO, or path swapped after the backend exits
   can no longer redirect or block the read.
   `opening_a_symlink_outcome_is_refused_without_following_it`,
   `opening_a_fifo_outcome_does_not_block`, and
   `a_path_swapped_to_a_symlink_is_never_followed` cover the static and racing
   cases. The `libc` dependency was not in the ExecPlan's authorized list; the
   fifth round below replaces it with the authorized `cap-std` before this
   repair is proposed for merge.
3. **Hosted CodeScene failure.** As recorded above, `74b4dd237` split the
   `wait_with_streams` loop; local `cs check` reports 10.00 for `bounded.rs`,
   and the hosted CodeScene check on `524bba808` passed
   (<https://codescene.io/projects/71836/delta/results/9131843>).

| Gate                           | Result                          | Observed time |
| :----------------------------- | :------------------------------ | ------------: |
| `make spike-rewrite-check`     | pass                            | ~6 s          |
| `make spike-rewrite-test`      | 325 passed, 0 failed, 0 skipped | 139.8 s       |
| `make spike-rewrite-fixtures`  | pass; four fixtures consistent  | 7.3 s         |
| `make verus-rewrite-edit-plan` | 18 verified, 0 errors           | ~3 s          |

A local `cs delta bfda74f9f --output-format json` reports no findings on this
round; `make check-fmt`, `make markdownlint`, and `make spelling` pass. The
owner decision on the tolerance overrun and the quiet-host `make test`
measurement remain open.

## Fifth repair round: authorized outcome dependency

The ExecPlan's `Tolerances` section authorizes only the dependencies listed in
`Interfaces and dependencies`; `libc` (added in `4b2fb67f7`) and `rustix` were
not on that list. The fifth round removes both from the spike manifests and
`Cargo.lock` and re-implements the no-follow, non-blocking outcome open with
the already-authorized `cap-std` crate:

- `process/outcome.rs::open_outcome` opens the parent directory as a
  `cap_std::fs::Dir` capability, inspects the outcome name with
  `Dir::symlink_metadata` (no symlink following), refuses anything that is not
  a regular file, and opens the file relative to that capability with the
  `cap-std` non-blocking flag exposed by `_cap_fs_ext_nonblock`.
- `open_inspected` validates the opened descriptor's device and inode against
  the inspected metadata; `cap-std` resolves relative symlinks within the
  sandbox and reports escaping or looping symlinks as refusal errors, which
  `is_escape_refusal` maps to `OutcomeFailure::NotRegular`. A path swapped
  between the inspection and the open to a symlink or a FIFO is therefore
  refused without redirecting or blocking the read.
- Tests: `a_relative_symlink_after_inspection_is_refused_as_non_regular` and
  `a_fifo_after_inspection_is_refused_without_blocking` make the race
  deterministic by swapping the path between `symlink_metadata` and
  `open_inspected`; the earlier symlink, FIFO, and path-swap tests remain.

The spike manifests are back to the authorized dependency set, and the
`Cargo.lock` entry for `spike_harness` no longer lists `libc` as a direct
dependency; `libc` and `rustix` remain present as transitive packages of the
authorized `cap-std` graph. No dependency escalation is needed because the
final tree uses only authorized dependencies. The spike README's
process-protocol paragraph now describes the `cap-std` open.

## Sixth repair round: bounded signalling and target-specific dependency guard

The assessment of `4b2fb67f7` (`14-1-1-execplan-4b2fb67f7-20261230T2320Z`,
reply comment `8236503678`) raised three findings; the proof assessment
(`14-1-1-proof-4b2fb67f7-20261230T2320Z`, reply comment `8236536929`) answered
"Yes. The proof supports the stated sequence model" with no proof defect. The
sixth round addresses the two remaining implementation findings:

1. **Bound the signalling operation.** `process/terminate.rs::run_kill` now
   spawns each signal program in its own process group and polls it against
   `SIGNAL_TIMEOUT` (five seconds); a program that does not exit is terminated
   through `terminate` and reported as a failed attempt, so the fallback is
   tried and `terminate` always reaches `child.kill()` and `child.wait()`.
   `a_stalled_signal_program_is_bounded_and_killed` proves a stalled signal
   script is killed and reaped within the bound, and
   `a_stalled_signal_program_cannot_hold_up_cleanup` runs the bounded runner
   with `/bin/kill` failing and a stalling `kill` on `PATH`, asserting the
   runner returns within the signal budget and its direct child is reaped.
2. **Include target-specific dependencies in the graph guard.** The new `libc`
   dependency was already removed in the fifth round, which replaced it with
   the authorized `cap-std`; `dependency_rule.rs` now reads dependency tables
   under every `[target.<cfg>]` table as well as the top-level ones. The new
   `a_target_specific_dependency_is_inspected` test parses a manifest with
   `spike_plan`, `ast-grep-core`, and `ra_ap_syntax` under target tables and
   checks both the backend-reach rule and the candidate-library check see them.

The sequential gate chain on the fifth-round head `00d732edf` completed after
the sixth-round edits began and covers the `cap-std` outcome open plus the
fourth-round process runner, not the sixth-round signalling bound and
dependency-guard edits; those edits are covered by the targeted runs named
below and were re-gated before the sixth-round commit.

| Gate                           | Result                          | Observed time |
| :----------------------------- | :------------------------------ | ------------: |
| `make spike-rewrite-check`     | pass                            | ~5 min        |
| `make spike-rewrite-test`      | 327 passed, 0 failed, 0 skipped | 37.5 min      |
| `make spike-rewrite-fixtures`  | pass; four fixtures consistent  | 40+ min       |
| `make verus-rewrite-edit-plan` | 18 verified, 0 errors           | 2.7 s         |

The long durations reflect compile-admission queueing
(`capacity 4, held 4, healthy`), not the spike's own runtime. Targeted
`cargo test -p spike_harness` runs of the new terminate and cleanup tests and
`cargo test -p spike_cli --test dependency_rule` (10 passed) also passed. Local
`cs check` reports 10.00 for each changed file and
`cs delta bfda74f9f --output-format json` reports no findings; `make check-fmt`,
`make markdownlint`, `make spelling`, and `make nixie` pass.

## Seventh repair round: non-recursive signalling, no-follow re-inspection and dependency aliases

The assessment of `087760a72` (`14-1-1-execplan-087760a72-20261231T0040Z`,
reply comment `8239648218`) raised three further findings; the proof assessment
(`14-1-1-proof-087760a72-20261231T0040Z`, reply comment `8239670231`) again
answered "Yes. The proof supports the stated sequence model" with no proof
defect.

1. **Non-recursive cleanup of a stalled signal program.**
   `process/terminate.rs` no longer calls `terminate` when a signal program
   times out; `kill_signal_program` sends one raw `/bin/kill -s KILL -- -<pid>`
   to the stalled program's own process group and then calls `child.kill()` and
   `child.wait()`, so the fallback program can never recurse into another
   signalling sequence. `raw_kill_group` bounds its own `/bin/kill` wait too.
   The runner test was replaced by `terminate_with_timeout`, a test seam that
   injects both signal programs directly (a failing program and a stalling
   program) so the host's `/bin/kill` and `PATH` do not decide the case;
   `a_stalled_fallback_signal_program_is_bounded_without_recursion` proves the
   two-attempt sequence returns within the bound and reaps the stalled program,
   and `a_stalled_signal_program_cannot_hold_up_cleanup` proves the direct
   child is still killed and reaped.
2. **Same-inode symlink swap after inspection.** `cap-std` resolves an
   in-directory relative symlink during `open_with`, so comparing only the
   opened descriptor's device and inode cannot by itself prove the final path
   was not a symlink. `open_inspected` now re-inspects the name after the open
   through `still_same_file`, requiring the name to still be a regular file
   with the inspected device and inode; a swap that renames the inspected file
   and links the old name to it is therefore refused. The deterministic test
   `a_symlink_to_the_renamed_inspected_file_is_refused` covers exactly that
   case, and the reader's documentation states the remaining bound: a swap
   after the re-inspection cannot redirect the already-open descriptor.
3. **Dependency aliases and workspace inheritance.**
   `dependency_rule.rs::dependencies` now resolves each dependency entry to its
   real package name: `package = "..."` renames it, and `workspace = true`
   inherits from `[workspace.dependencies]` (including that entry's own
   `package` rename). `a_dependency_alias_is_resolved_to_its_package` checks
   top-level and target-specific aliases, including an inherited alias, against
   both the backend-reach rule and the candidate-library check. To keep every
   source file under 400 lines, the workspace-isolation tests moved to
   `spike_cli/tests/workspace_isolation.rs` and the dependency graph helpers
   were factored out.

The `outcome` module was split into `process/outcome/mod.rs` and
`process/outcome/tests.rs` for the same 400-line limit, with no behaviour
change. Local `cs check` reports 10.00 for each changed file and
`cs delta bfda74f9f --output-format json` reports no findings.

## Eighth repair round: compile-matrix validation, helper cleanup and budget reconciliation

The assessment of `f872c623e` (`14-1-1-execplan-f872c623e-20261231T0240Z`,
reply comment `8242116179`) raised three findings; the proof assessment
(`14-1-1-proof-f872c623e-20261231T0240Z`, reply comment `8242055693`) again
answered "Yes. The proof supports the stated sequence model" with no proof
defect.

1. **Success fixtures must declare a complete compile matrix.**
   `fixture/manifest/builders.rs::parse_manifest` now calls
   `validate_compile_expectations`: every `kind = "success"` fixture must
   declare exactly one `[[expect.compiles]]` entry for each of `nll` and
   `polonius-next` and each of `before` and `after`, and no entry may name an
   unknown profile or side. A missing or duplicated entry is refused as
   `spike.harness.manifest.construct` before any compiler gate can run, so the
   compiler and warning gates can no longer pass without compiling a fixture.
   `a_success_fixture_without_a_complete_compile_matrix_is_refused` covers a
   partial matrix and an empty matrix; the manifest, loader and snapshot test
   fixtures now carry complete matrices.
2. **Report failure to terminate a signal helper's group.**
   `process/terminate/mod.rs::kill_signal_program` returns the raw group-signal
   result instead of discarding it; `run_kill` attaches it to the stalled
   program's failure diagnostic (`cleanup failed: ...`), while the direct
   helper process is still killed and reaped. The cleanup remains
   non-recursive; the injectable `kill_signal_program_with` seam lets
   `a_stalled_helper_with_a_descendant_reports_failed_group_cleanup` prove the
   failed group signal is reported and the direct helper is reaped. The
   `terminate` module moved to `terminate/mod.rs` plus `terminate/tests.rs` and
   `compile_matrix_problems` was extracted, keeping every file under 400 lines
   and CodeScene health at 10.00.
3. **Reconcile the budget record with the assessed commit.**
   The tolerance definition measures **net** lines
   (`additions minus deletions`, excluding the ExecPlan file; the spike
   `Cargo.lock` is excluded from the category counts). At `f872c623e` the net
   documentation count is 1,107, not the 1,152 additions figure previously
   recorded. The budget table now records the net figures measured with the
   plan's command form: 150 files (over by 30), code 20,393 (over by ~240%),
   fixture data 1,106, configuration 323, documentation 1,107 (over by 507) at
   `f872c623e`. The eighth-round working tree measures 151 files, code 20,670,
   fixture data 1,106, configuration 323 and documentation 1,156 net before
   this record's final edit; the count is remeasured when the round is
   committed.

## Ninth repair round: preserving helper cleanup failures across a fallback

The assessment of `d23c4a67f` (`14-1-1-execplan-d23c4a67f-20261231T0350Z`,
reply comment `8243526532`) found one remaining defect:
`terminate/mod.rs::signal_group_with_timeout` returned `None` as soon as a
later signal program succeeded, discarding an earlier stalled helper's
`cleanup failed` diagnostic. It also reconciled the budget figures for
`d23c4a67f` at 151 files, 20,670 net code lines and 1,158 net documentation
lines. The proof assessment (`14-1-1-proof-d23c4a67f-20261231T0350Z`, reply
comment `8243574571`) again answered "Yes. The proof supports the stated
sequence model" with no proof defect.

`signal_group_with_timeout` now collects helper-group cleanup failures across
all signal programs and reports them independently of whether the original
group was eventually signalled, via `signal_group_with` and
`cleanup_failure_of`.
`a_helper_cleanup_failure_is_kept_when_the_fallback_succeeds` injects a stalled
helper whose cleanup fails and a real successful fallback and asserts the
helper cleanup failure is still reported. The compile-matrix repair was
confirmed as addressing the previous false-pass case.

## Tenth repair round: TOML-aware multi-line string detection

The assessment of `8c03c1eba` (`14-1-1-execplan-8c03c1eba-20261231T0630Z`,
reply comment `8246327489`) found one remaining defect:
`reject_multiline_strings` split each manifest line at the first `#`, so a
quoted `#` (`codes = ["#", """..."""]`) hid the multi-line delimiter that
followed it. The proof assessment of the same head
(`14-1-1-proof-8c03c1eba-20261231T0630Z`, reply comment `8246350095`) found no
proof defect.

`reject_multiline_strings` now delegates to `line_opening_multiline_string`,
which carries TOML single-line string state across lines: a `#` inside a basic
or literal string is ignored, escaped quotes do not close a basic string, and a
triple delimiter is reported with its line whether it opens the string or
follows a quoted string. A `#` inside a multi-line string cannot hide the
delimiter either, because the opening delimiter is reported first. New tests
cover a quoted `#` before a basic delimiter, a `#` on a multi-line string's
first line, literal strings, escaped quotes and a literal triple delimiter.
File size remains under 400 lines and CodeScene health is 10.00 for both files;
`make spike-rewrite-check` is re-run before this round is committed.

## Eleventh repair round: fixture identifiers, complete `after/` maps and declared files

The assessment of `7ce5fcde9` (`14-1-1-execplan-7ce5fcde9-20261231T0900Z`,
reply comment `8249482945`) confirmed the TOML-aware scanner and raised three
further findings in fixture loading and the corpus check. The proof assessment
(`14-1-1-proof-7ce5fcde9-20261231T0900Z`, reply comment `8249510743`) found no
proof defect.

1. **Validate fixture identifiers before using them as paths.**
   `fixture/loader.rs::load_fixture` now calls `check_fixture_identifier`,
   which refuses a manifest whose `fixture` value is not one safe path
   component (empty, leading `.`, `/`, `\`, `:`, NUL or whitespace) or that
   differs from the directory it was loaded from. The identifier names a
   package directory in the compiler workspace, so a traversing or absolute
   value could otherwise direct a removal outside the temporary run directory.
   New tests `a_fixture_identifier_must_match_its_directory` (traversing and
   mismatched values) and
   `a_traversing_identifier_is_refused_and_keeps_a_sentinel_outside_the_run`
   cover the refusal and prove a sentinel directory outside the run directory
   is untouched.
2. **Compare both sides of the `after/` file set.**
   `fixture/corpus_check.rs::compare_after` now calls
   `check_after_paths_match`, which reports a path that `after/` holds or that
   the applied tree holds and `after/` omits, before the byte comparison. The
   new `corpus_check_tests.rs` regression
   `an_after_tree_that_omits_an_unedited_file_is_refused` removes `src/beta.rs`
   from a copied `own002-owned-param` `after/` tree and asserts the check
   refuses it naming the omitted file.
3. **Reject source files that the manifest does not declare.**
   `fixture/loader.rs::load_fixture` now calls `check_no_undeclared_files` after
   `check_declared_files`, refusing any file in `before/` absent from the
   manifest's `files` table so an undeclared `build.rs` or module cannot reach
   the compiler unverified. The parameterized
   `an_undeclared_fixture_file_is_refused` covers `build.rs` and
   `src/extra.rs`; the loader test corpus now declares `Cargo.toml` like the
   primary fixtures.

The loader, corpus check and test files stay under 400 lines and CodeScene
health is 10.00 for each changed file. Budget remeasure at the eleventh-round
working tree (net lines, excluding the ExecPlan file and the spike
`Cargo.lock`): 152 files, code 21,230, fixture data 1,106, configuration 323
and documentation 1,299 net, the last including this record.

## Twelfth repair round: fixture confinement, dependency boundary and cache identity

The assessment of `0296d2af5` (`14-1-1-execplan-0296d2af5-20261231T1110Z`,
reply comment `8252338447`) confirmed the identifier, `after/`-map and
undeclared-file repairs and raised three further findings. The proof assessment
of the same head (`14-1-1-proof-0296d2af5-20261231T1110Z`, reply comment
`8252381330`) again answered "Yes. The proof supports the stated sequence
model" with no proof defect.

1. **Confine fixture reads to the intended source tree.**
   `fixture/loader.rs` now opens the manifest and each `before/`/`after/` tree
   root once through a `cap_std::fs_utf8::Dir` capability and traverses
   descendants only through `Dir::open_dir`, `Dir::symlink_metadata` and
   `Dir::read_to_string` relative to that capability. Every entry is inspected
   without following links, and a symbolic link (file or directory) is refused
   with `spike.harness.fixture.inconsistent` before it is opened; a fixture's
   manifest is opened through its parent capability and refused if it is a
   symlink. The intentional `sources` reuse still resolves a relative path
   under the fixture's own directory. The parameterized
   `symlinks_pointing_outside_the_source_tree_are_refused` covers file and
   directory symlinks pointing outside the fixture tree.
2. **Enforce the fixture dependency boundary.**
   `fixture/loader_checks.rs::check_dependency_free` runs in `load_fixture`
   over both `before/Cargo.toml` and `after/Cargo.toml` (when present) and
   refuses any non-empty `dependencies`, `dev-dependencies`,
   `build-dependencies` or `[target.*.…]` dependency table, reporting the
   table. Offline Cargo does not stop a local path dependency or build script,
   so this check precedes every compiler invocation.
   `a_fixture_manifest_with_dependencies_is_refused` covers ordinary, path,
   build, dev and target-specific dependencies, and
   `an_after_tree_manifest_with_dependencies_is_refused` covers the after
   manifest. The fixture loader tests use a bare `Cargo.toml` like the primary
   fixtures, and the checks live in `loader_checks.rs` to keep both loader
   files under 400 lines.
3. **Include package identity in the compiler cache key.**
   `profile/executor.rs::cache_key` now keys the compiler cache on
   `(package, flags, sources_digest)` because `write_sources` renames the
   manifest to the package name, so identical sources under two package names
   can compile differently (`env!("CARGO_PKG_NAME")`).
   `identical_sources_under_two_package_names_are_not_cached_together` checks
   the key and `identical_sources_under_two_package_names_compile_separately`
   drives a fake `cargo` that fails only for the second package name, proving
   the second compile is not served from the first package's cache.

CodeScene health is 10.00 for every changed file; all files stay under 400
lines. Budget remeasure at the twelfth-round working tree (net lines, excluding
the ExecPlan file and the spike `Cargo.lock`): 157 files, code 22,147, fixture
data 1,106, configuration 323 and documentation 1,400 net including this
record, matching the budget table.

## Thirteenth repair round: side-root confinement, legacy tables and edition

The ExecPlan assessment of `83a074a92`
(`14-1-1-execplan-83a074a92-20261231T1230Z`, reply comment `8254028427`)
confirmed the package-identity cache repair and raised two findings; the proof
assessment (`14-1-1-proof-83a074a92-20261231T1230Z`, reply comment
`8254029195`) again found no proof defect. The repairs are in this round's
working tree:

1. **Confine root selection before opening a tree.** `fixture/loader_tree.rs`
   opens the fixture directory through a corpus capability after
   `symlink_metadata` refuses a symlinked fixture, and `read_side` refuses a
   symlinked `before/` or `after/` root before opening it. `load_fixture` now
   validates the requested identifier before any path is built. A manifest's
   `sources` target must be a relative path to another real fixture directory
   (lexically normalized, canonicalized without change, a directory, holding a
   regular `manifest.toml` whose identifier matches the directory); otherwise
   `open_source_fixture` refuses it. The parameterized
   `a_symlinked_side_root_is_refused` covers symlinked `before/` and `after/`
   roots and `an_unauthorized_sources_target_is_refused` covers an outside
   target.
2. **Refuse legacy Cargo dependency table names and enforce edition 2024.**
   `DEPENDENCY_SECTIONS` now includes `dev_dependencies` and
   `build_dependencies` for top-level and `[target.*]` tables, and
   `package_declarations` also refuses any `package.edition` other than 2024
   (including unset). `a_fixture_manifest_with_dependencies_is_refused` adds
   both legacy spellings and
   `a_fixture_manifest_without_edition_2024_is_refused` covers edition 2021 and
   an unset edition. The dependency and edition checks and their tests moved to
   `loader_checks.rs` and `loader_checks_tests.rs`; the loader tests now
   declare edition 2024.

CodeScene health is 10.00 for every changed file; all files stay under 400
lines. Budget remeasure at the thirteenth-round working tree (net lines,
excluding the ExecPlan file and the spike `Cargo.lock`): 155 files, code
21,820, fixture data 1,106, configuration 323 and documentation 1,364 net
including this round's record.

## Fourteenth repair round: authorized `sources` roots

The ExecPlan assessment of `49a4feacf`
(`14-1-1-execplan-49a4feacf-20261231T1400Z`, reply comment `8255532790`)
confirmed the legacy dependency-table and edition repairs and raised one
finding; the proof assessment (`14-1-1-proof-49a4feacf-20261231T1400Z`, reply
comment `8255563413`) again answered "Yes. The proof supports the stated
sequence model". `loader_checks::authorized_source_target` now requires a
manifest `sources` target to be a direct child of an authorized fixture root:
the requesting corpus root or the spike's primary `fixtures/` directory (the
explicit authorization that preserves the `tests/data/own001-stale-snippet` ->
`fixtures/own001-clone-only-borrow` reuse). The target must be a relative path,
resolve without symbolic links, differ from the requesting fixture, be a
directory, and lie directly under one of those roots, independently of the
target's own manifest. `an_outside_fixture_shaped_sources_target_is_refused`
covers a matching-manifest directory outside the authorized roots and
`a_cross_root_sources_target_in_the_primary_fixtures_is_permitted` covers the
permitted cross-root reuse; both live with the other loader checks tests in
`loader_checks_tests.rs`.

CodeScene health is 10.00 for every changed file; all files stay under 400
lines. Budget remeasure at the fourteenth-round working tree (net lines,
excluding the ExecPlan file and the spike `Cargo.lock`): 155 files, code
21,923, fixture data 1,106, configuration 323 and documentation 1,364 net
including this round's record.

## Fifteenth repair round: race-safe `sources` opening and owned test directory

The ExecPlan assessment of `e53947020`
(`14-1-1-execplan-e53947020-20261231T1500Z`, reply comment `8256528694`)
confirmed the authorized roots and raised two findings; the proof assessment
(`14-1-1-proof-e53947020-20261231T1500Z`, reply comment `8256616586`) again
answered "Yes. The proof supports the stated sequence model". The repairs are
in this round's working tree:

1. **Keep authorization valid through the open.** `loader_sources.rs` is the
   new home of the `sources` policy: `authorized_source_target` resolves the
   relative path beneath an authorized root (the requesting corpus root or the
   primary `fixtures/` directory) and returns a `SourceTarget` naming one entry
   under the canonicalized root; `open_source_fixture` opens that root through a
   `cap_std` capability, inspects the entry with `symlink_metadata`, opens it
   with `Dir::open_dir` relative to the root capability, and requires the
   inspected entry, the opened directory metadata and the entry name after the
   open to describe the same directory (device and inode on Unix). A target
   swapped for a symlink or a different directory between inspection and open
   is refused. Deterministic tests
   `a_target_swapped_after_inspection_is_refused` and
   `a_directory_replaced_after_inspection_is_refused` exercise the
   `inspect_target`/`open_inspected` seam.
2. **Keep the outside-target test inside an owned directory.**
   `an_outside_fixture_shaped_sources_target_is_refused` builds both the corpus
   and the outside fixture under one outer `TempDir` through
   `copy_corpus_fixture`, so parallel runs cannot collide and cleanup removes
   everything.

`loader_sources.rs` and `loader_sources_tests.rs` keep every fixture file under
400 lines. CodeScene health is 10.00 for every changed file. Budget remeasure
at the fifteenth-round working tree (net lines, excluding the ExecPlan file and
the spike `Cargo.lock`): 157 files, code 22,147, fixture data 1,106,
configuration 323 and documentation 1,400 net including this record, matching
the budget table.

## Sixteenth repair round: retained authorized root capability

The ExecPlan assessment of `04c278922`
(`14-1-1-execplan-04c278922-20261231T1600Z`, reply comment `8257647550`)
confirmed the target-entry and test-directory repairs and raised one finding;
the proof assessment (`14-1-1-proof-04c278922-20261231T1600Z`, reply comment
`8257586503`) again answered "Yes. The proof supports the stated sequence
model". `loader_tree.rs::open_authorized_root` now inspects the authorized root
without following links, opens it as a capability, verifies the inspected
entry, opened directory and re-inspected path are the same directory, and
`authorized_source_target` returns that retained capability in `SourceTarget`;
`open_source_fixture` opens the target entry relative to the retained root
capability rather than re-opening the root path with ambient authority.
`a_root_swapped_after_authorization_is_refused` swaps the root for a symlink
after authorization and asserts `verify_root_dir` refuses it while the retained
capability still refers to the authorized root. The permitted cross-root reuse
is unchanged.

CodeScene health is 10.00 for every changed file; all files stay under 400
lines. Budget remeasure at the sixteenth-round working tree (net lines,
excluding the ExecPlan file and the spike `Cargo.lock`): 157 files, code
22,271, fixture data 1,106, configuration 323 and documentation 1,425 net
including this round's record, matching the budget table.

## Seventeenth repair round: bind authorization to a captured root identity

The ExecPlan assessment of `5970aff7c`
(`14-1-1-execplan-5970aff7c-20261231T1700Z`, reply comment `8258843069`)
confirmed the retained root capability and raised two findings; the proof
assessment (`14-1-1-proof-5970aff7c-20261231T1700Z`, reply comment
`8258905429`) again answered "Yes. The proof supports the stated sequence
model". The repairs are in this round's working tree:

1. **Bind root authorization to a captured identity.** `loader_tree.rs`
   captures `RootIdentity` (device and inode on Unix) at authorization time via
   `capture_root_identity`; `open_authorized_root` opens the root capability and
   `verify_root_identity` requires the opened capability and the path
   re-inspected after the open to match that captured identity, so a
   replacement of the root or its ancestor before the initial open is refused.
   `a_root_swapped_before_the_initial_open_is_refused` exercises that window,
   and `a_root_swapped_after_authorization_is_refused` keeps the post-open swap
   check. The intentional primary-fixture reuse is unchanged.
2. **Correct the verification record's measurements.** The budget table now
   records the sixteenth-round committed-head measurement (code 22,271,
   `spike_harness/src` 10,835), labels the current column with its revision,
   and lists committed-head figures for the twelfth- through fifteenth-round
   heads; per-round section figures are identified as working-tree measurements
   superseded by those committed-head figures.

The target change tests are parameterized as
`a_target_changed_after_inspection_is_refused` (symlink swap and directory
replacement). CodeScene health is 10.00 for every changed file; all files stay
under 400 lines. Budget figures are recorded in the budget table.

## Eighteenth repair round: retained authorized roots before target selection

The ExecPlan assessment of `70fc254f1`
(`14-1-1-execplan-70fc254f1-20261231T1800Z`, reply comment `8259751623`)
confirmed the post-capture identity checks and raised one finding; the proof
assessment (`14-1-1-proof-70fc254f1-20261231T1800Z`, reply comment
`8259797765`) again answered "Yes. The proof supports the stated sequence
model". `loader_sources.rs` now captures each candidate root's identity and
opens its capability (`open_authorized_roots`, `finish_authorized_root`) before
target selection; `verify_root_identity_at` requires the canonical path to keep
the captured identity, and `select_authorized_root` chooses among the retained
`AuthorizedRoot` capabilities, so a root replaced between selection and
identity capture is refused. `a_root_replaced_after_capture_is_refused`
parameterizes the before-initial-open and before-canonical-selection windows.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Nineteenth repair round: capture root identity from the opened capability

The ExecPlan assessment of `1d633645a`
(`14-1-1-execplan-1d633645a-20261231T1900Z`, reply comment `8260756948`) raised
one finding: `capture_root_identity` recorded device and inode from the path
before the root was opened, so a directory removed and recreated in that window
could reuse the inode and satisfy the checks. The full test run reproduced the
failure in `a_root_replaced_after_capture_is_refused`. The proof assessment
(`14-1-1-proof-1d633645a-20261231T1900Z`, reply comment `8260814326`) again
answered "Yes. The proof supports the stated sequence model".

`open_authorized_root` in `loader_tree.rs` now opens the root capability first
and captures `RootIdentity` from the opened directory's own metadata;
`finish_authorized_root` in `loader_sources.rs` resolves the canonical path
while that capability stays open, and `verify_root_identity_at` requires the
path to match the identity retained from the capability. The capability is
retained through selection and target opening, so the authorized directory's
identity cannot be released and reused. `a_root_replaced_after_open_is_refused`
parameterizes symlink swap, replacement by a directory created while the root
still existed, and remove-and-recreate at the same path. The last case is the
identity-reuse scenario; retaining the open capability makes the replacement's
identity deterministically distinct.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twentieth repair round: retain the requesting corpus root through source resolution

The ExecPlan assessment of `c49a63fc0`
(`14-1-1-execplan-c49a63fc0-20261231T2015Z`, reply comment `8261344196`) raised
one finding: `load_fixture` opened the requesting fixture through the corpus
root by path, and `authorized_source_target` then reopened the corpus root by
path, so replacing the corpus root between the two opens could substitute a
different real directory. The proof assessment
(`14-1-1-proof-c49a63fc0-20261231T2015Z`, reply comment `8261400145`) again
answered "Yes. The proof supports the stated sequence model".

`load_fixture` now opens the corpus root once with `open_corpus`, which
captures the root identity from the opened capability, and opens the requesting
fixture through that capability. The identity is passed to
`open_source_fixture` through `RetainedCorpus`; `open_authorized_roots` reopens
the corpus root and refuses it unless the reopened capability keeps the
retained identity, so a corpus root replaced between the fixture open and
source resolution is refused rather than read as the same root. `open_fixture`
is now capability-relative, and `load_before`/`load_after` share the
`open_fixture_paths` helper.
`a_corpus_root_replaced_before_source_resolution_is_refused` replaces the
corpus root after the requesting fixture opens and asserts both the refusal and
that the retained capability still works.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-first repair round: one corpus capability, race-safe side and target opens

The ExecPlan assessment of `832ccd365`
(`14-1-1-execplan-832ccd365-20261231T2115Z`, reply comment `8262554179`) raised
three findings; the proof assessment (`14-1-1-proof-832ccd365-20261231T2115Z`,
reply comment `8262575252`) again answered "Yes. The proof supports the stated
sequence model".

1. **One corpus identity for the whole corpus load.** `load_corpus` now opens
   the corpus root once and passes that capability and identity to each fixture
   load through `load_fixture_in`; `load_fixture_in` also verifies the corpus
   path still has the retained identity before opening the fixture, and listing
   tests the manifest entry through the retained capability.
   `a_corpus_replaced_between_fixture_loads_is_refused` replaces the corpus
   root between two fixture loads and asserts the refusal while the retained
   capability still works.
2. **Race-safe side-root opening.** A new `loader_entry` module opens an entry
   through the parent capability, retains the opened directory, and verifies
   the entry name still refers to that capability (so a name swapped to a
   relative symbolic link between inspection and opening is refused, and a
   replacement directory cannot reuse the inspected inode). `open_side` uses
   `open_entry_directory`.
   `a_side_root_swapped_to_an_in_directory_symlink_is_refused` covers the swap.
3. **Retained inspected target.** `inspect_target` now opens and retains the
   target capability through the shared entry helper and
   `open_authorized_target` verifies the name against that retained capability.
   `a_target_changed_after_inspection_is_refused` adds the recreated-directory
   case and uses a relative in-directory symlink swap and a pre-existing
   replacement directory.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-second repair round: bind entry inspection to the opened directory

The ExecPlan assessment of `dd942fa1b`
(`14-1-1-execplan-dd942fa1b-20261231T2215Z`, reply comment `8263158398`) raised
two findings: the entry helper compared the opened directory only with the
current name, not with the initially inspected entry; and `open_fixture`
inspected then opened without an identity check. The proof assessment
(`14-1-1-proof-dd942fa1b-20261231T2215Z`, reply comment `8263190450`) again
answered "Yes. The proof supports the stated sequence model".

The fix removes the inspection-to-open window instead of trying to compare
across it: `open_entry_candidate` opens the entry through the parent capability
with no prior metadata inspection, so the open itself is the authoritative
inspection, and `verify_entry_name` then requires the name to still be a
non-symlink directory with the opened capability's identity. A name that is a
symlink at open time is refused (the failed open is classified by inspecting
the symlink only on failure), and a name changed after the open is refused by
the identity comparison, which the retained capability protects from inode
reuse. `open_fixture` now opens through `open_entry_directory`, so the
requesting fixture open uses the same path. `loader_entry_tests.rs` covers a
symlink present at open (including a self-referencing loop) and a name changed
after the open to a sibling symlink, a self symlink, a pre-existing replacement
directory, or a recreated directory.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table;
`loader_entry_tests.rs` is the 159th file.

## Twenty-third repair round: no-follow entry opens and regular-file reads

The ExecPlan assessment of `36db74b40`
(`14-1-1-execplan-36db74b40-20261231T2315Z`, reply comment `8263900659`) raised
two findings: `cap-std` 4.0.3's `open_dir` can follow an in-directory relative
symbolic link, so a transient symlink at the name could be traversed before
verification; and descendant reads (`collect_files`, `read_manifest_text`)
inspected then opened separately, and a FIFO named like a fixture file could
block the loader. The proof assessment
(`14-1-1-proof-36db74b40-20261231T2315Z`, reply comment `8263959617`) again
answered "Yes. The proof supports the stated sequence model".

`open_entry_candidate` now opens the entry with `OpenOptionsExt::custom_flags`
carrying `O_NOFOLLOW | O_NONBLOCK` on Unix, through the capability-relative
`open_with`; the open itself refuses to follow a symbolic link and does not
block on a FIFO, and non-directory entries are refused by the opened handle's
metadata. A name that is a symlink is reported as `EntryOpenError::Symlink`
(the failed open is classified by inspecting the name only on failure). A new
`read_regular_file` uses the same non-blocking no-follow open and requires the
opened handle to be a regular file; `read_manifest_text` and the descendant
reads in `collect_files` use it, and `collect_files` opens subdirectories
through `open_entry_directory`. The Unix flags are constants selected by target
OS/architecture; non-Unix targets pass no raw flags and rely on the post-open
name check. `loader_entry_tests.rs` adds a symlink-open test that replaces the
symlink with its target afterwards, a FIFO reader test, and a loader-level FIFO
test (`a_fifo_named_like_a_fixture_file_is_refused_without_blocking`).

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-fourth repair round: post-open identity check for fallback resolvers

The ExecPlan assessment of `2a97c7214`
(`14-1-1-execplan-2a97c7214-20261231T2415Z`, reply comment `8264668688`) raised
one finding: `cap-primitives` does not take its final-component follow policy
from the Unix `O_NOFOLLOW` flag, and its manual resolver can follow a symbolic
link when `O_NOFOLLOW` is set, so a followed link could pass the open before
the name check. The assessment asked for the dependency's final-component
follow policy to be set to no-follow, or for an equivalent capability-safe
mechanism, while preserving the ExecPlan's dependency authorization. The proof
assessment (`14-1-1-proof-2a97c7214-20261231T2415Z`, reply comment
`8264695120`) again answered "Yes. The proof supports the stated sequence
model". A follow-up assessment of `3ec3a4d82`
(`14-1-1-execplan-3ec3a4d82-20261231T2435Z`, reply comment `8265558649`) then
observed that a post-open name check alone could still be satisfied: a manual
resolver follows a transient symlink, the symlink is removed, and its target is
moved into the checked name before re-inspection.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-sixth repair round: kernel no-follow open on Unix and platforms

The ExecPlan assessment of `e55b5b21c`
(`14-1-1-execplan-e55b5b21c-20261231T2540Z`, reply comment `8267639496`) found
three issues: the status-change timestamp added in the previous round is not a
sound identity guarantee (POSIX does not require a rename to update it, and
timestamps truncate); the strace child test placed each symlink before the
loader call so `require_inspected` refused it before the open ran, and did not
cover a swap after inspection or an identity-reuse case; and the Linux
`/proc/self/fd` open needed an explicit procfs prerequisite and handling.
Earlier findings from `14-1-1-execplan-2a97c7214-20261231T2415Z` and
`14-1-1-execplan-3ec3a4d82-20261231T2435Z` were addressed in the preceding
rounds. The proof assessment (`14-1-1-proof-92bf3bd7b-20261231T2510Z`) again
answered "Yes. The proof supports the stated sequence model".

The timestamp comparison is removed. On Linux the loader opens entries through
`/proc/self/fd/<parent-fd>/<name>` with `O_NOFOLLOW | O_NONBLOCK`, through a
single ordinary-component check (`is_single_component`) and an explicit
descriptor-directory prerequisite (`require_fd_directory`, reporting a clear
`NotFound` error and covered by `a_missing_descriptor_directory_is_reported`).
On other Unix systems a descriptor path is not traversable (macOS
`/dev/fd/<fd>` is not a directory alias), so they use the capability-relative
open with the same flags; on Windows the open uses
`FILE_FLAG_OPEN_REPARSE_POINT` through `cap-std`; other platforms use the
capability-relative read-only open. In every case the opened handle is required
to be the expected kind and not a symbolic link, and the name is re-checked
against the opened handle after the open. The Linux kernel open is atomic, so a
symbolic link at the name is refused without a resolver, and the opened handle
is held while the name is checked. The Unix flag constants remain in
`loader_open_flags.rs`.

The Linux procfs prerequisite is documented in
`spikes/rewrite-materialization/README.md` and tested by
`the_linux_entry_open_uses_the_procfs_descriptor_directory`; the loader returns
a clear `NotFound` error when `/proc/self/fd` is absent rather than silently
using a weaker path.

`loader_entry_tests.rs` covers a symlink to the inspected entry for files and
directories, a name changed after the open to a sibling symlink, a self
symlink, a pre-existing replacement directory, a recreated directory or an
equal-length recreated file (`an_entry_changed_after_open_is_refused` and
`a_recreated_entry_after_open_is_refused`), and runs the loader functions under
`strace -f -e trace=openat,openat2 -e inject=openat2:error=ENOSYS`, asserting
the traced `O_NOFOLLOW` open for each named directory and file entry
(`the_linux_entry_open_uses_a_kernel_no_follow_open`, moved to
`loader_entry_open_tests.rs` in the twenty-seventh round). The earlier
reference here to `a_swap_after_inspection_is_refused_by_the_kernel_open` was
stale: that test was removed when the open became the authoritative inspection,
and the twenty-seventh round added the deterministic transient symlink tests
that replace it for both files and directories. The `cap-primitives` dependency
is not added, preserving the ExecPlan's authorized dependency set and the
intentional cross-root reuse of `own001-clone-only-borrow`.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-seventh repair round: atomic no-follow opening on macOS, platform identity, and corrected record

The ExecPlan assessment of `ae2102a1c`
(`14-1-1-execplan-ae2102a1c-20261231T2650Z`, reply comment `8268519581`) raised
three findings: the non-Linux Unix branch passed `O_NOFOLLOW` to `cap-std`
4.0.3, whose macOS manual resolver can resolve a symbolic link after the
underlying open reports one, so a transient symlink followed and then replaced
by its target could pass the open and the post-open name check; `same_file`
accepted any equal-length regular files and `same_directory` any two
directories on non-Unix targets; and the verification record still cited the
removed `a_swap_after_inspection_is_refused_by_the_kernel_open`. The proof
assessment for the earlier proof remains valid; the sequence model is unchanged.

The entry open is now split into `loader_entry_open.rs`, which validates the
name as one component (`EntryName`) and opens it through the kernel's own
no-follow path on each supported platform:

- **Linux** opens `/proc/self/fd/<parent-fd>/<name>` with
  `O_NOFOLLOW | O_NONBLOCK` (unchanged mechanism). `require_fd_directory` now
  reports an `Unsupported` error, not `NotFound`, so a missing procfs
  prerequisite is never classified as a missing entry (which an optional
  `after` side would treat as absent).
- **macOS** opens `/.vol/<device>/<inode>/<name>` with
  `O_NOFOLLOW | O_NONBLOCK`. The kernel's volfs translates the alias to the
  retained directory by filesystem identity and then resolves `name` beneath it
  with final-component no-follow; the userspace manual resolver that could
  follow a symlink is not used. `retained_alias` probes the alias with
  `symlink_metadata` and requires the resolved directory's device and inode to
  match the retained parent's `dir_metadata`; an unavailable alias, or one that
  stopped answering after a `NotFound` open, is reported as an `Unsupported`
  prerequisite error. This is a documented prerequisite, the same class as
  Linux's procfs requirement, and is a known limitation on volumes whose
  filesystem does not answer volfs lookups (for example FSKit exFAT on macOS
  15); such a volume fails closed rather than falling back to a weaker open.
- **Windows** opens `name` with
  `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` and
  `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`, through `cap-std`'s
  capability-relative `open_with`. The composed flags are passed straight to
  `CreateFileAtW`, which yields a handle to a reparse point itself when `name`
  is one, so the caller refuses it from the handle's metadata without following
  it; `FILE_SHARE_DELETE` lets the post-open identity check observe a
  replacement.
- Any other target returns an `Unsupported` error. The fixture loader's
  guarantee is therefore explicitly limited to Linux, macOS, and Windows.

Identity is unified in `loader_identity.rs`: Unix compares device and inode;
Windows compares the volume serial number and file index from
`cap_std::fs::MetadataExt`, and metadata that does not carry them is treated as
an unavailable identity that never matches anything. `RootIdentity` uses the
same `EntryIdentity`, so the authorized cross-root reuse of
`own001-clone-only-borrow` is bounded by the same platform identity.

The tests were split and extended. `loader_entry_open_tests.rs` (Linux and
macOS) keeps the Linux `strace` kernel-open proof and procfs prerequisite test
and adds macOS volfs alias tests:
`the_volfs_alias_names_the_retained_directory` checks the alias resolves to the
parent's device and inode,
`an_unavailable_volfs_alias_is_reported_as_unsupported` checks the fail-closed
prerequisite error, and `a_volfs_alias_for_another_directory_is_refused` checks
the alias mismatch refusal. `loader_entry_tests.rs`,
`loader_entry_open_tests.rs`, and `loader_identity_tests.rs` are registered by
`#[path]` so they compile as part of the same modules. The deterministic
transient-symlink tests for both a directory and a regular file are
`a_transient_symlink_is_refused_at_the_kernel_open` (two cases) in
`loader_entry_tests.rs`: a `before_open` hook renames the real entry and
installs a symlink to it, and an `after_open` hook removes the symlink and
renames the target back; with a kernel no-follow open the open fails before
`after_open` runs and the refusal is `EntryOpenError::Symlink`. A resolver that
followed the symlink would let `after_open` restore the name before the
identity check, which is the failure this hook sequence is built to expose; the
test was run against the Linux procfs path, and the macOS volfs path is
cross-compiled but not run here. `a_recreated_entry_after_open_is_refused` now
uses two equal-length files and is compiled on Unix and Windows;
`loader_identity_tests.rs` checks that distinct directories and distinct
equal-length files never compare equal.

Evidence from this Linux host: `make spike-rewrite-check`, the targeted
`fixture::loader` nextest filter (62 tests), the full `make spike-rewrite-test`
run (398 tests, 0 skipped), `make spike-rewrite-fixtures` (4 fixtures
consistent) and `make verus-rewrite-edit-plan` (18 verified, 0 errors) all pass
on Linux. Cross-target `cargo check` on the pinned nightly for
`aarch64-apple-darwin` (including `--all-targets`) passes, and for
`x86_64-pc-windows-msvc` the library and `fixture::loader` test code (including
`loader_identity.rs`) compile with no errors or warnings from this round, while
the Windows test target as a whole fails on a pre-existing Unix-only import in
`process/tests.rs` (`terminate_with_timeout`) that this round does not touch.
The loader and fixture tests have not been run on macOS hardware, and Windows
runtime behaviour is not exercised by this host's tests; macOS runtime
execution and the volfs prerequisite (including non-APFS volumes) remain open
items.

All fixture files stay under 400 lines and CodeScene health is 10.00 for each
changed file. Budget figures are recorded in the budget table.

## Twenty-eighth repair round: snapshot redaction, developer documentation, and macOS dependency escalation

The ExecPlan assessment of `274d80b09`
(`14-1-1-execplan-274d80b09-20270101T0330Z`, reply comment `8274750424`)
concluded that the EP-M0–EP-M5 components are substantially present and that
the earlier final-component symlink issue on Linux and the non-Unix kind and
length comparisons are repaired, but that the macOS open still has a
parent-directory race. It required a genuinely descriptor-relative no-follow
open or an equivalent guarantee, a macOS regression test for parent replacement
during lookup, preservation of the authorized cross-root fixture reuse, and
escalation of any repair that requires an unauthorized dependency. The proof
assessment (`14-1-1-proof-274d80b09-20270101T0330Z`, reply comment
`8274790959`) answered "Yes. The proof supports the stated sequence model" and
raised no proof defect. The round-29 assessment also asked the owner for the
tolerance decision, the Linux procfs and macOS volfs prerequisite decisions,
macOS runtime evidence on the relevant volume types, a quiet-host `make test`
measurement, and a refresh of the saved CodeRabbit checks.

CodeRabbit's pre-merge checks on the earlier head `2a97c72` listed two warnings
that still applied to the same content at `274d80b09`:

- **Testing (Compile-Time / Ui)**: the `double_replay_report` snapshot
  recorded the raw `toolchain_commit` and `corpus_digest`, so incidental corpus
  churn would change only an opaque hash. `report_snapshots.rs` now asserts that
  `toolchain_commit` equals the pinned test commit and that `corpus_digest` is
  64 lowercase hex characters, then renders the snapshot from a copy with those
  two values replaced by the stable placeholders `[commit]` and `[sha256]`.
  `insta`'s `filters` feature is not enabled because it would add the
  `strip-ansi-escapes` crate, which the ExecPlan does not authorize; the
  test-code redaction has the same effect on the stored snapshot. The snapshot
  file's `expression` is now `redacted`, and the two hash lines hold the
  placeholders.
- **Developer Documentation**: `docs/developers-guide.md` now records the
  spike's additions. The Running Tests section states that `make test` runs
  `make spike-rewrite-test` after the root passes unless `SPIKE_REWRITE_TEST=0`
  is set. The lint composition lists `spike-rewrite-lint` and describes it. A
  new "Rewrite-materialization spike" subsection names the five packages and
  the backend dependency rule (linking the spike `README.md` and
  `crates/spike_cli/tests/dependency_rule.rs`), every spike make target
  (`spike-rewrite-fmt`, `spike-rewrite-check-fmt`, `spike-rewrite-lint`,
  `spike-rewrite-check`, `spike-rewrite-test`, `spike-rewrite-fixtures`, and
  `verus-rewrite-edit-plan`), the `make lint`, `make fmt`, `make check-fmt` and
  `make test` wiring, the `coverage-build` and `trybuild-contracts`
  `SPIKE_REWRITE_TEST=0` overrides (the `coverage` target leaves the switch at
  `1`, so the Linux coverage lane runs the spike once, uninstrumented), the
  Windows pure-package subset, the `cargo-nextest` requirement and
  `--no-tests=fail`, and the `rewrite-spike` subcommands (`materialize`,
  `compare`, `fixtures`, and `backends`). It points at this record for the
  current tolerance measurements. The completed ExecPlan was not edited: the
  repository and plan rules treat completed ExecPlans as historical documents
  and forbid rewriting them after completion.

**macOS open: escalation.** The macOS parent-directory race cannot be repaired
with the ExecPlan's authorized dependencies. `spike_harness` may depend only on
the packages in the ExecPlan's `Interfaces and dependencies`; `cap-std` (with
`fs_utf8`) is the only capability filesystem dependency, and `cap-primitives`,
`cap-fs-ext`, `libc`, and `rustix` are not authorized as direct dependencies.
`cap-std` 4.0.3 re-exports `cap_primitives::fs::OpenOptions`, whose follow
policy defaults to `FollowSymlinks::Yes`. The public `OpenOptions::follow`
setter is `pub(crate)`; the `#[doc(hidden)] _cap_fs_ext_follow` method is
public but takes a `cap_primitives::fs::FollowSymlinks` value that `cap-std`
does not re-export, so authorized dependencies cannot set the policy to
no-follow. `cap-primitives`' macOS manual resolver opens each component with
`O_NOFOLLOW` and, when the open returns `ELOOP` and the option's follow policy
is `Yes`, follows the symbolic link manually. Unix `custom_flags` cannot change
the policy: `O_NOFOLLOW` is added by the resolver, `O_NOFOLLOW_ANY` combined
with it returns `EINVAL`, and `O_SYMLINK` still reaches the `ELOOP` path. The
current `/.vol/<device>/<inode>/<name>` path is resolved by XNU's
`vfs_getrealpath`, which builds an absolute path for the identified vnode and
releases it before `namei` resolves the path and the child name, leaving the
retained parent replaceable between path construction and lookup. macOS
`/dev/fd/<fd>` is an `fdesc` vnode whose lookup returns an error rather than
traversing the directory, `std` exposes no `openat`, and the spike forbids
`unsafe` code, so no authorized descriptor-relative open exists.

The minimal repair is to authorize `cap-primitives = "4.0.3"` as a direct
dependency of `spike_harness` (the same version already appears in the spike
lockfile as `cap-std`'s transitive dependency, so no new package enters the
lockfile), or `cap-fs-ext = "4.0.3"`. With `FollowSymlinks::No`,
`parent.open_with(name, &options)` performs the descriptor-relative `openat` on
macOS and returns `ELOOP` for a final symbolic link instead of following it; a
macOS regression test can then replace the parent during lookup and assert the
open still reads the retained parent's entry or refuses. The alternative is to
restrict the fixture loader to Linux and Windows and fail closed on macOS,
which removes the macOS open and would require the macOS test target and the
Makefile's platform selection to treat macOS like Windows. Both choices change
the authorized dependency set or the supported platform scope, so neither was
made here. An escalation comment was posted to the PR conversation; no owner
response exists yet, no dependency was added, and the macOS reader is unchanged
pending that decision.

Evidence from this Linux host for the twenty-eighth round is recorded in the PR
conversation and the section below. The snapshot redaction was verified by the
targeted `spike_cli` report-snapshot test with the updated snapshot file, and
`make spike-rewrite-check`, `make check-fmt`, `make markdownlint`, and
`make spelling` pass on this round's tree. macOS loader and fixture tests were
not run on macOS hardware, and the volfs prerequisite's behaviour on non-APFS
volumes remains untested; the host was not quiet, so the quiet-host `make test`
overhead measurement remains a maintainer check.

The assessment of `a5e66b795` (`14-1-1-execplan-a5e66b795-20270101T1218Z`,
reply comment `8280851081`) confirmed the snapshot redaction and the expanded
documentation and raised one in-authority documentation defect: the guide and
this record said the coverage lane sets `SPIKE_REWRITE_TEST=0`, but only
`coverage-build` and `trybuild-contracts` do; `make coverage` leaves the switch
at `1`, so the `coverage-check` job reaches the spike test through `make test`
and runs it once, uninstrumented. Both guide passages and this record now
distinguish `coverage-build` from `coverage`. The same assessment left the
macOS parent race as an owner decision, which remains outstanding. The proof
assessment of `a5e66b795` (`14-1-1-proof-a5e66b795-20270101T1218Z`, reply
comment `8280903991`) again answered "Yes. The proof supports the stated
sequence model" and raised no proof defect.

## Twenty-ninth repair round: authorized `cap-fs-ext` descriptor-relative open, ExecPlan addendum, and budget exception

The owner replied to the round-28 escalation (comment `8280807840`) on
2027-01-01/02 with three authorizations: (1) add `cap-primitives = "4.0.3"` or
`cap-fs-ext = "4.0.3"` as a direct dependency of `spike_harness` (or restrict
the loader to Linux and Windows and fail closed on macOS); (2) allow a dated
addendum or edit to the completed ExecPlan; and (3) record an authorized budget
exception raising the ceilings to **200 files / 30,000 code lines / 3,000
documentation lines**, recording how the budget was spent and what was done to
reduce duplication, NIH, and unnecessary code.

### Descriptor-relative fixture-entry open

`cap-fs-ext = "4.0.3"` was chosen (it provides the idiomatic
`OpenOptionsFollowExt::follow(FollowSymlinks::No)` and
`OpenOptionsSyncExt::nonblock` extension traits). `cap-primitives` 4.0.3 was
already in the spike lockfile as `cap-std`'s transitive dependency;
`cap-fs-ext` itself is added to the lockfile by this repair. The fixture loader
now has one capability-based open on Linux, macOS, and Windows:

```rust
let mut options = cap_std::fs::OpenOptions::new();
options.read(true);
options.follow(FollowSymlinks::No);
options.nonblock(true);
parent.as_cap_std().open_with(entry.as_str(), &options)
```

On Windows it additionally sets the share mode `0x7` and the flags
`FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` through
`cap_std::fs::OpenOptionsExt`. `cap-std` issues the open relative to the
retained parent's directory descriptor: `openat2` with
`RESOLVE_BENEATH | RESOLVE_NO_MAGICLINKS` and `O_NOFOLLOW | O_NONBLOCK` on
Linux (falling back to the manual resolver, which with `FollowSymlinks::No`
returns `ELOOP` for a final symbolic link rather than following it), `openat`
with `O_NOFOLLOW | O_NONBLOCK` on macOS, and `CreateFileAtW` through the
directory handle on Windows. Replacing the parent's path after it was retained
can no longer redirect the open. This repairs the round-29 assessment's finding
1 and removes both platform prerequisites: the Linux `/proc/self/fd`
requirement and the macOS volfs alias requirement.

Removed with the old mechanism: the Linux `/proc/self/fd/<fd>/<name>` path and
`require_fd_directory`; the macOS `DirectoryAlias`, `retained_alias`,
`verify_volfs_alias`, and `volfs_prerequisite_error` helpers and
`EntryIdentity::volfs_alias`; and the whole `loader_open_flags.rs` module (Unix
`NOFOLLOW`/`NONBLOCK` constant table and the Windows constants moved to private
constants in `loader_entry_open.rs`). The outcome reader in
`process/outcome/mod.rs` now calls
`cap_fs_ext::OpenOptionsSyncExt::nonblock(&mut options, true)` instead of the
hidden `_cap_fs_ext_nonblock` helper, and its comment explains the dependency.

Tests:

- `loader_entry_open_tests.rs` drops the procfs and volfs tests (the
  prerequisites they tested no longer exist) and adds
  `a_replaced_parent_path_does_not_redirect_the_entry_open` (`#[rstest]` cases
  for a directory and a regular file): the retained parent capability is
  opened, its path is renamed to `moved` and replaced by a decoy directory, and
  the open must still read the retained directory's entry and never the decoy.
  `a_final_symlink_is_refused_by_the_kernel_open` covers a symbolic link at the
  final component, and the Linux `strace` test still injects
  `openat2:error=ENOSYS` and asserts that the traced opens are `O_NOFOLLOW`
  opens of the bare entry names (`"entry"`, `"file.rs"`), which confirms they
  are issued relative to the retained directory descriptor.
- `cargo-nextest` over `spike_harness`: 178 passed, 0 failed, 0 skipped;
  `cargo clippy --all-targets --all-features -- -D warnings` passes; local
  `cs check` reports 10.00 for each changed Rust file.

### ExecPlan addendum and budget exception

The owner authorized a dated addendum to the completed ExecPlan
(`docs/execplans/14-1-1-spike-contract-for-borrow-only-clone-removal.md`). Its
status line notes the addendum, the `Constraints` rule carries the
authorization, the `Tolerances` section records the raised ceilings (200 files,
30,000 code, 3,000 documentation; fixture data 1,200 and configuration 450
unchanged), the `Decision log` gains D14 (`cap-fs-ext` authorization and the
descriptor-relative open), D15 (the tolerance exception and reduction record),
D16 (the dated addendum), and D17 (removing the unused
`googletest`/`pretty_assertions` dev-dependencies), the
`Interfaces and dependencies` package list adds `cap-fs-ext` and drops the
removed dev-deps, and a dated `Outcomes & retrospective` addendum records the
measured figures, area breakdown, and reductions.

Unused-dependency reduction (D17): `googletest` and `pretty_assertions` had no
references anywhere in the spike crates. Removing them from the workspace and
the four packages that declared them drops five packages from
`spikes/rewrite-materialization/Cargo.lock` (`diff`, `googletest`,
`googletest_macro`, `pretty_assertions`, and `yansi`) while adding only
`cap-fs-ext`.

Measured at this round against `git merge-base origin/main HEAD` (`bfda74f9f`),
excluding the ExecPlan file and the generated spike `Cargo.lock`, counting net
lines: **163 files, 23,812 code, 1,106 fixture data, 315 configuration, and
2,034 documentation** (before this round's record text). Against the raised
ceilings: files within 200, code within 30,000, documentation within 3,000;
fixture data and configuration remain within their unchanged original ceilings.
Code by area: `spike_harness/src` 12,340, `spike_contract/src` 3,327,
`spike_cli/tests` 2,465, `spike_plan/src` 1,418, `spike_plan/tests` 1,061,
Verus 964, `spike_cli/src` 939, `spike_contract/tests` 683,
`spike_test_backends/src` 386, root wiring 136, `spike_harness/tests` 93.
Fixture data: four fixtures 682, insta snapshots 350, test data 58, proptest
regressions 16.

How the budget was spent and what reduced duplication, NIH, and unnecessary
code are recorded in the ExecPlan's `Outcomes & retrospective` addendum: the
code budget is dominated by `spike_harness` (fixture integrity, identity and
capability checks, bounded process runner, compiler profiles, determinism,
diffing, and report serialization), with the denied-lint policy's attribute and
documentation cost; the 2027-01-02 repair replaced the handcrafted procfs and
volfs paths and flag table with one `cap-std`/`cap-fs-ext` open (about 250 net
lines fewer), shared one checked open and identity comparison across the
directory and file paths, reused `cap-std`, `camino`, `similar`, and `tempfile`
for filesystem, diff, and temp-directory work, used `#[rstest]` case tables
over duplicated tests, and removed the unused dev-dependencies rather than
enriching the lockfile.

Evidence on this Linux host, run sequentially on this round's tree:
`make spike-rewrite-test` passed **399 tests, 0 skipped**;
`make spike-rewrite-fixtures` reported **4 fixtures consistent** with
`probe: control accepted by both profiles; canary nll=rejected{E0499}
polonius-next=accepted`;
and `make verus-rewrite-edit-plan` reported **18 verified, 0 errors**.
`make check-fmt`, `make markdownlint` (0 errors across 175 files), and
`make spelling` pass. macOS loader tests have not been run on macOS hardware;
the capability open relies on `cap-std`'s macOS `openat` implementation. The PR
body was updated with this round's summary and budget.

## Thirtieth repair round: outcome identity, probe write/query separation, and follow-up findings

The round-30 assessments of `21a5450e8`
(`14-1-1-execplan-21a5450e8-20270102T0020Z`, reply comment 8294574000, and
`14-1-1-proof-21a5450e8-20270102T0020Z`, reply comment 8294603272) found the
new fixture-entry open sound at source level and the proof unchanged, and
raised these follow-up items:

1. **Outcome-file identity race.** `open_outcome` inspected the name with
   `symlink_metadata` and kept only metadata; a surviving backend descendant
   could remove the inspected file and a reused inode could let a replacement
   pass the device/inode comparisons. `process/outcome/mod.rs` now opens the
   outcome with `FollowSymlinks::No` and non-blocking through the retained
   parent capability (`parent.open_with(name, &options)`), making the opened
   handle the authoritative inspection: a symbolic link at the name is refused
   by the kernel, a FIFO is refused without blocking, the opened descriptor
   must be a regular file, the name must still inspect as the same device and
   inode after the open, and the retained handle is read, so a later
   replacement cannot redirect it. `open_inspected` no longer takes a prior
   `symlink_metadata`; the unit tests were updated accordingly and gained
   `the_opened_handle_keeps_the_inspected_file_under_a_replacement`, which
   replaces the name after the open and reads the inspected bytes from the
   retained handle.
2. **Unit Architecture pre-merge check (CodeRabbit):**
   `CargoExecutor::compiler_commit` was documented as a query but called
   `write_probe_packages` and `fresh_target_dir`. `prepare_probe` now runs
   first in `probe_with_expected` and is the probe's single write step;
   `probe()` no longer calls `prepare_probe`; callers go through
   `probe_with_expected` (the BDD step and tests were updated). In this round
   `compiler_commit` was still `cargo rustc -vV`; the round-31 repair below
   replaced it with a direct `rustc -vV` query after the assessment showed the
   Cargo form still wrote files.
3. **Documentation corrections:** D14 in the ExecPlan and the round-29 section
   above said `cap-fs-ext` was already in the lockfile; in fact
   `cap-primitives` was the transitive dependency and `cap-fs-ext` was added by
   this repair. Both texts are corrected. The ExecPlan budget addendum carries
   the final figures (164 files, 24,372 code, 1,106 fixture data, 315
   configuration, 2,367 documentation at the final repaired head).
4. **Non-blocking suggestion from the pre-merge summary:** an end-to-end test
   for `rewrite-spike backends` was added
   (`the_backends_subcommand_lists_every_registered_backend` in
   `compare_e2e.rs`), asserting the printed names equal the sorted registered
   backends.

Evidence on this Linux host: `make spike-rewrite-test` passed **402 tests, 0
skipped** (399 plus the three new tests); `make spike-rewrite-fixtures`
reported four fixtures consistent; `make verus-rewrite-edit-plan` reported 18
verified, 0 errors; `make spike-rewrite-check` passes; `make check-fmt`,
`make markdownlint`, and `make spelling` pass; local `cs check` reports 10.00
for each changed Rust file. macOS runtime evidence remains a maintainer check.

## Thirty-first repair round: direct read-only compiler identity query and final budget figure

The round-31 assessments of `f96b3f3c5`
(`14-1-1-execplan-f96b3f3c5-20270102T0144Z`, reply comment 8296078517;
`14-1-1-proof-f96b3f3c5-20270102T0144Z`, reply comment 8296139179) confirmed
the outcome-reader fix and the proof, and raised two findings:

1. **The compiler identity query still wrote files.** `cargo rustc -- -vV`
   enters Cargo's compile path: with the pinned Cargo it writes the control
   package's `Cargo.lock` and prepares build directories under the target
   directory, so the "read-only query" contract was false. The query now runs
   `rustc -vV` directly on the `rustc` binary of the same toolchain. The
   composition root reads `RUSTC` and passes it through `with_rustc`; when no
   `RUSTC` is supplied the executor falls back to the `rustc` sibling of
   `cargo` when that sibling exists or when `cargo` is a bare name resolved on
   `PATH`, and reports no commit otherwise. The direct `rustc -vV` query spawns
   no Cargo and writes nothing; the old `cargo rustc` identity test was
   replaced by `the_toolchain_commit_query_writes_nothing` (fake rustc; the
   packages and run root trees are compared before and after, and the fake
   records only `-vV`), `the_real_rustc_identity_query_writes_nothing` (the real
   `rustc` binary; the packages and target directories remain absent), and
   `an_executor_without_a_rustc_reports_no_commit`. `prepare_probe` no longer
   writes a target directory and no longer gates the commit query; it remains
   the probe's explicit write step (the fake executor requires it before the
   first compile). The proof finding that the probe query violated the
   read-only contract is closed by the direct `rustc -vV` query and the
   write-free test on the real compiler.
2. **Documentation budget figure.** The plan addendum and this record reported
   2,179 documentation lines while the round-31 assessment tallied 2,232 at
   `f96b3f3c5` (its figure includes the final record changes). The record now
   states the final figure, 2,367, at the final repaired head (the round-34
   code and record), and notes the revisions at which 2,179, 2,232 and 2,280
   were measured.

Evidence on this Linux host: `make spike-rewrite-test` passed **404 tests, 0
skipped** (402 plus three new commit-query tests, less the replaced
`cargo rustc` identity test); `make spike-rewrite-fixtures` reported four
fixtures consistent; `make verus-rewrite-edit-plan` reported 18 verified, 0
errors; `make spike-rewrite-check` passes; `make check-fmt`,
`make markdownlint`, and `make spelling` pass; local `cs check` reports 10.00
for each changed Rust file. macOS runtime evidence remains a maintainer check.

## Thirty-second repair round: identity query bound to the scrubbed build compiler

The round-32 assessments of `c7ab54dcc`
(`14-1-1-execplan-c7ab54dcc-20270102T0418Z`, reply comment 8298701097;
`14-1-1-proof-c7ab54dcc-20270102T0418Z`, reply comment 8298729217) confirmed
the documentation tally (163 files, 24,035 code, 1,106 fixture data, 315
configuration, 2,280 documentation at that head) and the proof, and raised
three compiler-identity concerns:

1. **The query could name a different compiler from the builds.** The round-32
   composition root captured inherited `RUSTC` for the identity query, while
   `scrub_environment` removes `RUSTC` from every nested Cargo run, so the
   query and the fixture builds could resolve different compilers. The executor
   now runs the identity query as `rustc` resolved on `PATH` under the same
   scrubbed environment as the nested builds: `RUSTC` is removed from the query
   too, and Cargo resolves `rustc` on `PATH` for the builds. The composition
   root's `RUSTC` wiring and `CargoExecutor::with_rustc` are removed; the
   default `rustc_program` is the bare `rustc` name (so Windows resolves
   `rustc.exe` through `PATH`), and `with_rustc_program` is a test seam. The
   per-toolchain sibling autodetection is gone because Cargo does not prefer a
   sibling of its own executable: a copied `cargo` with a fake sibling `rustc`
   ran the `rustc` on `PATH` (strace).
   `the_identity_query_ignores_an_inherited_rustc` re-runs the test binary as a
   child with a fake `rustc` on `PATH` and an inherited `RUSTC` pointing at a
   different fake, asserting the `PATH` commit wins;
   `the_toolchain_commit_query_does_not_need_a_sibling_rustc` asserts an
   absolute `cargo` path with no sibling still queries the `PATH` `rustc`.
2. **Windows executable name.** The default identity program is the bare
   `rustc` name, which Windows resolves as `rustc.exe` on `PATH`; the old
   sibling-existence check would have missed the `.exe` suffix. The default is
   asserted by `the_identity_query_program_is_the_bare_rustc_name`.
3. **A failed identity query was accepted.** `compiler_commit` parsed stdout
   without checking the exit status; it now rejects a non-zero exit with
   `HarnessError::Compiler` naming the status, covered by
   `a_failed_identity_query_is_rejected`.

The identity tests moved to `profile/identity_tests.rs` to keep
`executor_tests.rs` and `executor.rs` within the 400-line file limit.

Evidence on this Linux host: `make spike-rewrite-test` passed **407 tests, 0
skipped**; `make spike-rewrite-fixtures` reported four fixtures consistent;
`make verus-rewrite-edit-plan` reported 18 verified, 0 errors;
`make spike-rewrite-check` passes; `make check-fmt`, `make markdownlint`, and
`make spelling` pass; local `cs check` reports 10.00 for each changed Rust
file. macOS runtime evidence remains a maintainer check.

## Thirty-third repair round: nested build compiler pin for configuration

The round-33 assessments of `3ab58f2d3`
(`14-1-1-execplan-3ab58f2d3-20270102T0620Z`, reply comment 8301817106;
`14-1-1-proof-3ab58f2d3-20270102T0620Z`, reply comment 8301842449) confirmed
the proof and the documentation tally (164 files, 24,185 code, 1,106 fixture
data, 315 configuration, 2,329 documentation at that head), and raised one
compiler-identity concern: Cargo selects `build.rustc` from configuration files
before falling back to `PATH`, and the scrub removed environment variables
only, not configuration. A `build.rustc` in a user `$CARGO_HOME/config.toml` or
a working-directory `.cargo/config.toml` could therefore select a different
compiler than the identity query on `PATH`.

The nested `cargo check` now forces `CARGO_BUILD_RUSTC=rustc` after the scrub,
so Cargo selects the default `rustc` on `PATH` regardless of configuration
files, inherited `CARGO_BUILD_RUSTC`, or `RUSTC`; that is the same program the
identity query runs. The regression
`the_nested_build_ignores_a_build_rustc_config` re-runs the test binary as a
child in a directory whose `.cargo/config.toml` names a fake `build.rustc`,
with a different fake `rustc` on `PATH`, and asserts real Cargo ran only the
`PATH` compiler; the fake compilers exit non-zero so the pinned compiler is
proved to run by its invocation log rather than by a successful compile.
`the_nested_build_pins_cargo_build_rustc_to_path_rustc` records the
`CARGO_BUILD_RUSTC=rustc` value and the scrubbed `RUSTC=unset` seen by a fake
Cargo.

Testing split: the identity tests remain in `profile/identity_tests.rs` (359
lines); `the_toolchain_commit_query_writes_nothing` and
`the_real_rustc_identity_query_writes_nothing` moved to
`profile/executor_tests.rs` (398 lines) so every file stays within 400 lines.

Evidence on this Linux host: `make spike-rewrite-test` passed **409 tests, 0
skipped**; `make spike-rewrite-fixtures` reported four fixtures consistent;
`make verus-rewrite-edit-plan` reported 18 verified, 0 errors;
`make spike-rewrite-check` passes; `make check-fmt`, `make markdownlint`, and
`make spelling` pass; local `cs check` reports 10.00 for each changed Rust
file. macOS runtime evidence remains a maintainer check.

## Thirty-fifth repair round: compiler identity bound across a Cargo proxy

The round-34 assessments of `37e6c86bd`
(`14-1-1-execplan-37e6c86bd-20270102T0935Z`, reply comment 8303858971;
`14-1-1-proof-37e6c86bd-20270102T0935Z`, reply comment 8303912473) confirmed
the proof and the documentation tally (164 files, 24,372 code, 1,106 fixture
data, 315 configuration, 2,367 documentation at that head), and raised one
compiler-identity concern: a rustup Cargo proxy prepends `CARGO_HOME/bin` to
`PATH`, so a bare `rustc` passed to Cargo could select a different compiler
from the one the identity query ran on the harness's `PATH`. An experiment on
this host confirmed the concern: with a populated `CARGO_HOME/bin/rustc` and a
proxy prepending that directory, the build ran the `CARGO_HOME` compiler while
the query reported the earlier `PATH` compiler.

The repair resolves `rustc` once, in the composition root, from the inherited
`PATH` (`profile::resolve_rustc`, a new module with unit tests) and passes that
same absolute path to both `compiler_commit` and `CARGO_BUILD_RUSTC`, so
neither a configuration file nor a proxy's `PATH` rewrite can split them. The
regression `the_identity_and_build_use_the_same_compiler_behind_a_cargo_proxy`
re-runs the test binary as a child with a proxy that prepends a populated
`CARGO_HOME/bin`, a different fake `rustc` earlier on `PATH`, and real Cargo;
it asserts the identity reports the `PATH` compiler, the build runs that same
compiler (its invocation log shows a compile), and the `CARGO_HOME/bin`
compiler is never executed.

Testing split: the nested-build tests moved to `profile/nested_build_tests.rs`
(338 lines), the identity tests shrank to `profile/identity_tests.rs` (170
lines), and `profile/rustc_program.rs` holds the resolver and its parameterized
unit tests (138 lines); every file stays within 400 lines.

Evidence on this Linux host: `make spike-rewrite-test` passed **414 tests, 0
skipped**; `make spike-rewrite-fixtures` reported four fixtures consistent;
`make verus-rewrite-edit-plan` reported 18 verified, 0 errors;
`make spike-rewrite-check` passes; `make check-fmt`, `make markdownlint`, and
`make spelling` pass; local `cs check` reports 10.00 for each changed Rust
file. macOS runtime evidence remains a maintainer check.

## Thirty-sixth repair round: absolute compiler resolution and explicit probe writes

The round-35 assessments of `f82b0333a`
(`14-1-1-execplan-f82b0333a-20270102T1345Z`, reply comment 8307192313;
`14-1-1-proof-f82b0333a-20270102T1345Z`, reply comment 8307227366) confirmed
the proof and the documentation tally (166 files, 24,658 code, 1,106 fixture
data, 315 configuration, 2,408 documentation at that head), and raised two
findings:

1. **A relative or empty `PATH` component could still produce a bare name.**
   `resolve_rustc` returned `directory.join("rustc")` without making it
   absolute; on Unix an empty `PATH` component denotes the current directory,
   and the resolver could return the bare `rustc` name (or fall back to it),
   which a Cargo proxy's `CARGO_HOME/bin` prepend could then move. The resolver
   now takes the process working directory from the composition root, resolves
   empty and relative components against it, requires an absolute UTF-8
   executable, and returns `Result<Utf8PathBuf, HarnessError>`: a missing
   search path, an unreadable candidate's metadata failure (any error other than
   `NotFound`, which is a normal search-path miss), no absolute executable, or
   a non-UTF-8 path each becomes a `HarnessError::CompilerResolution`
   (`spike.harness.compiler.resolve`) that the composition root reports, so no
   bare program name is ever passed to the query and the builds. The
   empty-component regression
   `the_identity_and_build_use_the_same_compiler_with_an_empty_path_component`
   in `profile/proxy_tests.rs` runs a child with an empty first `PATH`
   component, a working-directory `rustc`, a different `CARGO_HOME/bin` fake
   and a later `PATH` fake, and real Cargo behind a prepending proxy; it
   asserts the identity reports the working-directory compiler, the build
   compiles through it, and neither other compiler runs. Resolver unit tests
   cover empty and relative components, the first-executable rule, the
   fail-closed cases, and a metadata failure that must surface rather than skip
   to a later compiler.
2. **`probe_with_expected` hid a write behind a query-named API.** The probe
   packages write step (`prepare_probe`) now runs in the profile runners
   (`fixture_run::run` and `pipeline::run_pipeline`) before the read-only
   identity query; `probe_with_expected` is a query path that propagates only
   the commit query and compile errors. Tests and the BDD step call
   `prepare_probe` explicitly, and the public docs name the write step and its
   callers. `probe_with_expected_writes_nothing_and_needs_a_prepared_executor`
   calls the probe without the write step and asserts it fails naming the
   missing `prepare_probe`.
3. **Budget revision label.** The ExecPlan addendum attributed the final
   figures to `37e6c86bd`; it now names the round-35 compiler-resolution
   changes and records the head-by-head documentation totals.

Testing split: the proxy and PATH-resolution regressions moved to
`profile/proxy_tests.rs` (292 lines), `profile/nested_build_tests.rs` keeps the
configuration pin tests (169 lines), and `profile/rustc_program.rs` holds the
resolver and its unit tests (257 lines); every file stays within 400 lines.

Evidence on this Linux host: `make spike-rewrite-test` passed **419 tests, 0
skipped**; `make spike-rewrite-fixtures` reported four fixtures consistent;
`make verus-rewrite-edit-plan` reported 18 verified, 0 errors;
`make spike-rewrite-check` passes; `make check-fmt`, `make markdownlint`, and
`make spelling` pass; local `cs check` reports 10.00 for each changed Rust
file. macOS runtime evidence remains a maintainer check.

## Thirty-seventh repair round: a read-only commit query and Windows test targets

The round-36 assessments of `a72ce0f98`
(`14-1-1-execplan-a72ce0f98-20270102T1518Z`, reply comment 8310039190;
`14-1-1-proof-a72ce0f98-20270102T1518Z`, reply comment 8310070823) accepted the
proof and tallied the budget figures (167 files, 24,962 code, 1,106 fixture
data, 315 configuration, 2,465 documentation at that head), and raised two
findings:

1. **`probe_with_expected` still wrote behind a read-only claim.** Its doc
   said "writes no files", yet it called `probe` → `CommandExecutor::compile`,
   and the production `CargoExecutor::compile` creates a fresh target directory
   (and removes an existing one), while `prepare_probe` also wrote packages.
   The read-only identity query is now a separate public function,
   `check_toolchain_commit`, returning `CommitCheck { found, mismatch }`; it
   calls the injected executor's `compiler_commit()` and writes nothing, never
   invoking Cargo. `probe_with_expected` delegates to it for the commit check
   and its documentation now states that it is **not** read-only and that the
   probe compiles through the executor, creating target directories under the
   run root. `probe` carries the same boundary note, and the trait's
   `prepare_probe` documentation names it the explicit package write step. The
   regression `the_read_only_commit_check_never_compiles_or_creates_trees` in
   `profile/identity_tests.rs` runs `check_toolchain_commit` on a prepared
   production `CargoExecutor` whose fake Cargo logs and exits 1: the check
   succeeds, the Cargo log is absent, and neither the package tree nor the run
   root's `targets` directory exists.
   `a_commit_check_names_the_first_mismatched_fixture` asserts the mismatch
   names the first disagreeing fixture and commit. The production-path test
   `the_prepared_probe_compiles_into_fresh_target_dirs` in
   `profile/nested_build_tests.rs` builds a prepared production executor with a
   fake Cargo that answers the control and canary compiles; it asserts the
   package trees are absent before `prepare_probe`, written by it, the
   `targets` tree is absent before the probe, and the probe creates four fresh
   target directories named for `spike_control-` and `spike_canary-`.
2. **Unix-only test helpers were unguarded on non-Unix targets.** The
   unreadable-candidate test in `profile/rustc_program.rs` and the
   `executable_script` import in `profile/proxy_tests.rs` now carry
   `#[cfg(unix)]`. Checking the harness test target for
   `x86_64-pc-windows-msvc` exposed the same gap in `profile/identity_tests.rs`,
   `profile/nested_build_tests.rs`, `profile/executor_tests.rs`,
   `process/tests.rs`, `process/terminate/mod.rs`, `process/outcome/tests.rs`,
   and `fixture/loader_sources_tests.rs`, where Unix-only helpers and imports
   were unguarded or left unused on Windows; all now compile clean.

Testing split: the new identity tests keep `profile/identity_tests.rs` at 260
lines, the production-path probe test keeps `profile/nested_build_tests.rs` at
287 lines, and `profile/probe.rs` stays at 247 lines; every file stays within
400 lines. A cross-target
`cargo check -p spike_harness --tests --target x86_64-pc-windows-msvc` exits 0
with no warnings.

Evidence on this Linux host: `make spike-rewrite-test` passed **422 tests, 0
skipped**; `make spike-rewrite-fixtures` reported four fixtures consistent;
`make verus-rewrite-edit-plan` reported 18 verified, 0 errors;
`make spike-rewrite-check` passes; `make check-fmt`, `make markdownlint`, and
`make spelling` pass; local `cs check` reports 10.00 for each changed Rust
file. macOS runtime evidence remains a maintainer check.

## Quiet-host `make test` overhead

The plan's performance criterion asks for the amount the spike adds to
`make test` on a quiet host. The host has not been quiet: the compile-admission
pool has been full throughout, `uptime` reported a load average of about 13.6
on six cores, and CI occupies the same runners. The best available measurement
is the spike lane itself: `make spike-rewrite-test` took 269.6 s (4 m 37 s)
warm on this round, and 112 s on `1dd5ef3e3`; both are below the five-minute
threshold, though under queueing. On the hosted `linux-full` run `52792502526`
the whole Linux CI job took 19 m 24 s (`linux-full` started 16:32:53Z,
completed 16:52:17Z); the spike lane is a small fraction of that. This is not a
quiet-host measurement, and the maintainer's quiet-host check remains open; it
is recorded here so the gap is visible.

## Scope and non-claims

This record is evidence for the repaired spike, not a claim about a real
backend: no `ast-grep` or `ra_ap_syntax` backend is in this item. The Verus
proof reasons over a pure sequence model; its correspondence to `spike_plan` is
by source structure and is not a compiler-verified refinement, as recorded in
the spike's README. The fixture compiler outcomes are for the pinned toolchain
commit `57d06900f`; the `bor001` outcome depends on that nightly's Polonius
behaviour. The hosted CodeScene check on `1dd5ef3e3` passed all six quality
gates (<https://codescene.io/projects/71836/delta/results/9127486>), and a local
`cs delta bfda74f9f --output-format json` reported no findings. Hosted CI
results for the head are recorded in the PR conversation and the hosted check
runs, not here.
