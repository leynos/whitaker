# Rewrite-materialization spike

This workspace is the shared half of the comparative spike [ADR 0007][adr-0007]
authorizes. Two candidate syntax backends — `ast-grep` and `ra_ap_syntax` —
must be compared against one backend-neutral contract, one shared capture
validator, one edit-plan kernel, and one validation harness. This workspace is
that shared half. It is a standalone Cargo workspace: the root Whitaker
workspace does not list it as a member, and no shipped crate depends on it.

The first milestone — 14.1.1 — delivers this workspace, the contract, the
kernel with its Verus proof, the four primary fixtures, and test-double
backends. 14.1.2 adds the two real backends and the adversarial corpus. 14.1.3
records the evidence and selects a substrate.

## Layout

```plaintext
spikes/rewrite-materialization/
├── Cargo.toml          the spike's own workspace manifest and lock
├── Cargo.lock          committed, because the spike is a workspace root
├── clippy.toml         the root thresholds plus `disallowed-types`
├── .config/nextest.toml  `default` and `ci` profiles, and the real-compiler group
├── crates/
│   ├── spike_contract  model, validator, errors, recipe schemas, outcome
│   ├── spike_plan      canonicalize, apply, and the frame check
│   ├── spike_harness   fixtures, profiles, process runner, pipeline, report
│   ├── spike_test_backends  the doubles
│   └── spike_cli       the `rewrite-spike` binary and its tests
└── fixtures/
    ├── own001-clone-only-borrow/
    ├── own002-owned-param/
    ├── bor001-conditional-lookup/
    └── bor002-remove-reinsert/
```

Each fixture is a directory holding `manifest.toml`, a `before/` Cargo package,
and a hand-authored `after/` Cargo package. Fixture packages declare an empty
`[workspace]` table and live outside the `crates/*` member glob, because Cargo
rejects two workspace roots in one tree.

## Package dependency rule

The rule is the reason the kernel is not in the contract:

- `spike_cli` depends on `spike_harness` and `spike_test_backends`;
- `spike_harness` depends on `spike_plan` and `spike_contract`;
- `spike_plan` depends on `spike_contract`;
- `spike_test_backends` depends on `spike_contract` only; and
- `spike_contract` depends on no spike package and performs no I/O.

No backend may reach `spike_plan` or `spike_harness`. A backend that could
canonicalize would hide the emission-order nondeterminism the determinism gate
exists to detect. `crates/spike_cli/tests/dependency_rule.rs` enforces every
clause by reading the manifests.

## The contract

`spike_contract` is the port both candidates implement:

```rust,ignore
pub trait SpikeBackend {
    fn name(&self) -> &'static str;
    fn materialize(
        &self,
        sources: &SourceMap,
        intent: &SpikeIntent,
    ) -> Result<TextEditPlan, SpikeError>;
}
```

A backend sees an immutable source map and an intent, and returns a raw plan or
a typed error. It gets no filesystem handle, no fixture services, and no
harness state.

`SpikeIntent` carries a `RecipeId`, the declared files with their digests, and
the `SemanticCapture` list. A capture carries a `CompilerIdentity`, a
`SemanticNodeIdentity`, an `ExpansionProvenance`, a file digest, a half-open
`ByteRange`, a snippet digest, and an `ExpectedSyntax`.

### Diagnostic keys

Every `SpikeError` variant maps to exactly one stable key through a single
`match` in `SpikeError::diagnostic_key`. The table is append-only so a report
written today stays comparable with one written later.

| Variant                    | Key                                         |
| -------------------------- | ------------------------------------------- |
| `MalformedIntent`          | one `spike.intent.*` key per `IntentFault`  |
| `UnsupportedRecipe`        | `spike.recipe.unsupported`                  |
| `MacroExpansionOnly`       | `spike.capture.macro.expansion_only`        |
| `MacroCallSiteNotAllowed`  | `spike.capture.macro.call_site_not_allowed` |
| `MissingSource`            | `spike.capture.source.missing`              |
| `StaleCapture { File }`    | `spike.capture.stale.file`                  |
| `StaleCapture { Snippet }` | `spike.capture.stale.snippet`               |
| `InvalidCaptureRange`      | `spike.capture.range.invalid`               |
| `UnexpectedSyntax`         | `spike.capture.syntax.unexpected`           |
| `AmbiguousSyntax`          | `spike.capture.syntax.ambiguous`            |
| `ConflictingCaptures`      | `spike.capture.conflicting`                 |
| `UnsupportedRecipeVariant` | `spike.recipe.variant.unsupported`          |

Harness failures use `spike.harness.*` keys and are never scored against a
backend: they are inconclusive, not rejections.

### `ExpectedSyntax` extents

The vocabulary is defined in Rust Reference grammar terms, not in either
library's node kinds.

- `let_statement`: the whole statement, from its leading indentation through
  its semicolon and trailing newline.
- `expression_statement`: as `let_statement`, but for an expression statement.
- `tail_expression`: a block's final expression, with no semicolon and no
  trailing newline.
- `path_expression`, `method_call_expression`, `field_expression`: the
  expression only, with no surrounding trivia.
- `call_argument`: one argument, without the comma that separates it.
- `function_parameter_type`: a parameter's type, without its name.
- `expression`: any expression, where the recipe does not need a narrower claim.

### Validation precedence

`prepare_intent` runs two phases and reports the first failure.

1. Intent structure: the recipe is supported; at least one file is declared and
   none twice; capture names are unique and each role's indices dense; every
   capture path is declared; every capture's file digest agrees with its file
   entry; one compiler identity is used throughout; each role's count and
   expected syntax match the schema.
2. Each capture in intent order: provenance is acceptable (macro-expansion-only
   is always rejected; an editable macro call site is rejected unless the
   recipe opts in), the path exists, the file digest matches, the range is in
   bounds and on character boundaries, and the snippet digest matches.

Nothing slices or hashes a range until the range has been validated, which is
what makes `InvalidCaptureRange` reachable instead of a panic.

## Plan semantics

The kernel sorts files by path and each file's edits by
`(start, end, replacement)`, then validates:

- every range is in bounds and on UTF-8 character boundaries;
- no edit replaces its range with identical bytes (a no-op);
- starts strictly increase; and
- each edit's end is at or before the next edit's start.

The first violation is reported by canonical index; at each index the edit's
own range is checked first, then its pair with the next edit, then its no-op
rule.

Two rules are additions to [RFC 0007][rfc-0007] §6.2, chosen so that output
never depends on emission order:

- two edits that share a start conflict, even when one is zero-width; and
- a no-op edit is rejected.

Sorting is the harness's duty, so unsorted input is normalized rather than
refused — a deliberate deviation from RFC 0007, which requires sorted input.

**Granularity rule.** One edit per replaced or deleted syntactic unit, as
`ExpectedSyntax` defines it. A deleted statement owns its leading indentation
and its trailing newline. Fixture manifests are written to this rule.

Application takes the source map and refuses a file whose digest changed since
canonicalization.

## Manifest schema

A `manifest.toml` records the fixture's identifier, the compiler commit it was
authored against, its line-ending style, the recipe and its metadata, the
digests of its `before/` files, the captures with their literal text, and what
the run must produce.

Two constructs are refused rather than interpreted:

- **Multi-line strings.** A TOML parser may normalize newlines inside them, so
  a byte-exact fixture cannot record its text that way. Values are single-line
  basic strings with explicit `\n` and `\r\n` escapes.
- **Unknown keys.** A typo would otherwise be a silently missing assertion.

`after/` is hand-authored and is never generated or blessed from the harness's
own output. A fixture with a `sources` key reuses another fixture's `before/`
tree, which is how a rejection fixture changes one capture without duplicating
a primary fixture.

## Process protocol

A backend process writes its result to the file named by `--outcome`, never to
standard output, so a stray print cannot corrupt it. The result is a
`MaterializeOutcome` carrying an `outcome_schema_version` and either a raw plan
or a typed error plus its `StableDiagnostic`.

The harness bounds what it will read and how long it will wait: a 1 MiB outcome
file, 64 KiB on each stream, and a 60-second deadline. The child runs in its
own process group; expiry signals the group through `/bin/kill` with `kill` as
a fallback, checks each exit status, bounds each signal program's wait, and
reports a cleanup diagnostic when no signal program could signal the group or
when a stalled signal helper's own group could not be signalled, then kills and
reaps the child. One start-referenced deadline covers spawning, waiting for the
child, collecting its streams, and reading the outcome file. On Unix the
outcome is opened relative to its parent directory with `FollowSymlinks::No`
and a non-blocking `cap_std`/`cap-fs-ext` capability open, and that opened
handle is the authoritative inspection: a symbolic link at the name is refused
by the kernel rather than followed, a FIFO is refused without blocking, and the
opened descriptor must be a regular file. The name must still inspect as the
same regular file (same device and inode) after the open, and the retained
handle is read, so a later replacement cannot redirect the read; a symlink, a
FIFO, a same-inode symlink swap, or a growing file cannot redirect or block it.
Reader threads report while the parent polls, so a stream-cap breach is
returned immediately even if the child then hangs; every breach is a typed
failure, never a silent truncation.

## Fixture-entry opening

The fixture loader supports Linux, macOS, and Windows through one
capability-based open. The retained parent directory opens the validated
single-component entry name relative to its own directory descriptor, using
`cap_std::fs::OpenOptions` extended by `cap-fs-ext`:

- the open asks for `FollowSymlinks::No`, which makes the kernel refuse a
  symbolic link in the final component (`O_NOFOLLOW` on Unix through `openat` or
  `openat2`; `FILE_FLAG_OPEN_REPARSE_POINT` on Windows) instead of a userspace
  resolver following it;
- the open asks for non-blocking, so a FIFO or device named like a fixture
  entry is refused instead of wedging the loader; and
- on Windows the open also requests `FILE_FLAG_BACKUP_SEMANTICS` and a share
  mode that permits deletion, so a directory capability can be opened and other
  opens can still replace the entry.

Because the open is issued relative to the retained parent's descriptor, a path
replacement of the parent directory after it was retained cannot redirect the
open to another directory; the opened handle is then required to be the
expected kind and not a symbolic link, and the name's non-following metadata is
compared with the opened handle's metadata by filesystem identity (device and
inode on Unix, volume serial number and file index on Windows). Metadata that
does not carry a platform identity is refused rather than compared by kind or
length. No procfs or volfs prerequisite is needed: the same
`cap-std`/`cap-fs-ext` path runs on every supported platform, and any other
target returns an `Unsupported` error.

The `sources` reuse of another fixture's tree binds its authorized root to the
retained root capability's filesystem identity (compared with the same platform
identity as entries), so the cross-root reuse is unaffected by these per-entry
opens.

## The compiler profiles

Two profiles are compared: ordinary non-lexical lifetimes (NLL) and Polonius
(`-Zpolonius=next`). The flag that selects NLL is **probed**, not hard-coded,
because it moved. On the pinned nightly the default is NLL and `-Zpolonius=off`
is rejected; newer nightlies default to Polonius.

The probe prepares its control and canary packages in one explicit write step
(`prepare_probe`). Reading the compiler commit is its own read-only query,
`check_toolchain_commit`, which runs `rustc -vV` and writes nothing; the probe
then compiles a control package that every candidate flag set must accept, then
a canary — a minimal conditional reborrow — that NLL must reject with exactly
`E0499` and Polonius must accept. The composition root resolves `rustc` on the
inherited `PATH` once and the executor passes that same program to the identity
query and to `CARGO_BUILD_RUSTC`, so configuration files, inherited variables,
and a Cargo proxy that prepends `CARGO_HOME/bin` to `PATH` cannot make the
build run a different compiler from the one the query reported; the query runs
the compiler directly rather than `cargo rustc`, because the latter enters
Cargo's compile path and writes a `Cargo.lock` and build directories. Both
packages are compiled under the Polonius flags too: a control rejected by
Polonius makes the probe unavailable, because a canary accepted while ordinary
code fails would not show that the profile is usable. The control stops a
canary rejected for an unrelated reason from selecting the wrong flag.

A compile is accepted only when the compiler exits zero and Cargo reports a
successful `build-finished`; `cargo check` emits no `compiler-artifact`, so the
finish message is the witness that the crate was type-checked. Nested
`cargo check` and `cargo fmt --check` runs share the bounded process runner,
with a one-hour compile deadline. A deadline hit, a spawn failure, or a missing
finish is `Inconclusive`, which fails the run but is never reported as a
rejection.

## Adding a backend (14.1.2)

1. Add `crates/spike_backend_<name>/` depending on `spike_contract` only.
2. Implement `SpikeBackend`; call `prepare_intent` before touching syntax.
3. Register it with one line in `crates/spike_cli/src/registry.rs`.
4. Add its package to `SPIKE_ALL_PACKAGES` in the root `Makefile` if it needs
   tests outside the default member glob — it does not, so usually nothing.
5. Run `make spike-rewrite-check` and `make spike-rewrite-fixtures`.

Nothing in `spike_harness` changes.

## Proof correspondence

The Verus model under `verus/rewrite_edit_plan.rs` proves sequence-level
identities for adjacent-pair disjointness, forward application, and the offset
map. Its correspondence to `spike_plan` is by source inspection and matching
structure, not a compiler-verified refinement: the proof does not join the
production implementation, establish validator completeness, or fix error
precedence. Those claims rest on the `proptest` oracles, the bounded exhaustive
test, and the fixture pipeline.

## Validation pipeline and report

Each `compare` or `fixtures` invocation owns a fresh temporary directory under
`<target-dir>/runs/invocation-*` for its packages, compile targets, and outcome
files, so concurrent invocations cannot remove or rewrite each other's inputs;
a direct invocation with `CARGO_TARGET_DIR` unset defaults to
`target/rewrite-spike`. `rewrite-spike compare` runs the ADR 0007 pipeline for
every fixture in the corpus: snapshot integrity, fresh backend processes
(exactly 100 by default and for evidential results; `--runs` is for tests),
rejection or plan canonicalization and exact range-set comparison, application
and `after/` comparison with a unified diff on mismatch, untouched-byte
checking, `cargo fmt --check` diagnostics, and baseline/candidate compiler
outcomes under each requested profile. Any run count other than 100 is recorded
as `not_evidential` and `compare` exits 1 even when every gate passes; an
unknown backend is a usage error (exit 2). A determinism or formatting gate
that could not be evaluated records both the stable key and the bounded
runner's cause. `--fixture-root` selects a corpus other than the primary
`fixtures/` directory, which the end-to-end tests use for the one-fixture
rejection corpus.

The report records the schema version, backend name and double flag,
determinism run count, toolchain commit, probe result, a digest over every
manifest and both source trees, per-fixture gates and profile outcomes, and the
empty reserved `dependencies` and `metrics` objects. It contains no absolute
path, host triple, or timestamp.

The `rewrite-spike fixtures` command first checks the corpus, then the
toolchain commit against every manifest, then probes the profiles, and only
then compiles each success fixture's `before/` and `after/` under both
profiles. A success manifest must declare exactly one compiler expectation for
each profile and side; an empty or partial `[[expect.compiles]]` matrix is
refused when the manifest is parsed, so the compiler and warning gates cannot
pass without compiling a fixture. A toolchain mismatch makes both profiles
unavailable and no fixture compiles; an expectation mismatch, an inconclusive
compile, or a new warning fails the run rather than printing a passing table.

## Semantic notes recorded for review

- `bor001-conditional-lookup` depends on the pinned nightly's Polonius
  behaviour. Re-check its expectation on every toolchain bump. Its `after/` is
  rejected by NLL and accepted by Polonius; if that stops being true, the
  fixture is measuring a different compiler.
- `bor002-remove-reinsert` changes map iteration order and allocation, and no
  longer evaluates the reinsertion's `key.to_owned()`. Those are recorded in
  `may_change` and are not claimed equivalent: ADR 0007 lists "Prove
  behavioural equivalence of remove/reinsert" as a non-goal.

## Reuse policy

These packages exist only for the spike, and only packages inside
`spikes/rewrite-materialization/` may depend on them. When 14.2.1 defines the
production `whitaker_rewrite_model`, it should lift the validated parts by
deliberate copy and review — the plan semantics, the kernel, the Verus proof,
and the `ExpectedSyntax` extent rules — rather than depending on this
workspace. At that point ADR 0007's spike exit artefacts archive or remove it.

[adr-0007]: ../../docs/adrs/adr-0007-rust-rewrite-materialization-substrate.md
[rfc-0007]: ../../docs/rfcs/rfc-0007-compiler-validated-rewrite-checking.md
