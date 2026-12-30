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
the spike gates were re-run on that head. The evidence therefore describes the
committed head that carries this record, with the caveat that the repository
commit and tree identifiers are only meaningful after the repair commit exists.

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
