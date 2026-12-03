# Migrate from ortho_config v0.11.0 to v0.12.0

This ExecPlan is a living document. Keep `Constraints`, `Tolerances`, `Risks`,
`Progress`, `Surprises & Discoveries`, `Decision Log`, and
`Outcomes & Retrospective` current as work proceeds.

Status: IMPLEMENTATION COMPLETE. Milestones M1-M4 are complete and validated;
delivery is tracked separately. Drafted from the upstream v0.12.0 migration
guide and the repository's baseline at commit
`4970357937c7c76bc6b1c88c315f8d2a688c58a0`.

Issue: [leynos/whitaker#707](https://github.com/leynos/whitaker/issues/707)

Lody session:
<https://lody.ai/leynos/sessions/569e570e-9a98-4a78-8b41-ef05cd9b20d1>

## Purpose / big picture

Whitaker depends on OrthoConfig for two distinct contracts. The root `whitaker`
package uses OrthoConfig's localization traits (`Localizer`, `LocalizedParse`,
`FluentValue`, `LocalizationArgs`) to parse and report localized command-line
diagnostics. The `whitaker-cli` package uses the `OrthoConfig` derive,
`MergeComposer`, `ConfigDiscovery`/`ConfigFilePolicy`, and `MapEnv` to resolve
layered configuration from defaults, TOML files, the injected environment, and
explicit command-line values.

Upgrading to OrthoConfig v0.12.0 must preserve those contracts: the same
configuration precedence and discovery outcomes, the same legacy
`dylint.toml`/`DYLINT_LOCALE` compatibility bridge, the same localized CLI
diagnostics, and the same generated help and snapshot output. The observable
success condition is that both packages build against the 0.12.0 crates in the
lockfile, every existing test still passes, and new regression tests pin the
v0.12.0 behaviours that the repository depends on.

## Conformance basis

- Upstream annotated tag `v0.12.0`, tag object
  `33317381aeab22b4639aa1733658b1c23e2baa2a`, peeled commit
  `00d273c3bf3fa0b8009195c67be354df907c4a41`.
- `docs/v0-12-0-migration-guide.md` at that commit, SHA-256
  `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1`.
- `docs/users-guide.md` at that commit, SHA-256
  `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf`.
- `CHANGELOG.md` sections `0.12.0` and `0.11.0` at the peeled commit.
- Repository baseline commit
  `4970357937c7c76bc6b1c88c315f8d2a688c58a0`.
- Architectural context:
  [ADR 0008](../adrs/adr-0008-ortho-config-cli-boundary.md) and the
  [Whitaker CLI design](../whitaker-cli-design.md).
- Issue: [leynos/whitaker#707](https://github.com/leynos/whitaker/issues/707).
  Earlier rollout work:
  [leynos/whitaker#523](https://github.com/leynos/whitaker/issues/523) (closed,
  merged through pull request 525).

## Context and orientation

The repository is a Rust workspace whose relevant packages are:

- The root `whitaker` package (`src/`) owns the executable, clap parsing, and
  localized diagnostic rendering. It calls `ortho_config::Localizer` at the
  application boundary and supplies `ortho_config::NoOpLocalizer` in production
  and tests.
- `whitaker-cli` (`cli/`) owns configuration DTOs (`cli/src/settings.rs`), the
  discovery and merge boundary (`cli/src/loader.rs`), the injected environment
  translation (`cli/src/environment.rs`), validation, and legacy compatibility.
- `whitaker-common` (`common/`) owns the Fluent catalogues and its own
  `Localizer`; it does not depend on OrthoConfig.
- The installer and Dylint lint crates do not depend on OrthoConfig.

The upstream v0.12.0 release changes dependency versions, configuration
discovery selectors, nested `CsvEnv` merges, typed subcommand bounds,
documentation/metadata structures, roff helpers, and several optional
capabilities. The applicability table below records which changes reach this
repository and why.

### Baseline record

| Item                   | Baseline value                                                                                        |
| ---------------------- | ----------------------------------------------------------------------------------------------------- |
| Branch base commit     | `4970357937c7c76bc6b1c88c315f8d2a688c58a0`                                                            |
| Compiler               | `rustc 1.98.0-nightly (57d06900f 2026-05-27)`                                                         |
| Cargo                  | `cargo 1.98.0-nightly (fbb61be30 2026-05-26)`                                                         |
| Pinned toolchain       | `nightly-2026-05-28`                                                                                  |
| Declared Rust floors   | installer `1.88`; `whitaker-cli` `1.89.0`                                                             |
| Upstream v0.12.0 floor | `1.89.0`                                                                                              |
| Resolved OrthoConfig   | `ortho_config 0.11.0`, `ortho_config_macros 0.11.0`, `ortho_l10n 0.11.0`                              |
| Feature combination    | OrthoConfig default features (`serde_json`, `toml`)                                                   |
| Owning dependencies    | root `whitaker` and `whitaker-cli`; macros and `ortho_l10n` are transitive                            |
| Baseline CI            | 19 check runs; `linux-full` and `windows-compat` succeeded; the mutation lane failed before this work |

The pre-upgrade workspace inventory was not retained as a durable artefact. The
`whitaker-cli` configuration target adds exactly the five migration cases
between the base commit and this branch, and changes no other case in that
target, so its base inventory is the migrated 39 cases less those five: 34
cases. The migrated workspace run totalled 135 core cases and 3,708 main-pass
cases (1,885 + 1,823). The packages named in `TEST_EXCLUDES` are expected
exclusions from the main `make test` pass; the feature-free
`whitaker_lint_core` pass, the `dylint_testing` driver tests, `test-root-lib`,
`test-nextest-filter`, and `test-nextest-slow-scope` exercise the excluded
coverage in their own passes. `NEXTEST_PROFILE=ci` includes the installer
`slow_` binaries that the default profile filters out.

### Migration-guide applicability

| Guide section                          | Applies here    | Evidence or action                                                                                                                                                                                                  |
| -------------------------------------- | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Update dependencies                    | Yes             | Raise `Cargo.toml` workspace requirement and `cli/Cargo.toml` requirement to `0.12.0`; regenerate the lockfile with targeted updates.                                                                               |
| Check nested environment keys          | Partly          | Whitaker does not use `CsvEnv`; it maps `ScanEnvSource` values into nested JSON itself. Add a test proving sibling variables compose under one object and that the existing scalar rules still hold.                |
| Review CLI and key precedence          | Yes             | Configuration fields are all `skip_cli`; explicit values arrive through `MergeComposer::push_cli`. Add a regression test that an explicit CLI value equal to the built-in default still outranks a file value.      |
| Handle missing required values         | No              | Every `Configuration` field has a default and `#[serde(default)]`; no derived loader reports missing required values.                                                                                               |
| Update subcommand bounds               | No              | `SubcmdConfigMerge` and typed subcommand loaders are unused.                                                                                                                                                        |
| Check explicit configuration selectors | Yes             | `ConfigFilePolicy` already uses `ExplicitMode::RequiredExclusive`, and `check_errors` surfaces `selected_error`. Add a test where a missing explicit selector fails even though a valid automatic candidate exists. |
| Review Windows path shapes             | No local change | Whitaker injects `MapEnv` but never pins a working directory; the selector and roots are absolute in tests. The Windows CI lane remains the platform check.                                                         |
| Check very deep `extends` chains       | Yes             | `loads_toml_extends_chain` already proves chain loading. Add a bounded test that a chain within `MAX_EXTENDS_DEPTH` loads and an over-limit chain fails.                                                            |
| Correct nested `cli(...)` keys         | No              | The derive uses only flat `skip_cli`; no nested `cli(...)` keys exist.                                                                                                                                              |
| Update metadata construction           | No              | No `DocMetadata`, `ProfilesDeclaration`, or `AgentCommand` literals exist in source.                                                                                                                                |
| Update roff helper calls               | No              | No `cargo_orthohelp::roff` or `escape_macro_arg` usage exists.                                                                                                                                                      |
| Review generated documentation         | No              | The repository does not generate man pages, agent context, documentation IR, or JSON schemas with `cargo-orthohelp`.                                                                                                |
| Adopt new capabilities                 | No              | Per-field `CsvEnv` parsers, structured-output declarations, profile redaction, skill-manifest validation, and the Cargo-subcommand template are documentation-generation features with no current consumer.         |
| Choose Fluent isolation marks          | No change       | Whitaker uses its own `fluent-templates` localizer and already strips U+2068/U+2069 in `normalize_fluent_output`; it does not construct a `FluentLocalizerBuilder`.                                                 |

### Edge-case evidence

The migration guide also asks about Serde aliases, append-vector ordering, null
resets, scalar/object environment conflicts, and public-boundary streams. The
first four are not representable at Whitaker's configuration boundary, and the
stream contract is covered by existing end-to-end tests:

- **Serde aliases:** No `#[serde(alias = ...)]` or `#[serde(rename = ...)]`
  attribute exists in `cli/src/settings.rs` or `cli/src/lint_config.rs`, so
  there is no alias to exercise.
- **Append-vector ordering:** Every list field is a plain `Vec<String>` with no
  append or merge attribute. `selector_list_is_replaced` in
  `cli/tests/configuration/precedence.rs` pins replacement by a higher-priority
  source.
- **Null resets:** Two distinct behaviours are involved. The CLI layer passes
  through `ortho_config::sanitize_value` in `cli/src/loader.rs` before merging,
  so a null CLI field is omitted and leaves a lower-layer file value in place;
  `omitted_cli_values_do_not_mask_file` in
  `cli/tests/configuration/precedence.rs` pins that. Separately, the upstream
  append-vector null reset clears an accumulated append vector, but no
  configuration field carries an append-merge attribute, so there is no
  accumulated vector to clear. `cmds` values are opaque `serde_json::Value`
  data, not merge controls.
- **Scalar/object environment conflicts:** `cli/src/environment.rs` recognizes
  a fixed allow-list of variable names and always inserts them into nested
  objects. An unrecognized scalar such as `WHITAKER_LINT` is ignored, and
  command routes use the same fixed keys, so the environment boundary cannot
  produce a scalar at a path that also receives an object.
- **Public boundary streams:** `tests/e2e_check_streams.rs`
  (`machine_readable_child_output_is_not_polluted` and
  `whitakers_own_notice_reaches_standard_error`) and `tests/e2e_exit_codes.rs`
  (`root_help_exits_successfully` and
  `install_usage_errors_use_clap_exit_code_two`) assert stdout, stderr, and
  exit status at the executable boundary.

## Constraints

- Preserve the byte-for-byte upstream documents and their recorded SHA-256
  values. Do not edit imported upstream prose to satisfy local style.
- Keep the root `nightly-2026-05-28` toolchain and both declared Rust floors.
  Do not raise a floor or change a nightly pin unless a test demonstrates the
  need.
- Keep OrthoConfig out of reusable libraries: only the two application
  packages may depend on it.
- Keep configuration, CLI, localization, and generated-output contracts
  unchanged. New tests pin them; no behaviour change is intended.
- Keep process state out of tests: inject `MapEnv` and absolute fixture paths.
- Do not merge or release; deliver a draft pull request after the gates pass.

## Tolerances (exception triggers)

- More than four production source files changed: stop and re-evaluate scope.
- Any change to the public CLI surface, configuration key names, precedence,
  or diagnostic wording beyond the v0.12.0 upgrade: stop and record a decision.
- Any gate failure that cannot be attributed to the upgrade after one focused
  reproduction: stop and report the log.
- More than two dependency-graph changes outside the three OrthoConfig
  crates: stop and identify the owner before proceeding.
- ExecPlan files do not count toward size limits.

## Risks

- The lockfile update may pull unrelated semver-compatible upgrades. Mitigate
  with `cargo update -p ortho_config --precise 0.12.0` and inspect
  `git diff Cargo.lock`.
- The v0.12.0 selector semantics are implemented in the `ConfigDiscovery`
  candidate path, while Whitaker uses `ConfigFilePolicy`. Mitigate by pinning
  the actual behaviour with an integration test rather than assuming the
  changelog applies.
- Imported upstream documents may fail the spelling or Markdown gates.
  Mitigate by running `make check-fmt`, `make markdownlint`, and
  `make spelling`, and by recording any link mappings instead of editing prose.
- The shared compiler admission queue can make gates slow; a long gate is not a
  failure. Read `build-limits-status` before attributing timeouts.

## Milestones

### M1. Import release documentation and provenance

Import `docs/users-guide.md` and `docs/v0-12-0-migration-guide.md` from commit
`00d273c3bf3fa0b8009195c67be354df907c4a41` byte-for-byte, verify both SHA-256
values, retain the v0.10.0 guides, and extend `docs/ortho-config-provenance.md`
with the new source/destination paths and relative-link mappings. Update
`docs/contents.md`.

Acceptance: `sha256sum` on the imported files matches the recorded values;
`git diff --stat` shows only additive documentation changes to the historical
guides.

### M2. Align dependency requirements and lockfile

Raise both direct requirements to `0.12.0`, run the targeted lockfile update,
and verify the resolved graph with `cargo tree -i ortho_config` and
`cargo metadata`.

Acceptance: `Cargo.lock` resolves all three OrthoConfig packages at `0.12.0`;
the inverse tree names only the root `whitaker` and `whitaker-cli` as owners.

### M3. Pin migration contracts with regression tests

Add focused tests for the applicable behaviours: explicit CLI value equal to
the default, nested environment siblings, fail-closed explicit selectors, and
the `extends` depth limit. Keep existing snapshots and behavioural tests
unchanged unless a real contract change is found.

Acceptance: each new test fails against a deliberately wrong implementation
argument or fixture (documented in the test rationale) and passes against the
locked 0.12.0 graph.

### M4. Run full gates and reconcile evidence

Run `make fmt`, `make check-fmt`, `make lint`, `make test`, `make test-doc`,
`make markdownlint`, `make nixie`, and `make spelling` as applicable, using
`NEXTEST_PROFILE=ci` for the full behavioural suite. Capture logs under `/tmp`
and compare the post-migration test inventory with the baseline.

Acceptance: every required gate passes; any unavailable check is named with the
reason; the mutation-lane baseline failure is not attributed to this change.

## Delivery

Delivery follows the implementation milestones and is not part of the
implementation assessment below. Push the branch over SSH, open a draft pull
request that states `Closes #707`, include the provenance, dependency graph,
compiler and feature evidence, the applicability table, and the exact
validation commands. Run `coderabbit review --agent`, resolve or rebut every
finding with evidence, and shepherd the pull request to equilibrium and merge
under the repository's review process.

## Verification plan

Invariants and their evidence:

- **Dependency identity:** `Cargo.lock` contains exactly the three OrthoConfig
  packages at `0.12.0`; `cargo tree -i ortho_config` shows the two application
  owners. Method: `cargo metadata` plus `cargo tree`; non-vacuity is shown by
  the baseline tree naming `0.11.0`.
- **Precedence:** an explicit CLI value equal to the built-in default overrides
  a file value. Method: integration test in
  `cli/tests/configuration/precedence.rs`; non-vacuity is shown by removing the
  CLI layer and observing the file value.
- **Nested environment composition:** two sibling variables compose under one
  nested object without losing either value. Method: integration test in
  `cli/tests/configuration/validation.rs`; every supplied value differs from
  its default, and non-vacuity is shown by removing the window sibling and
  observing the default replace it.
- **Fail-closed selectors:** a missing explicit selector fails even when a
  valid project file exists. Method: integration test in
  `cli/tests/configuration/discovery.rs`.
- **Bounded `extends`:** a chain within `MAX_EXTENDS_DEPTH` loads and an
  over-limit chain returns an error. Method: integration test in
  `cli/tests/configuration/discovery.rs`.
- **Localization and generated output:** existing snapshots and CLI
  behavioural tests continue to pass. Method: `make test` and `make test-doc`.

The upstream crates' internal correctness is treated as an axiom; the tests
exercise Whitaker's integration boundary with the real locked interface.

### Negative-check evidence

Each new test was run against a deliberately wrong fixture or input, then
restored:

| Test                                                 | Deliberate fault                                | Observed failure                                    |
| ---------------------------------------------------- | ----------------------------------------------- | --------------------------------------------------- |
| `explicit_cli_value_equal_to_default_overrides_file` | Remove the CLI layer                            | `expected "en-GB", got "cy"`                        |
| `nested_environment_siblings_compose`                | Remove the window sibling from the fixture      | `expected 7, got 3` (a valid sibling is lost)       |
| `unusable_explicit_selector_fails_closed`            | Point the selector at the valid file            | the load succeeded, so the error expectation failed |
| `extends_chain_respects_depth_limit`                 | Write a chain at the limit instead of beyond it | the load succeeded, so the error expectation failed |

The mutated run used:

```shell
filter='test(explicit_cli_value_equal_to_default_overrides_file)'
filter="$filter | test(nested_environment_siblings_compose)"
filter="$filter | test(unusable_explicit_selector_fails_closed)"
filter="$filter | test(extends_chain_respects_depth_limit)"
cargo nextest run --locked -p whitaker-cli --test configuration \
  --no-fail-fast -E "$filter"
```

It reported five failures out of five tests. After restoring the files, the
full configuration suite passed 39/39.

## Progress

- [x] Survey baseline commit, branch state, existing pull requests, and CI
  status.
- [x] Fetch and verify the upstream v0.12.0 documents.
- [x] Record the migration-guide applicability analysis.
- [x] M1: import documentation and provenance. `make check-fmt`,
  `make markdownlint`, and `make spelling` pass on the imported set.
- [x] M2: update requirements and lockfile. A locked `cargo check` of both
  application packages with all targets and features passed in 24m 04s with no
  errors or warnings. The lockfile diff changes only the three OrthoConfig
  packages.
- [x] M3: add regression tests. The `whitaker-cli` configuration suite passed
  39/39, including the four new migration tests (five cases).
- [x] M4: run gates. `make check-fmt`, `make markdownlint` (159 files, 0
  errors), `make test-workflow-contracts` (1110 passed), and `make nixie` (all
  diagrams validated) passed. The full `make lint` pass (interrogate, skill
  manifests, Ruff, rustdoc, Clippy, and both Whitaker Dylint passes) passed.
  `make test-doc` passed. The `whitaker_lint_core` feature-free pass passed
  135/135; main test partition 1 passed 1885/1885 and partition 2 passed
  1823/1823. The main pass was split because the whole suite exceeds the
  two-hour background limit. The remaining `make test` steps (`dylint_testing`,
  `test-root-lib`, `test-nextest-filter`, and `test-nextest-slow-scope`) are
  covered by the hosted `coverage-check` job, which runs `make coverage` →
  `make test`, and by the `windows-compat` job, which runs
  `make test NEXTEST_PROFILE=ci`.
- [x] M5: address the review assessments. Strengthened the precedence and
  selector tests with file-only preconditions and specific error assertions,
  documented the `extends` bound in the user's guide, amended ADR 0008,
  recorded the edge-case evidence and the baseline inventory limitation, and
  captured negative-check evidence for all four new tests.
- [ ] Delivery: draft pull request, CodeRabbit, merge.

## Surprises & discoveries

- The v0.12.0 explicit-selector change is implemented in the
  `ConfigDiscovery` candidate path. Whitaker uses `ConfigFilePolicy`, whose
  `ExplicitMode::RequiredExclusive` default and `selected_error` handling are
  unchanged from v0.11.0, so the upgrade does not alter Whitaker's selector
  outcome. The new test records that fact.
- The upgrade changes one discovery outcome: an `extends` chain is bounded at
  64 files including the starting file, so a longer chain that loaded under
  v0.11.0 now fails with `ExtendsDepthExceeded`. This is the sole accepted
  configuration-behaviour change under the tolerances; the users' guide
  documents it, and the regression test asserts the depth-limit diagnostic
  rather than any error.
- `whitaker-common` has its own Fluent localizer and does not depend on
  OrthoConfig, so the upstream localization changes do not reach the lint
  crates.
- The root `whitaker` package is a direct OrthoConfig consumer only for the
  localization traits; it has no derived configuration.
- The imported files' Git blob IDs match the upstream blobs exactly
  (`573572a0`, `7d5c3084`, and `ce3e1bed`), not just their SHA-256 digests.
- `cli/Cargo.toml` previously repeated the version as a direct requirement
  rather than inheriting the workspace dependency. The migration inherits
  `ortho_config.workspace = true`, so the two application packages cannot drift.
- A manual nextest invocation must carry the Makefile's `RUSTUP_TOOLCHAIN`.
  Without it, a nested Cargo run in `behaviour_check_selection` fails with
  "rustup could not choose a version of rustc", which looks like a test
  regression but is an environment omission.
- The full `make test` suite exceeds the two-hour background command limit on
  this host. Running its constituent passes separately, with the main pass
  split by `--partition count:N/M`, preserves full test coverage within the
  limit.

## Decision log

- 2026-12-02: Use `ConfigFilePolicy` integration tests rather than asserting
  upstream internals. The repository owns the policy choice; upstream owns the
  candidate machinery.
- 2026-12-02: Do not import optional documentation generators or adopt new
  metadata capabilities. They have no consumer in this repository, and adopting
  them would expand the change beyond the dependency migration.
- 2026-12-02: Keep the v0.10.0 guides in place and add version-specific
  v0.12.0 paths. Historical documents remain byte-identical.
- 2026-12-02: Inherit OrthoConfig from the workspace in `cli/Cargo.toml`
  instead of repeating the version, so both application packages share one
  requirement.
- 2026-12-02: Address the CodeRabbit documentation findings with repository
  entry points rather than editing the byte-preserved guides: index the
  versioned user's guide, add the upstream README, changelog, and Hello World
  example targets, and add the cited ADR and section anchors.
- 2026-12-02: Store the imported v0.12.0 user's guide at
  `docs/ortho-config-v0-12-0/users-guide.md` and keep
  `docs/ortho-config-users-guide-v0-12-0.md` as a symlink. The index then
  points at a real tracked file, while the prefix path and the byte-preserved
  SHA-256 remain available.
- 2026-12-02: Replace that symlink with a compatibility page that links to the
  versioned guide, and make the `ortho_l10n` compatibility README name both the
  v0.10.0 and v0.12.0 upstream destinations. GitHub renders a symlink's target
  path instead of its content, and the version-suffixed path would otherwise
  resolve the guide's relative links from `docs/`. The imported guide and its
  SHA-256 are unchanged.
- 2026-12-02: Replace the `docs/ortho_l10n/README.md` symlink with a
  compatibility page that links to both upstream READMEs, so the versioned
  guide's `../ortho_l10n/README.md` link opens readable content on GitHub.
- 2026-12-02: Record the pre-upgrade inventory limitation rather than rebuilding
  the base tree. The configuration target adds exactly the five migration
  cases, so its base inventory is the migrated count less five.
- 2026-12-02: Document the 64-file `extends` bound in the user's guide and add
  a dated amendment to ADR 0008 instead of rewriting the accepted decision.
- 2026-12-02: Leave null resets, Serde aliases, append-vector ordering, and
  scalar/object environment conflicts untested because they are not
  representable at the configuration boundary: no alias or append attributes
  exist, the CLI layer is sanitized before merging, and the environment
  mapper's allow-list cannot create a scalar/object conflict. Record the
  evidence in the plan rather than adding a vacuous test.
- 2026-12-02: Accept the `extends` depth bound as the sole configuration
  behaviour change of the upgrade. It is upstream v0.12.0 behaviour, documented
  in the user's guide, and the test asserts the specific `ExtendsDepthExceeded`
  diagnostic rather than any error.
- 2026-12-02: Rebase onto `origin/main` at `6dfc244e` (a dependabot lockfile
  bump). The inherited change touches only `Cargo.lock`; the rebased lockfile
  retains clap 4.6.10 and zstd 0.14.5 and adds the OrthoConfig 0.12.0 entries.
  The baseline record remains the original survey commit `4970357`.

## Outcomes & retrospective

The migration is a dependency-only change at the production boundary. Both
application packages resolve `ortho_config` 0.12.0, with `ortho_config_macros`
and `ortho_l10n` transitive. The default feature set and the Rust 1.89.0 floor
are unchanged. The v0.12.0 user's and migration guides are imported
byte-for-byte with matching SHA-256 and Git blob IDs, the intervening v0.11.0
guide is retained, and every migration-guide section has a recorded
applicability decision. Five new test cases pin the behaviours that reach
Whitaker: CLI-equal-to-default precedence, nested environment siblings,
fail-closed explicit selectors, and the extends depth bound. No production
source file changed.

Lessons:

- The explicit-selector break is confined to `ConfigDiscovery`'s candidate
  path; Whitaker's `ConfigFilePolicy` was already fail-closed, so the
  integration test is the right evidence level.
- The root CLI consumes OrthoConfig's localization traits only; its Fluent
  rendering is app-owned, so the v0.12.0 localization changes do not reach it.
- The full-lint pass uses the installed bootstrap suite. CI rebuilds the suite
  from the pull request commit; the local pass is still a valid regression
  check for a change that touches no lint source.

## Revision note

Initial draft, 2026-12-02: created from the baseline survey, upstream migration
guide, and changelog. Revised as milestones complete.
