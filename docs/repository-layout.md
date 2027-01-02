# Repository layout

This document is for contributors who need a quick map of the Whitaker
repository before changing code, tests, packaging, or documentation.

## Workspace overview

Whitaker is a Cargo workspace with shared infrastructure at the repository
root, reusable support code in `common/`, production lint crates under
`crates/`, installer code in `installer/`, and supporting test and
documentation material alongside them. The root `Cargo.toml` and `Cargo.lock`
define the workspace, while the root `Makefile` provides the canonical
developer entry points for formatting, linting, testing, publishing checks, and
formal verification helpers.

## Top-level directories

| Path         | Purpose                                                                                                                                                                                                                                              |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `.cargo/`    | Cargo configuration shared across the workspace.                                                                                                                                                                                                     |
| `.config/`   | Project configuration such as the nextest profile and test filters.                                                                                                                                                                                  |
| `.github/`   | Continuous Integration (CI), release, and automation workflows.                                                                                                                                                                                      |
| `common/`    | Shared analysis, diagnostics, localization, decomposition, paragraph statement I/O, and test-support code used across multiple lint crates.                                                                                                          |
| `crates/`    | Individual lint crates, selected vendored `rustc_*` compatibility crates, and support crates such as clone-analysis and SARIF output.                                                                                                                |
| `docs/`      | User, developer, design, roadmap, decision-record, and planning documentation.                                                                                                                                                                       |
| `installer/` | The `whitaker-installer` crate, packaging logic, and installer-specific behaviour tests.                                                                                                                                                             |
| `scripts/`   | Repository automation for release assets, crate publication, local binstall verification, checksums, Markdown formatting, Kani, and Verus setup and execution.                                                                                       |
| `skills/`    | Agent-facing skills that document repeatable maintenance and remediation workflows. Each skill is a directory whose `SKILL.md` frontmatter is an Agent Skills manifest, validated by `make skill-manifest-check`.                                    |
| `spikes/`    | Standalone Cargo workspaces deliberately outside the root workspace members. `spikes/rewrite-materialization/` holds the ADR 0007 rewrite-substrate spike; see its `README.md`.                                                                      |
| `src/`       | Root `whitaker` CLI: parsing and routing in `src/cli/`, the `check` command and its flow in `src/cli/check/`, the application boundary in `src/ports/mod.rs` and `src/ports/check/`, and installer, process and `check` adapters in `src/adapters/`. |
| `suite/`     | The suite crate used to package and expose the lint set coherently.                                                                                                                                                                                  |
| `tests/`     | Root CLI integration, behaviour, packaging, and workflow tests.                                                                                                                                                                                      |
| `vendor/`    | Locally patched third-party crates whose tests and linting are part of the workspace gates.                                                                                                                                                          |
| `verus/`     | Verus proof sidecars and formal verification experiments.                                                                                                                                                                                            |

*Table 1: Top-level repository layout.*

## Shared repository files

- `AGENTS.md` defines repository-wide working rules for automated contributors.
- `README.md` provides the public-facing project overview and quick start.
- `Makefile` is the canonical entry point for local validation commands such as
  `make check-fmt`, `make lint`, `make test`, `make markdownlint`, and
  `make nixie`.
- `rust-toolchain.toml` pins the Rust toolchain used across development and CI.
- `.markdownlint-cli2.jsonc`, `clippy.toml`, and `dylint.toml` capture
  repository linting and formatting policy.

## Rust workspace layout

### `common/`

The `common/` crate holds reusable building blocks that would otherwise be
duplicated across lint crates. Its `src/` tree contains shared diagnostics,
complexity metrics, decomposition advice, async-trait family analysis,
internationalization helpers, and test-support utilities. Its `tests/` tree
contains behaviour-driven coverage for those shared building blocks.

### `crates/`

The `crates/` directory contains the individual lint implementations and a
small set of support crates:

- Lint crates such as `bumpy_road_function/`,
  `conditional_max_n_branches/`, `function_attrs_follow_docs/`,
  `macro_aware_cognitive_complexity/`, `missing_docs_in_test_functions/`,
  `module_max_lines/`, `module_must_have_inner_docs/`,
  `no_expect_outside_tests/`, `no_std_fs_operations/`,
  `no_unwrap_or_else_panic/`, `rstest_helper_should_be_fixture/`,
  `single_binding_paragraph/`, `string_continuation_style/`, and
  `test_must_not_have_example/`.
- Support crates such as `whitaker_clones_core/`, `whitaker_sarif/`, and
  `whitaker_lint_core/`, which owns the compiler-private driver and UI harness.
- Pure-domain crates such as `whitaker_string_literals/`, which hold the
  classification, fact, and rewrite logic for a lint with no dependency on the
  compiler, so it can be unit tested, property tested, and formally verified
  without a Dylint driver.
- Vendored compatibility crates such as `rustc_ast/`, `rustc_hir/`,
  `rustc_hir_typeck/`, and other `rustc_*` crates used to align with the Rust
  compiler interfaces Whitaker targets.

Most lint crates follow a repeatable shape with `src/` for implementation,
`tests/` for crate-specific tests, and `ui/` fixtures for compiler-diagnostic
testing. Some crates also include locale-specific UI directories or `examples/`
where the lint needs extra coverage material.

A lint of any complexity splits into a compiler adapter and a pure-domain crate.
`string_continuation_style/` is the first to take that shape: its `driver/`
module holds the `EarlyLintPass`, source recovery, and diagnostic emission,
while every decision about whether a continuation may become `concat!()` lives
in `whitaker_string_literals/`. The dependency runs one way — the adapter
depends on the domain crate — and `whitaker_string_literals/` has no
compiler-private `rustc_private` dependency. Its one `rustc_*` dependency is
`rustc_lexer`, a standalone crate published on crates.io that carries no
compiler internals.

`macro_aware_cognitive_complexity/` splits the same way, with one more
boundary. Its `driver/` module selects a body, reduces it to an ordered event
stream, and emits the diagnostic, while `policy/` holds the compiler-free
arithmetic. Both depend inward on `whitaker_common::node_origin`, which owns
the authored-versus-generated policy; the rustc adapter for that policy lives
with the other compiler-private code in `whitaker_lint_core/`.

`missing_docs_in_test_functions/` also splits into a `policy/` kernel and a
`driver/` adapter, but its policy is crate-private rather than shared: the fact
enums name this lint's six gates, and the developers' guide forbids another
lint importing them. The adapter is the suite's only pre-expansion pass, so its
`driver/` module also owns the balanced container stack that records the
enclosing item tree.

### `installer/`

The `installer/` directory contains the `whitaker-installer` crate. Its `src/`
tree covers command-line parsing, staging, dependency resolution, artefact
handling, and install workflows. Its `tests/` tree contains larger behaviour
suites, feature files, and workflow-oriented checks that exercise the installer
as a product rather than only as a library. The crate declares Rust 1.88 as its
minimum supported Rust version; the root `Makefile` target
`installer-msrv-check` calls `scripts/check_installer_msrv.py` for the locked
staged-common packaged-crate install and `--version` smoke check under that
toolchain. `installer/consumer/canary.rs`, like `common/consumer/canary.rs`, is
the program that the
[fresh consumer check](developers-guide.md#fresh-consumer-check) builds against
the packaged crate.

Within `src/clippy_snapshot/`, `policy.rs` holds the acceptance rules as pure
functions over evidence, `selection.rs` the pure revision kernel, `ports.rs`
the driven ports, `git.rs` and `store.rs` their adapters, and `verify.rs`,
`install.rs`, and `provision.rs` the orchestration. Tests follow the same split:
`policy_tests.rs` for values, `orchestration_tests/` with the scripted ports in
`fakes.rs`, and real-Git adapter tests in `git_tests.rs` (failures, scratch
cleanup, head listing), `git/listing_tests.rs` (listing parsing),
`store_tests.rs` (the record, lock, and staging contracts), and
`verify_tests.rs` and `tests.rs` (repository and filesystem workflows).

### `src/` and `suite/`

The repository root `src/` directory contains the `whitaker` executable and the
CLI library. `src/cli/` owns parsing, routing, and exit policy;
`src/cli/check/` holds the `check` command, its pure repair policy
(`policy.rs`), its forwarded-argument assembly (`argv.rs`), its exit contract
and reason keys (`exit.rs`), its localizable sentences (`messages.rs`), and the
`CheckPorts` flow with its Kani harnesses (`flow/`). `src/ports/mod.rs` defines
the application boundary — `check.rs` for the service trait, `classify.rs` for
the readiness vocabulary, `decision.rs`, `outcome.rs`, `direct_path.rs` and
`verbosity.rs` for the values that cross it — and `src/adapters/` connects that
boundary to installer and process operations, with `src/adapters/services.rs`
owning the composition root that snapshots the process environment once per
invocation and `src/adapters/check/` owning the `check` readiness
(`preflight.rs`), run, repair and telemetry. `src/library_path/` holds the pure
Dylint library-path rules, and `src/adapters/library_path/listing.rs` is the
read-only filesystem seam those rules judge. The port layer depends on neither
the command layer nor the adapters, no adapter depends on the command layer,
and the pure library-path rules depend on nothing above them; the command layer
may import adapter telemetry, and
`tests/workflow_contracts/port_dependency_test.py` pins all four directions.
The adapter's `classify_candidate` shares the pure classification rules, so one
metadata classification serves both the readiness check and library-path
resolution. The compiler-private Dylint driver lives separately in
`crates/whitaker_lint_core/`. The `suite/` crate packages the lint set as an
integrated suite and carries its own source and tests.

### `vendor/`

The `vendor/` directory contains a local patch to `dylint_testing` 6.0.1. Its
example-target parser recognizes compiler commands with Cargo wrappers, so UI
tests can preserve configured wrappers and compiler admission.

## Testing and verification assets

- `tests/` holds behaviour-driven and end-to-end tests for the root CLI and its
  packaging metadata, feature files, and workflow validation support.
- The Dylint UI harness lives in `crates/whitaker_lint_core/src/testing/ui/`;
  each lint crate stores fixtures in its own UI directories.
- `common/tests/` and the per-crate `tests/` directories hold crate-scoped
  behavioural and integration coverage.
- `scripts/check-markdown-format.sh` verifies the canonical Markdown formatter
  output without modifying source files; its process tests live in
  `scripts/tests/test_check_markdown_format.py`.
- Per-crate `ui/`, `ui-cy/`, `ui-gd/`, and similar directories store compiler
  fixture inputs and expected diagnostics.
- `scripts/run-kani.sh` and `scripts/run-verus.sh` are the entry points for the
  formal verification tooling described in the developer documentation.
- `scripts/check_glibc_baseline.py` verifies that repository-published
  GNU/Linux ELF artefacts do not exceed the release's declared glibc baseline.
  Release workflows pass explicit, already-built files; the script does not own
  building, packaging, extraction, or process smoke tests.
- `verus/` stores proof-focused material that sits alongside, rather than
  inside, the production crates. The paragraph I/O proof is split across
  `verus/paragraph_io_*.rs`, with `paragraph_io_summary.rs` as the module root.
  `verus/rewrite_edit_plan.rs` models the rewrite spike's edit-plan kernel;
  `make verus-rewrite-edit-plan` runs it.

## Documentation and planning assets

- `docs/users-guide.md` is the primary user-facing guide.
- `docs/developers-guide.md` is the primary maintainer-facing guide.
- `docs/contents.md` is the documentation index and should be updated whenever
  documents are added, removed, or renamed.
- `docs/roadmap.md` tracks longer-running product and implementation work.
- `docs/adrs/` stores local architectural decision records and upstream
  compatibility entry points; local records use `adr-nnnn-title-slug.md`.
- `docs/rfcs/` stores requests for comments, one file per proposal, named
  `rfc-nnnn-title-slug.md`.
- `docs/execplans/` stores execution plans for branch-specific tasks and larger
  follow-up efforts.

## How to orient quickly

When starting unfamiliar work, use this sequence:

1. Read `AGENTS.md` for repository-wide contribution rules.
2. Read `docs/contents.md` to find the user, developer, design, and roadmap
   documents relevant to the task.
3. Use this repository layout document to locate the code, tests, fixtures, and
   scripts that implement the area you need to change.
4. Use the `Makefile` targets rather than ad hoc command sequences when
   validating changes.
