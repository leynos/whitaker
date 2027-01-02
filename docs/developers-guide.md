# Whitaker Developer's Guide

This guide is for contributors who want to develop new lints or work on
Whitaker itself. For using Whitaker lints in a project, see the
[User's Guide](users-guide.md).

## Prerequisites

- Rust nightly toolchain (version and components specified in
  `rust-toolchain.toml`; `rustup` installs them on first use in the workspace).
  The component list includes `rust-analyzer` for editor support, alongside
  `rustfmt`, `clippy`, `rustc-dev`, `llvm-tools-preview` and `rust-src`.
- `jq` for extracting package metadata in release dry runs
- Python 3.12 or newer for workflow tests, release checks, and safe extraction
  in `installer-msrv-check`
- `cargo-dylint` and `dylint-link` installed:

  ```sh
  cargo install cargo-dylint dylint-link
  ```

  (`make publish-check` provisions these automatically at the pinned versions;
  see [Pre-publish validation](publishing.md#pre-publish-validation).)

CI also installs or provides job-specific tools such as `cargo-nextest`, `uv`,
Nixie, and Merman before running the targets that need them. Local runs of
those targets require the same tools on `PATH`.

### Installer compatibility

The workspace builds with the nightly toolchain pinned in
`rust-toolchain.toml`, but the published `whitaker-installer` supports Rust
1.88 and newer. Run the following check after changing the installer, its
dependencies, or packaging:

```sh
make installer-msrv-check
```

The target copies the workspace into the scratch directory described below,
packages `whitaker-common` there, and uses a command-scoped Cargo patch to
verify and install the packaged `whitaker-installer` with Rust 1.88. It
extracts the installer outside both source and copied workspaces, checks that
the normalized archive manifest contains only the registry version of
`whitaker-common`, and runs the installed binary's `--version`. The scratch
directory, with its lockfile and patch, is removed on exit; neither changes
source manifests or enters the published archive. This keeps a lockstep
version-bump pull request green before the common crate exists on crates.io
while retaining a real packaged-source build. The script
`scripts/check_installer_msrv.py` owns only this MSRV check; other release and
registry publication checks remain in their existing targets. Within that
script, the manifest validator owns its package-override and local-root
predicates; they compose only for the packaged installer archive and must not
validate source manifests or Cargo configuration.

The minimum lives in one place, `rust-version` in `installer/Cargo.toml`. The
check reads it to select its toolchain; `ci.yml` installs the matching
`<rust-version>.0` toolchain and names it in the tools cache key, and
`ubicloud_tool_provenance_test.py` and `test_ci_workflow.py` hold those two
literals equal to the manifest, so raising the minimum is a manifest edit plus
the two workflow literals.

The scratch directory is `INSTALLER_MSRV_DIR`, and `make publish-check` uses
`PUBLISH_CHECK_DIR` in the same way. Both are fixed paths in the user's cache
directory, `$XDG_CACHE_HOME/whitaker/scratch` (or `~/.cache/whitaker/scratch`),
named after the target plus the first 16 hex digits of the SHA-256 of the
checkout's path, for example `~/.cache/whitaker/scratch/installer-msrv-<id>`.

- They are not `mktemp` directories, because sccache keys a compilation on its
  absolute paths. When each run named a fresh directory, every compilation in
  these two targets missed on every run: a per-step probe of `linux-full` (run
  36126452531) found 151 recurring Rust misses in the MSRV check and 189 in the
  publish check, all 340 that lane missed.
- They are not under the workspace, because Cargo walks up from the extracted
  package it installs, finds the root `Cargo.toml`, and refuses to build.
- They are not in a shared temporary directory, because the recipes clear them
  first, and another user could pre-create or swap a tree there.
- Before either recipe clears anything, it creates the root with mode `700` if
  it is missing, and stops unless the root belongs to the current user and no
  one else can write to it. `XDG_CACHE_HOME` can point anywhere, so the
  location alone proves nothing.
- The digest keeps the name short and distinct: two checkouts never share a
  tree however their paths are spelled, while one checkout gets the same tree
  on every run.

`stable_build_dirs_contract_test` expands both recipes with `make -n` under a
supplied `HOME` and `XDG_CACHE_HOME`, and refuses any other directory. Two
concurrent runs of one of these targets in the same checkout would still share
a tree, so do not run them in parallel.

### Fresh consumer check

The installer check above, like every other gate, builds with this repository's
lockfile. A user does not inherit it: `cargo install` without `--locked`, and a
project that depends on one of the crates, get the newest dependencies Cargo
picks. The `Fresh consumer` workflow builds what they would get. It uses the
shared
[`fresh-consumer`](https://github.com/leynos/shared-actions/tree/main/.github/actions/fresh-consumer)
action, which packages the crates and builds each one in a new resolver-2
workspace, with no lockfile or resolver setting, on exactly the Rust version it
declares. The only substitution is that the three crates resolve to each
other's packaged archives. A resolver-3 build of the same consumer is reported
for comparison and never changes the verdict.

Table: What the fresh consumer check builds

| Crate                | `rust-version` | Canary                         | Features                   |
| -------------------- | -------------- | ------------------------------ | -------------------------- |
| `whitaker-common`    | 1.88           | `common/consumer/canary.rs`    | default                    |
| `whitaker-installer` | 1.88           | `installer/consumer/canary.rs` | default, `test-support`    |
| `whitaker`           | 1.91           | `src/main.rs`                  | default (it has no others) |

Each crate declares its own row in `[package.metadata.df12.consumer]` in its
`Cargo.toml`. The canary for `whitaker` is the shipped entry point, because its
users install the program; it is built and not run. A feature that enables an
optional dependency, or names `dependency/feature`, must be added to a feature
set or to `internal-features` with a reason, or the check fails.

The workflow runs on pull requests that change a `Cargo.toml` or a canary, on
pushes to `main` that change a published crate, and weekly, because a
dependency's release can break a user with no change here. A weekly failure
opens an issue. The check is not required. If it is made required, replace the
`paths` filter with a job-level condition, because a required check that never
starts blocks the pull request.

When it fails, the job summary names the dependency, the Rust version it needs
and the path that brings it in. Report that, and choose between them: require a
dependency version that supports the declared minimum, drop the dependency, or
raise `rust-version`. Raising a declared minimum is a compatibility decision
for the maintainer. Do not make the check pass by pinning `Cargo.lock` or by
changing the resolver, because neither reaches a user. The root crate's
`cargo_metadata` requirement is an example of the first choice: it stays on
0.19, because later versions need a `cargo-platform` whose patch releases keep
raising their minimum Rust version.

### Linux release compatibility

Published x86_64 GNU/Linux installer, dependency, and lint artefacts target the
Ubuntu 22.04 glibc baseline and must not require a version newer than
`GLIBC_2.35`. The release workflows enforce that contract by inspecting ELF
version-needs metadata with `readelf`, rather than relying on a runner label.
The label is pinned as well, by the placement contracts described under
[Runner placement policy](#runner-placement-policy), but as a second lock
rather than as the enforcement: the metadata check is what would catch a
dependency raising the floor on an unchanged image.

Use the checker locally after changing a Linux release build or its
dependencies:

```sh
scripts/check_glibc_baseline.py --maximum-glibc GLIBC_2.35 <ELF>...
```

`readelf` must be available on `PATH`. The rolling-release workflow runs the
checker before upload; tagged releases download the packaged installer and
every dependency archive named by `installer/dependency-binaries.toml`, then
inspect their executable payloads before publishing. `make test-glibc-baseline`
runs the checker’s acceptance, rejection, and generated parser/invariant tests;
the Linux CI lane executes that target.

## CLI configuration boundary

The `whitaker-cli` application package owns the OrthoConfig v0.12.0 source
boundary. It is a configuration foundation, with no executable or command
dispatch. The root CLI integration can construct `Sources` with its selected
command, optional file selector, injected discovery and scan environments, and
explicit CLI values; `load_with_sources` borrows that `Sources` value and
returns validated settings and notices, so the caller keeps ownership and can
reuse the handle. The loader merges the OrthoConfig DTO and then converts it
into `ValidatedSettings`: conversion rejects unsupported colour and progress
policies and applies the same normalization policy as the lint crates, so
callers never observe out-of-range tuning values. The executable owns
localization, presentation, and exit statuses. Neither the configuration
package nor reusable lint libraries print notices or terminate processes.

`Sources` keeps environment lookup and enumeration separate so tests can use
`MapEnv` and an isolated project root without changing the process environment.
The loader resolves one file chain, maps legacy names to their canonical shape,
and overlays each source in precedence order. The package's private command
namespace table is shared by file validation and environment mapping; add a
planned namespace there before using it in either source. The environment
adapter's private name and setting-path types keep source identifiers distinct
from their values; they are scoped to that adapter. A command namespace is
applied within its own source before the next source is merged. Keep the
application package on Rust 1.89.0 and the Dylint workspace on its separately
pinned nightly. The release uses OrthoConfig's default features.

## Shared diagnostic localization

`whitaker-common::i18n` owns shared label and message resolution, fallback
reporting, and Fluent output normalization. Lint crates own their message keys,
arguments, and fallback wording; use `LabelResolution` to pair the message
context with an attribute for `safe_resolve_label`, and use
`safe_resolve_message_set` for a primary/note/help set. These helpers remove
Fluent's U+2068 and U+2069 isolation marks while preserving U+FFFD, which
signals an unresolved placeable. Add lint-specific fallback text at the call
site, and extend the common helpers only for policy reused across lint crates.

`I18nError` distinguishes an absent key (`MissingMessage`) from a message whose
arguments do not fit it (`Format { key, locale, errors }`). `Format` names the
offending variable through Fluent's error text. Exhaustive matches on
`I18nError` must handle both variants; a match that only handles
`MissingMessage` stops compiling, which is the intended migration signal. The
[0.4.0 migration guide](migrations/0.4.0.md) records the added variant as a
breaking change.

A formatting failure in the requested locale is reported to the lookup observer
even when the `en-GB` fallback renders usable text. The collecting observer
used by the safe helpers logs one `log::warn!` event and forwards a bounded
report to `report_bug`.
[ADR 0015](adrs/adr-0015-brain-trust-lint-driver-interfaces.md) records that
`log` is inert inside a Dylint cdylib, so production lint drivers pass
`whitaker_lint_core::report_internal_warning`, which emits a spanless rustc
warning; tests observe the collector or the reporter directly rather than
installing a logger.

The embedded registry parses every resource on first use and panics, naming the
locale and file, when a resource is malformed or defines a duplicate identifier.
`common/build.rs` rejects root-level `.ftl` files and nested directories that
contain `.ftl` files, so the generated manifest models the shipped layout
exactly.

Catalogue tests can call
`whitaker_common::i18n::testing::render_without_fallback` to render a key or
`key.attribute` in the localizer's own locale. The helper never falls back, so
it reports a missing or unformattable pattern directly.

## Running Tests

Run the test suite from the workspace root:

```sh
make test
```

This executes unit, behaviour, and UI harness tests. The shared target enables
`rstest` fixtures and `rstest-bdd` scenarios.

`make test` first runs `make fetch`. That online preparation step uses
`cargo fetch --locked` for the workspace, then prepares the pinned Dylint
driver via `dylint_testing`'s `warm_driver` example. It also saves full
workspace metadata for Nextest and `--no-deps` metadata for `cargo-llvm-cov`.
`make coverage` inherits the same preparation through its `make test` call. The
test recipe repeats preparation on a warm cache so direct local invocations and
CI follow the same path. The decision, its manifest-error policy, and the
package-cache limitation are recorded in
[ADR 0011](adrs/adr-0011-offline-test-execution-with-prepared-metadata.md);
issue #543 tracks the contention that no Cargo flag can remove.

`dylint_testing::prepare_driver` is the library entry point behind the
`warm_driver` example. It returns the path to the driver for the pinned
toolchain and is fallible: the returned error carries the preparation context
when the driver cannot be found or built, so a caller can report which step
failed rather than only that preparation did. Call it once and pass the result
on; re-deriving the keyed directory duplicates the work and can disagree with
the slot the build actually used.

For a direct Nextest run, prepare first and pass the saved metadata file. Keep
the test process tree offline and invoke the `cargo-nextest` binary directly.
Pass the Cargo executable and active Rustup toolchain explicitly so nested
tests use the same toolchain. A direct invocation can use:

```sh
# `make dylint-env` prints one `NAME=value` line per variable. Reading each
# line rather than evaluating it keeps a path containing spaces or shell
# metacharacters literal, because nothing is re-parsed by a shell.
while IFS='=' read -r name value; do export "$name=$value"; done \
    < <(make dylint-env)
make fetch
CARGO="$(command -v cargo)" \
RUSTUP_TOOLCHAIN="$(rustup show active-toolchain | cut -d' ' -f1)" \
CARGO_NET_OFFLINE=true cargo-nextest nextest run --locked \
    --cargo-metadata target/dylint-warmup/nextest-cargo-metadata.json
```

`make dylint-env` prints the keyed `DYLINT_CLIPPY_REPO` and
`DYLINT_DRIVER_PATH` the Makefile uses; the `export` in the snippet puts them
in the environment Nextest passes to its children. Without them the warm-up
writes to a default driver directory the direct run would not read, and the
offline test process would try to build a second driver with no network access.

The Make test recipe uses the same offline environment. Directly owned nested
Cargo calls use `--frozen`; trybuild and similar tools inherit
`CARGO_NET_OFFLINE=true`, which lets them create temporary lockfiles without
network access. The nested Cargo calls in the macro-aware cognitive-complexity
tests (`cargo.rs`, `run.rs`, `feature_matrix/projects.rs` and
`feature_matrix/runs.rs`), the `whitaker_clones_core`
`build_script_integration` helper (`cargo_command`) and the suite
`macro_aware_smoke` build each set `CARGO_NET_OFFLINE=true` on the command
itself, in addition to `--frozen` or `--offline` where those apply. These tests
need the registry cache that `make fetch` fills, so run `make fetch` before
running them directly. Nextest reads the prepared metadata file instead of
starting a Cargo metadata process during test execution. For coverage, the
small test driver answers a `--no-deps` metadata query from the prepared file
and routes the Nextest request to the standalone executable. A query that asks
for the full dependency graph still reaches the real Cargo, because the
prepared file would answer it with an incomplete document.

The driver's routing lives in `dylint_testing::cargo_test_driver`, so it is
tested as a library rather than only through the example binary.
`vendor/dylint_testing/tests/cargo_test_driver.rs` calls the entry point
directly: it checks the served metadata bytes, the exit status propagated from
Cargo, and the failures for a missing cache or a missing `CARGO_REAL`. Its
`executable` sibling starts the built example, which is the only way to observe
environment resolution, the process exit status, and the stderr a caller
actually sees. The module's unit tests cover command construction, including
joined, separate, repeated, and malformed `--manifest-path` arguments. A
selector counts as the prepared one only when it resolves to the prepared
workspace's root `Cargo.toml` and that file can be opened. A manifest that is
missing or unreadable is left foreign, so the real Cargo reports the problem
instead of the driver answering from metadata that describes it, and Nextest
routing keeps the selector it would otherwise drop. The prepared workspace's
own root manifest must also be readable before its metadata is served, so a
request with no selector cannot be answered for a workspace whose manifest is
gone or inaccessible. `make test` runs the library tests, the integration
tests, and the example together.

The driver's observable surface is deliberately small: prepared metadata bytes
on stdout, its own operation-named error on stderr when a failure happens
before a child exists, and the child's inherited diagnostics and exit status
otherwise. It adds no `tracing` or `metrics` instrumentation. The crate is a
patched vendored copy of `dylint_testing` 6.3.0, so new instrumentation
dependencies would widen a vendored dependency surface that exists only to
carry a few local patches, and a library cannot install the subscriber those
events would need. The process boundary is asserted by the integration tests
instead, which is stronger evidence for a short-lived shim than sampled
telemetry.

If a nested command needs an unfetched crate, Cargo fails with an error like:

```text
error: failed to download `some-crate v1.2.3`
Caused by:
  attempting to make an HTTP request, but --offline was specified
```

That error means the preparation step missed a required crate. Add its manifest
to `make fetch`; standalone fixture workspaces with dependencies need their own
committed `Cargo.lock` and a separate
`cargo fetch --locked --manifest-path <m>` command. Do not let tests resolve
missing dependencies online. The warm-up builds the driver into the keyed
`DYLINT_DRIVER_PATH` the Makefile already exports, so later test processes
reuse it without building or downloading anything.

Makefile Cargo recipes use `CARGO_LOCKED=--locked` by default, so they cannot
rewrite the workspace lockfile. Set `CARGO_LOCKED=` only when a deliberate
lockfile update is intended. Preparation explicitly clears `CARGO_NET_OFFLINE`;
the test recipes set it only for test execution.

### Cargo's package-cache lock

Every dependency-resolving Cargo command takes an exclusive lock on
`$CARGO_HOME/.package-cache`, and that lock is shared by every repository and
worktree on the host. Offline mode does not avoid it: `--offline`, `--frozen`,
and `CARGO_NET_OFFLINE=true` all still acquire the lock, so a test that runs
Cargo can still wait behind another agent's build. Measured on the development
host, a held lock stalled `--frozen` calls for as long as the hold lasted:
`cargo package --frozen` in `common/tests/i18n_packaging.rs` hit its 300 s
timeout with `Blocking waiting for file lock on package cache`, and a plain
`CARGO_NET_OFFLINE=true cargo metadata` did not finish within 10 s.

Run `make fetch` before the tests. Preparation is the one place allowed to wait
on the lock, and it usually finishes long before the suite reaches the
Cargo-touching tests. Beyond that, the remedy is concurrency rather than flags:
keep long lock holders out of the test window, or give the run its own
`CARGO_HOME`. A private `CARGO_HOME` overlay removes the contention, but
alternating homes invalidates build fingerprints and forces rebuilds (measured
at 220 s and 123 s), so the shared home stays and this repository does not use
an overlay.

### Assertions in fallible tests

The `panic_in_result_fn` lint denies a direct `assert!` or `assert_eq!` in any
function that returns `Result`. Tests whose fixtures can fail must therefore be
fallible, because `rstest` supplies `#[from(...)]` fixtures as a `Result` that
the test unwraps with `?`. Two idioms keep those tests lint-clean.

Name the fixture binding apart from the value it supplies, so the unwrapped
binding does not shadow the parameter and trip `shadow_reuse`:

```rust
fn loads_a_locale(
    #[from(root)] root_res: std::io::Result<TempDir>,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = root_res?;
    // ...
}
```

Move each assertion into a `()`-returning helper, or use the `ensure` and
`ensure_eq` helpers in `cli/tests/configuration/support.rs`, which report a
failure as an error naming both values. The helpers are crate-internal to the
CLI configuration test suite; they are not a general assertion library and must
not be exported, moved into the shared test-support crate, or used to bypass a
lint elsewhere. Extend them there when a second call site needs the same
comparison.

### Fixture expansion lint macro

The workspace-owned `whitaker_test_macros` crate provides
`allow_fixture_expansion_lints` for one narrow test-support case: an
`#[rstest::fixture]` declaration whose macro expansion triggers the
`unused_braces` lint. Apply the attribute only to that fixture declaration. It
must not be used on test functions, production code, or as a general mechanism
for suppressing unrelated lints.

The crate is a non-publishable, path-only workspace dependency. It is available
to workspace test-support code, but is not a public distribution or runtime
dependency.

Reuse the shared macro rather than adding crate-local equivalents. Compose it
with `#[fixture]` by placing it immediately before that attribute:

```rust
use rstest::fixture;
use whitaker_test_macros::allow_fixture_expansion_lints;

#[allow_fixture_expansion_lints]
#[fixture]
fn world() -> World {
    World::default()
}
```

The macro owns only the narrowly scoped expansion-lint allowance; fixture
definition and expansion remain the responsibility of `rstest`.

### Integration tests for lint exclusion behaviour

The `no_std_fs_operations` crate includes end-to-end behavioural coverage for
the `excluded_crates` and `excluded_paths` configuration. These integration
tests invoke `cargo dylint` in a subprocess, so they exercise the full
lint-loading and configuration path, rather than only unit-level helpers.

Fixture projects are generated at runtime using
`create_fixture_project(crate_name, kind, is_excluded)`, which writes a
`Cargo.toml`, `dylint.toml`, and `src/lib.rs` into a `TempDir` and returns a
`FixtureProject` handle. The `FixtureProject` owns the `TempDir` so the
directory is cleaned up automatically when the handle is dropped. The
`FixtureKind` enum selects which suppression mechanism the fixture exercises:
`CrateExclusion` pairs a flat source module with `excluded_crates`, while
`PathExclusion` nests the `std::fs` usage inside a `guarded` module and
configures `excluded_paths = ["<crate_name>::guarded"]`. Passing
`is_excluded: true` lists the fixture under the relevant key; `false` writes an
empty list. Each fixture `Cargo.toml` contains an empty `[workspace]` table
(omitted here for brevity) so Cargo treats the fixture as its own workspace
root and does not resolve upwards to the enclosing Whitaker workspace.

The harness centres on `run_cargo_dylint`, which executes
`cargo dylint --all -- --message-format json` with `DYLINT_LIBRARY_PATH` set to
the built lint library, `DYLINT_RUSTFLAGS=-D warnings` set to deny warnings, and
`CARGO_NET_OFFLINE=true` set for Dylint's internal Cargo calls. Its
lockfile-free fixture has no dependencies; the driver is prepared before the
suite starts. The lint-library build and metadata queries use `--frozen`.
`diagnostic_count` then parses the JSON message stream with
`cargo_metadata::Message` and counts only `CompilerMessage` entries whose
`code.code` is `no_std_fs_operations`, which keeps the assertions tied to the
lint's structured diagnostics instead of brittle text matching.

The shared helper
`run_fixture_exclusion_test(crate_name, is_excluded, expectation, kind)`
resolves the lint library path via a `OnceLock`-cached `build_lint_library`
call, creates the fixture project for the given `FixtureKind`, and delegates to
`assert_fixture_behaviour`. Two parametrized `#[rstest]` functions drive it and
are kept separate so the crate-wide and module-path mechanisms have their own
clearly named coverage: `exclusion_crates_behaviour_test` passes
`FixtureKind::CrateExclusion`, and `exclusion_paths_behaviour_test` passes
`FixtureKind::PathExclusion`.

The tests are annotated with `#[serial]` from `serial_test`, and the
repository-level nextest contract also requires them to match the
`serial-dylint-ui` test group in `.config/nextest.toml` when they are exercised
through `make test`. Both the attribute and the repo-level group are required
for correct serialized execution because nextest runs each test in a separate
process, so the in-process `#[serial]` mutex alone is not sufficient. They are
also marked `#[ignore]` by default because they depend on external tooling and
a buildable workspace. Before running them, install `cargo-dylint` and
`dylint-link`, export the prepared driver environment with the read loop shown
in [Running Tests](#running-tests), then run `make fetch` to prepare the locked
workspace and Dylint driver. The harness calls `build_lint_library()` before
running `cargo dylint`, so the workspace build is handled automatically. Run
them with one of the following commands:

```sh
while IFS='=' read -r name value; do export "$name=$value"; done \
    < <(make dylint-env)
CARGO_NET_OFFLINE=true cargo test --frozen -p no_std_fs_operations \
    --test integration_exclusion -- --ignored
CARGO_NET_OFFLINE=true cargo nextest run --frozen -p no_std_fs_operations \
    --test integration_exclusion --run-ignored ignored-only
```

Each parametrized case asserts the subprocess exit status and the
`no_std_fs_operations` diagnostic count, so the tests verify both the success
path for excluded targets (zero diagnostics, exit 0) and the failure path for
non-excluded targets (one or more diagnostics, non-zero exit). The
path-exclusion fixture places its only `std::fs` usage inside
`guarded::reader`, so a passing excluded case also confirms that the exclusion
is scoped to the module and reaches descendants, rather than reflecting an
accidental crate-wide suppression.

Keep the `cargo dylint` integration tests thin: they exist to confirm the
wiring (config loading, HIR path resolution, and diagnostic suppression) end to
end, not to re-check every matching edge case. The module-path matching itself
lives in the rustc-free `PathExclusions` type (`src/exclusion.rs`), which the
lint pass consults per candidate usage. Because it is independent of `rustc`,
it is covered cheaply and exhaustively by unit tests, a `proptest` property
test against a segment-wise-prefix oracle, and the `path_exclusion.feature`
behavioural scenarios — including the malformed-entry rejection that stops
`my_app::` from collapsing into a crate-wide exclusion. The configuration
schema and loading live in `src/config.rs` (`NoStdFsConfig`, the `ConfigReader`
seam), kept separate from the lint pass in `src/driver.rs` so each file stays
within the repository's size and single-responsibility limits.

#### Forward-compatible configuration boundary

Dylint hands each lint the whole `[<lint>]` table, and a configuration written
for a newer suite can contain keys an older lint does not know. The public
`NoStdFsConfig` keeps `deny_unknown_fields` for direct deserialization, so a
caller that owns the schema still gets a hard error. Loading through Dylint
instead goes through the private `BoundaryConfig` visitor in `src/config.rs`,
which:

- decodes `excluded_crates` and `excluded_paths` as before,
- consumes unknown top-level values with `serde::de::IgnoredAny`, including
  nested tables and TOML temporal values,
- records unknown key names in sorted order, and
- returns a `ConfigLoad` carrying both the effective `NoStdFsConfig` and a
  `Vec<ConfigIssue>`.

A wrong-typed known value still fails the section. In that case
`load_configuration_with_reader` keeps the defaults and records
`ConfigIssue::SectionDiscarded`, so the lint reports the problem rather than
silently running without exclusions. Malformed TOML never reaches this boundary:
`impl_late_lint!` generates a `register_lints` that calls
`dylint_linting::init_config`, which rejects an unparsable `dylint.toml` with
`early_error` before any lint runs. `driver.rs` emits every issue before its
excluded-crate early return, so a crate covered by `excluded_crates` still sees
configuration problems.

Configuration issues are emitted as plain rustc warnings through
`cx.tcx.sess.dcx().struct_warn(...)`, not as lint diagnostics. A lint
diagnostic would inherit the crate's lint levels and could be denied by
`-D warnings`, turning a forward-compatibility notice into a build failure. The
warning text names the ignored keys, the lint package version
(`CARGO_PKG_VERSION`), and the suite revision, so a version-skew report is
actionable.

#### Suite revision provenance

`src/config.rs` reads `WHITAKER_SUITE_REVISION` with `option_env!` and falls
back to `"unknown"`. The following build paths set it from the source checkout:

- `make publish-check` builds lint crates with the short `HEAD` SHA.
- `make package-lints` passes the SHA it already resolves.
- The rolling-release workflow exports the short SHA it determines before
  building the lint crates.
- `installer/src/builder/revision.rs` resolves the revision for source builds
  through `SuiteRevisionProbe`, whose production implementation
  `GitSuiteRevisionProbe` probes `git rev-parse --short HEAD` and
  `git status --porcelain --untracked-files=normal`, appending `+dirty` when
  the worktree has uncommitted changes. Untracked files are requested
  explicitly because `status.showUntrackedFiles` can hide a new module, which
  the build still compiles. The probes clear every variable in
  `crate::git::REPOSITORY_SELECTION_VARIABLES`, because those variables
  override repository discovery, the index, or the object store, and `-C` alone
  cannot make the checkout being built authoritative. The list lives in
  `installer/src/git/selection.rs` and is shared with the Clippy snapshot
  adapters so the two cannot drift apart; an inherited `GIT_DIR` would
  otherwise resolve the revision against another repository, and an inherited
  `GIT_INDEX_FILE` would make a clean checkout look modified.
- `Builder` carries the probe as a boxed `SuiteRevisionProbe`, defaulting to
  `GitSuiteRevisionProbe`, so a test can substitute one that fails or returns a
  known value. `Builder::build_command` assembles the `cargo build` command —
  including the `WHITAKER_SUITE_REVISION` it publishes — and `build_crate`
  executes it, so tests inspect the command without spawning Cargo. A probe
  that fails returns a `ProbeError` naming the command, the directory, and
  Git's explanation; `resolve_revision` logs it and the build proceeds with no
  revision, which clears `WHITAKER_SUITE_REVISION` in the child environment,
  including a value inherited from the parent, so the warning says `"unknown"`
  rather than inventing provenance. A directory that is merely not a repository
  is `Ok(None)`, not an error.
- `crate::builder::revision` is private to the installer; the revision text
  reaches a warning only through `ConfigWarning::new`, which reads
  `suite_revision()`. That maps the compiled value with the pure
  `suite_revision_from`, so the fallback is tested without restating
  `option_env!`.

The integration harness in `tests/integration_exclusion.rs` covers the boundary
end to end. `create_config_fixture_project` writes an arbitrary `dylint.toml`
next to a fixture with one `std::fs` usage, and `assert_config_warning` parses
the Cargo JSON stream for `DiagnosticLevel::Warning` messages. The tests assert
that an unknown key preserves known exclusions and does not fail under
`DYLINT_RUSTFLAGS=-D warnings`, that an unknown key alone does not suppress
diagnostics, and that a wrong-typed known value discards the section and leaves
the filesystem diagnostic in place.

`--cap-lints=allow` is not covered: rustc sets `can_emit_warnings = false` for
that cap, which suppresses every warning diagnostic, including these. The
property that matters is that `-D warnings` does not turn the notice into a
build failure, because `struct_warn` bypasses lint levels.

### Fixture-based harness regressions

Some lint regressions need more than the plain `ui/` compiletest fixtures. For
those cases, crates such as `no_expect_outside_tests` keep a dedicated harness
runner in `src/lib_ui_tests.rs`.

The harness splits cases into two shapes:

- Example-based runs use `ExampleHarnessRun` plus
  `dylint_testing::ui::Test::example` when a single example target is enough
  and no extra fixture assets are needed.
- Fixture-based runs use `FixtureHarnessRun`, `prepare_fixture`, and
  `Test::src_base` when the case needs copied support files, a per-fixture
  `dylint.toml`, or additional `--extern` wiring.

We use `camino::Utf8Path` for fixture directory handling so temporary staged
paths remain explicitly UTF-8 and can be joined and passed through the harness
helpers without repeated lossy conversions.

When a fixture needs an external crate such as `tokio`, the harness resolves
the artefact from the dependency directory next to the current test binary.
`dependency_rlib` scans `target/.../deps` for `lib<crate>-*.rlib`, prefers the
most recently modified artefact from the current build, and falls back to a
stable path ordering when timestamps tie before emitting the `--extern` flag.

Standard UI-test entry points should use
`whitaker_lint_core::testing::ui::run_ui_test(crate_name, directory, runner)`.
This helper owns the common runner error handling and panics with crate and
UI-directory context; it formats the underlying `HarnessError` through its
`Display` implementation. Entry points that need custom result handling should
continue to use `run_with_runner` instead.

This split keeps ordinary UI fixtures simple while still letting regression
tests cover `rustc --test`, file-backed modules, per-case configuration, and
real proc-macro crates where needed.

### Generated emission tests for string literals

`crates/string_continuation_style/tests/emission_count.rs` runs the real lint
through `cargo dylint` against generated fixture crates. It generates literals
with one to ten source-line joins, associates each emitted diagnostic with its
literal's primary source line, and requires exactly one diagnostic per literal.
The per-literal oracle also rejects a suppression on one line paired with a
double emission on another when the aggregate total is unchanged.

The shared support module `tests/support/emission.rs` builds the lint cdylib
once per test process with `--frozen` metadata and stages it under
`target/emission-count/<toolchain>-<pid>`. Key the staged directory by process
ID so nextest processes cannot rewrite a library another process is loading.

Run this binary in the `serial-dylint-ui` test group. It starts nested Cargo
builds and shares the staged lint library, so keep `binary(emission_count)` in
both the `default` and `ci` filter lists in `.config/nextest.toml` and mirror
the change in `tests/workflow_contracts/nextest_overrides.py`.

The harness is Unix-only. The Windows compatibility lane does not install the
`cargo dylint` subcommand, and the pinned Dylint tool installer publishes Linux
archives only. Keep the lint's Windows coverage in the UI suite, which uses
`dylint_testing` and the platform's own driver.

The fixture build sets its own `CARGO_TARGET_DIR` beneath the fixture. The lint
treats any source under the configured target directory as generated and
withholds a rewrite, so inheriting a workspace-wide target directory would
silence the fixtures. Add `proptest` for generated fragment text, `anyhow` for
the fallible helpers, and `cargo_metadata` for parsing Cargo's JSON messages to
the crate's dev-dependencies when extending the harness.

### Installer toolchain scenarios

The installer toolchain scenarios in `installer/tests/slow_toolchain.rs` share
their step implementations from `installer/tests/toolchain_steps`. The
`ToolchainWorld` state is populated in scenario order: a `given` setup step
records CLI arguments and its temporary target directory, install-oriented
setup also records the pinned channel and isolated `RUSTUP_HOME` and
`CARGO_HOME`, the `when` step captures command output, and `then` steps inspect
that output and the resulting installation. Step authors must preserve this
`given` → `when` → `then` order because each phase consumes state established
by the preceding phase.

Use the feature-specific setup helpers rather than assembling this state in a
scenario binding. `setup_dry_run_scenario` prepares detection cases,
`setup_install_scenario` creates isolated rustup and Cargo homes for an install,
`setup_failure_scenario` selects the synthetic `FAKE_TOOLCHAIN`, and
`setup_auto_install_scenario` adds the auto-install options used by the success
cases. These helpers allocate a temporary target directory and the command
runner removes `RUSTUP_TOOLCHAIN` and sets `RUSTUP_AUTO_INSTALL=0`, so host
toolchain settings cannot affect a scenario. Install cases also use
`--skip-wrapper` where applicable to avoid writing to the developer's wrapper
directory.

Scenarios that require the pinned toolchain skip when it is not installed.
Auto-install scenarios skip on Windows because downloads are too slow for the
behaviour suite. A skip sets `ToolchainWorld::should_skip_assertions`, allowing
later assertion steps to return without inspecting missing output, and is
reported through `rstest_bdd::skip!`. Keep these skip rules in the shared setup
helpers so all scenario variants retain the same isolation and lifecycle.

The PATH-scan tracing test in `installer/src/tracing_config.rs` re-executes its
test binary in a child process to exercise the real CLI flags and diagnostic.
Its probe helper belongs only to that test; the child boundary keeps tracing
subscriber setup and the test `PATH` isolated from the parent process.

### Development build defaults

Ordinary local development and test builds do not compile incrementally and
carry no debug information. The committed `[profile.dev]` sets
`incremental = false` and `debug = 0`, which keeps `target` small: the
`Coverage (main)` run at 8460cb02 ran out of disk under
`target/llvm-cov-target`. Local backtraces and debugger sessions therefore lack
source-level debug information.

To debug, override the profile for one invocation rather than editing it. Pass
`--config 'profile.dev.debug=2'` on the Cargo command line, and optionally
`--config 'profile.dev.incremental=true'`, or set `CARGO_PROFILE_DEV_DEBUG=2`
in the environment. Never change the committed profile to get debug information
back.

The `[unstable] no-embed-metadata = true` key in `.cargo/config.toml` is a
nightly-only Cargo setting tied to the dated nightly pinned in
`rust-toolchain.toml`. Whoever changes that pin to a nightly from 2026-07-31
onward must replace the key with `embed-metadata = false`. Stable and beta
toolchains ignore it.

### Build standard

The estate build standard makes the parallel frontend (`-Zthreads=8`) and the
`mold` linker the defaults, but `.cargo/config.toml` here carries neither:
`whitaker-installer` builds lint libraries from a checkout of this repository,
so an auto-discovered linker flag would break source builds for users without
`mold`. The flags live in the opt-in fragment `tools/dev-fast/config.toml`,
selected with `cargo --config tools/dev-fast/config.toml`, and the `test`,
`test-doc` and `typecheck` recipes restate them (`DEV_STANDARD_FLAGS`), because
they assign `RUSTFLAGS` and an assigned `RUSTFLAGS` replaces every
configuration source. `test` and `typecheck` add the Dylint-specific
`-C prefer-dynamic -Z force-unstable-if-unmarked` alongside them; `test-doc`
omits that pair, since it would make every doctest fail to load at `E0658`.
`.concordat` records the exception for BD-001, BD-002, BD-004 and BD-008, and
[ADR 010](adrs/adr-0010-keep-the-fast-linker-out-of-the-auto-discovered-cargo-config.md)
gives the reasoning.

The release workflows build on the pinned nightly from `rust-toolchain.toml`,
as an application does. The CI lanes that run the Makefile recipes install
`mold` through `setup-rust`'s `install-mold` input. A local Linux build through
the Makefile needs `mold` on the `PATH` (for example
`sudo apt-get install mold`, or your distribution's package) and a GCC driver
of 12.1 or newer; with an older GCC, upgrade it or select clang as the linker
driver with `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang`. The Dylint
lint-library toolchain (`nightly-2026-05-28` today) is the pinned channel
itself, so the application pin and the lint-library toolchain are one.

#### Cranelift backend support

Exception: Cranelift is not the development-profile backend. The Dylint lint
crates and the root `whitaker` crate are coupled to one nightly's
`rustc_private` APIs, and the suite has not been measured under the Cranelift
backend. Recorded state: the pin is `nightly-2026-05-28`; no measurement has
been taken on it, and the review is deferred to 1 April 2027.

### Test profiles

By default, `make test` excludes slow installer integration tests via a nextest
default-filter defined in `.config/nextest.toml`. The filter matches the
`slow_` binary-name prefix within the installer package
(`package(whitaker-installer) & binary(/^slow_/)`) instead of naming each
binary, so `slow_toolchain` and `slow_cli` are excluded without affecting an
unrelated target elsewhere in the workspace. These tests perform real `rustup`
installs and `cargo` builds, so they can take upwards of fifteen minutes.

Every installer integration test declares its class in its module
documentation, matching its binary name. The `slow_` prefix applies to the
binary name, not necessarily the source filename: `installer/tests/slow_cli.rs`
and `installer/tests/slow_cli/main.rs` both produce the binary `slow_cli`. A
slow target carries `nextest-slow`; every other target carries `nextest-fast`.
The prefix is part of the nextest contract, so the default profile excludes a
slow binary without a configuration change.

`tests/nextest_slow_filter.rs` checks that the declared class agrees with the
name and the prefix in both directions, and rejects an undeclared target. It
does not judge whether the chosen class is correct: an author or reviewer must
still decide that a test is slow, and the declaration makes that decision
explicit. The guard closes the rename and split cases: renaming a marked slow
test without the prefix fails, a split part must declare its class, and a new
slow test cannot silently run in the default profile. The declaration travels
with the source, so it survives a rename (see [#180][issue-180]).

Adding, removing, or renaming an installer test target requires updating
`EXPECTED_TEST_TARGETS` in `tests/nextest_slow_filter/markers.rs` in the same
change. The guard treats a direct `installer/tests/*.rs` file and an
`installer/tests/<dir>/main.rs` directory as targets, skips dotfiles, and
rejects an explicit `[[test]]` entry or `[package] autotests = false`. Fix a
failure where `tests/nextest_slow_filter.rs` names it.

To run the full suite including installer tests, pass the `ci` profile:

```sh
make test NEXTEST_PROFILE=ci
```

Continuous Integration (CI) always uses the `ci` profile, so installer tests
are never silently skipped in the pipeline.

### Coverage and nested Cargo builds

`make coverage` uses the same selected crate set and warning policy as
`make test`, but runs it through cargo-llvm-cov's Nextest integration and skips
nine trybuild contract tests (see the lane table below). The Makefile invokes
`cargo-llvm-cov` directly, passes the coverage filter to Nextest, and assigns
the absolute `COVERAGE_TARGET_DIR` (by default,
`$(CURDIR)/target/llvm-cov-target`) to both `CARGO_LLVM_COV_TARGET_DIR` and
`CARGO_TARGET_DIR`. It also sets `LLVM_PROFILE_FILE_NAME` to
`whitaker-%m.profraw`, so LLVM merges each instrumented binary's counters
online instead of retaining a separate raw profile for every Nextest process.
Both the all-feature pass and the feature-free `whitaker_lint_core` pass run
with `--no-report`, and a final `llvm-cov report` composes their data into one
LCOV file.

The first variable makes `cargo-llvm-cov` instrument its output in that
directory. The second is inherited by nested Cargo commands that Dylint UI
harnesses start while compiling examples. Both values must remain identical:
`cargo-llvm-cov` otherwise passes its target only as a Nextest argument, and a
nested Cargo process falls back to the ordinary `target/debug` tree. That can
mix instrumented and non-instrumented dependency artefacts.

Both `make test` and `make coverage` run the online `make fetch` preparation
before starting tests. It fetches the workspace and any committed standalone
fixture lockfiles, prepares the pinned Dylint driver, and writes the Cargo
metadata files used by Nextest and cargo-llvm-cov. Test commands then run with
`CARGO_NET_OFFLINE=true`. The Make recipe also passes the active
`RUSTUP_TOOLCHAIN` so Dylint's UI harness selects the matching driver. The
coverage test driver answers cargo-llvm-cov's workspace metadata query from the
prepared file and routes its Nextest call to the standalone binary. The routing
removes the workspace `--manifest-path` that cargo-llvm-cov adds, because
Nextest rejects that flag alongside `--cargo-metadata`; a manifest naming any
other workspace is forwarded unchanged. Harness-owned Cargo commands specify
`--frozen`, except trybuild-generated projects and the lockfile-free Dylint
fixture, which inherit offline mode so Cargo can write any temporary lockfile
without accessing the network. The nested test-support calls listed above set
`CARGO_NET_OFFLINE=true` on the command itself for the same reason. The
fresh-home production installer path stays online: its isolated Cargo home
starts with an empty registry and must download the dependencies it builds.

When isolating a coverage run, override `COVERAGE_TARGET_DIR` rather than
either environment variable individually. Fixture workspaces that intentionally
use the same package identity must still select their own nested `--target-dir`
to avoid reusing one another's build-script output.

Both coverage workflows remove a stale root `lcov.info`, run `make coverage`
with `COVERAGE_OUTPUT=lcov.info`, and validate the newly generated report. The
validation requires at least one complete `SF:` source record and at least one
valid `DA:` line measurement. Only `coverage-main.yml` uploads `lcov.info` to
CodeScene, and its upload is restricted to `main`.

`.codescene/code-health-rules.json` is the repository's per-file waiver of
CodeScene signals that cannot be suppressed inline. Each rule set names one
`matching_content_path` and the rules given zero weight there, alongside a
documentation string recording why. Two parity fixtures
(`crates/macro_aware_cognitive_complexity/ui/threshold_zero.rs` and
`crates/macro_aware_cognitive_complexity/tests/data/fixture_lib.rs`) waive
Primitive Obsession because their primitive signatures are the measurement
input, and the `bumpy_road_function` fixtures that exist to be bumpy roads
waive Bumpy Road Ahead, plus Deep Nested Complexity where the nesting is the
subject. Scope a new entry to the one file that needs it; a repository-wide
waiver would stop measuring the lints' own sources.

#### Who may talk to CodeScene

`coverage-main.yml` owns the CodeScene surface entirely. It runs on a push to
the trunk, it uploads the report, and it is the only workflow here that may
hold the CodeScene credential. No pull-request lane may invoke the CodeScene
action, run a `cs-coverage` command, name the `codescene.io` host, or carry
that credential, whether by name or through `secrets: inherit`, and
`make test-workflow-contracts` enforces all of them over every workflow a pull
request can reach. It runs `cv005-contracts check`, the shared contract library
in `leynos/shared-actions` (`packages/cv005-contracts`), from the full commit
named by `CV005_CONTRACTS_REF` in the Makefile, then the pytest contracts in
`tests/workflow_contracts/`. A fix to a rule reaches this repository as a pin
bump. The target needs `uv`, which fetches the Python 3.13 the library runs
under. `.github/cv005.toml` holds the repository's parameters and three
exceptions on the record, all under ruling leynos/whitaker#444: coverage comes
from `make coverage`, not `generate-coverage`, so the publisher-wiring,
selection-parity and pull-request-lane clauses are waived, and each exception
requires the publisher to run `make coverage`.
`tests/workflow_contracts/cv005_wiring_test.py` fails if the pin is not a full
commit, the target stops running the pinned checker, the repository parameter
is wrong, or CI stops running the target. The decision is recorded in
[ADR 0005](adrs/adr-0005-adopt-the-shared-cv-005-contract-library.md).

"Every workflow a pull request can reach" is a closure, not a trigger list. The
shared checker computes its own, wider closure: it also follows local composite
actions and seeds every event outside a short list of non-pull-request events.
`tests/workflow_contracts/pull_request_reach.py` keeps a narrower local copy
for the trunk-writer contract, which only needs called workflows, and starts
from the workflows declaring `pull_request`, `pull_request_target` or
`workflow_run`, in any of the scalar, sequence or mapping forms `on:` accepts,
and adds every workflow of this repository they call through a job-level
`uses:`, transitively. A workflow declaring only `workflow_call` still runs on
a pull request when one of those calls it, and `secrets: inherit` hands it the
credential. A local call is recognized by its shape: the reference is read as a
path and must name a file directly under `.github/workflows/`, so no list of
spellings has to be kept.

The publisher answers `workflow_dispatch` as well as a push to `main`, and a
dispatch can name any branch, so the trigger filter does not confine the
upload. The upload step's condition carries `github.ref == 'refs/heads/main'`
and `steps.codescene_token.outputs.available == 'true'` as conjuncts, the
second so that an absent secret skips the upload rather than failing the run.
The shared checker requires both, reading the condition as a conjunction: it
splits on `&&` and refuses any `||` outside a quoted string, because a trailing
`|| github.event_name == 'workflow_dispatch'` would contain the ref test and
make it optional.

The credential is in no `env` at all. The upload is a composite action, and a
composite action's nested steps inherit the calling step's `env`, so a token
bound there reached every one of them. A `Check CodeScene token availability`
step (id `codescene_token`) runs exactly
`echo "available=${{ secrets.CS_ACCESS_TOKEN != '' }}" >> "$GITHUB_OUTPUT"`,
with no `if:` and no `env`; GitHub evaluates the expression before it sends the
command to the runner, so the check's shell receives only a literal `true` or
`false`, and the upload alone receives the token. The upload takes
`access-token: ${{ secrets.CS_ACCESS_TOKEN }}` directly. The shared checker
requires that check before each upload in its job and that input on the upload,
refuses the credential in any workflow, job or step `env`, keys and values
alike and case folded, and holds its mentions to exactly the check's command
and the upload's input. The positive half is what a prohibition alone leaves
out: deleting the credential would keep every `env` clean while the upload
skipped on every run. A merge made by the Dependabot automerge workflow's
`GITHUB_TOKEN` fires no push event, so it publishes nothing until a dispatch or
the next push to `main`; that is a known exception (see
[shared-actions issue 518](https://github.com/leynos/shared-actions/issues/518)).

The publisher queues on the concurrency group `coverage-main-${{ github.ref }}`
with `cancel-in-progress: false`, and the shared checker asserts that block
whole. Runs in the group never overlap, and a newer trigger replaces an older
pending run; GitHub does not promise to start runs in trigger order, so the
workflow makes no commit-order promise. The publisher writes no ratchet
baseline, because its coverage comes from `make coverage` rather than the
shared action, so a dispatch on `main` only republishes coverage. A manual
"Re-run jobs" keeps its run ID and republishes that commit's coverage until a
newer run replaces it. The guard contract also refuses a concurrency group that
cancels a publisher run anywhere: a cancelled run abandons its upload and the
cache state it writes.

Every workflow contract reads a workflow file through `parse_workflow` in
`tests/workflow_contracts/ubicloud_workflow_support.py`, a `SafeLoader` that
refuses a mapping declaring one key twice. PyYAML otherwise keeps the last
value silently, so a contract reading a job that declares `runs-on` twice would
judge a document with one of the two labels already discarded.

The rule is CV-005, and the reason is that a step needing an external service
and a secret turns an unrelated pull request red when the service is
unavailable or the token has rotated. The changed-line gate that used to sit in
`coverage-check` is what it removes, so a pull request no longer receives
changed-line feedback. That is what the rule takes from every repository that
adopts it, not something particular to this one.

The shared CV-005 checker rejects the credential's name in parsed keys and
scalar values of workflows reachable by a pull request. It does not scan raw
workflow text, so YAML comments do not count.

A pull-request workflow also may not publish the coverage report as an
artefact. The contract judges an `actions/upload-artifact` step by whether its
`path` *could* carry `lcov.info`, not by whether it names it, so it fails
closed: a missing or blank `path`, `.` and `./`, anything containing `..`, any
glob, any `$` expression or variable wherever it sits, a leading `~`, and any
absolute path are all refused, and one such entry in a multi-line `path` is
enough. Only a concrete relative path below the workspace that is not the
report passes, which is the shape the `sccache-stats.json` uploads take. A lane
that calls the shared `generate-coverage` action must pass
`publish-artefact: 'false'`, because the action archives the report under a
step of its own that the caller cannot see.

`tests/workflow_contracts/shell_commands.py` decides whether a `run:` block is
one command that must run, and the measuring lane's contract uses it to require
`make coverage` in a step of its own with no `if:`. A substring test passes for
`echo make coverage` or a comment, and a reader of simple commands still passes
for `false && make coverage` or `make coverage &`, so the reader accepts only a
script that is a single simple command with no list or pipeline operator. It is
for requirements only. A prohibition, such as "no pull-request lane runs
`cs-coverage`", stays a substring test, because there over-matching is the safe
direction and the reader deliberately under-matches.

##### The half of CV-005 that is deferred here

CV-005 also asks a pull-request lane to call the shared `generate-coverage`
action with `with-ratchet: true`, so that changed-line feedback comes from a
baseline the trunk wrote rather than from CodeScene. This repository does not
call that action on either lane. It runs `make coverage`, its own
`cargo llvm-cov nextest` driver, for the reason given above: the driver reuses
the exact crate selection and warning policy `make test` uses, and the shared
action does not obviously reproduce that selection.

So the ratchet half is deferred rather than adopted, and a pull request here
gets no changed-line comparison at all. Adopting it means answering first
whether `generate-coverage`'s inputs can reproduce `make coverage`'s selection
exactly. If they can, the driver decision above is superseded and this section
changes with it. If they cannot, the gap belongs on the programme desk rather
than in a workaround here.

The measuring lane is contracted to keep running `make coverage`. That is not
belt and braces: this repository's coverage run *is* its test run, so a rule
that only forbade the CodeScene step would also have been satisfied by deleting
the coverage build, and with it the tests.

The CI workflow is split by purpose rather than running the same stack on every
operating system. `linux-full` is the authoritative gate for formatting,
Mermaid/Nixie/Markdown validation, `make lint`, and `make publish-check`.
`windows-compat` is a narrower compatibility lane that runs
`make test NEXTEST_PROFILE=ci`, `make install-smoke`, and
`make release-installer-dry-run` to prove the workspace still builds on
Windows, the installed binary can execute, and the Windows installer release
packaging path stays valid. The release dry-run target is a POSIX-shell target;
Windows CI runs it under Bash and requires `CARGO` plus the `awk`, `jq`,
`mktemp`, `rustc`, and `uv` commands, the same tools as local POSIX
environments. Pass `RELEASE_DIST_DIR=<empty-or-absent dir>` to keep the dry-run
archives instead of deleting the temporary directory; the directory must be
empty or absent, and `docs/publishing.md` records the release procedure.

The lanes share the workflow-level build contract: `BUILD_PROFILE=debug` narrows
`sccache` keys to debug builds only; `CARGO_INCREMENTAL=0` disables
incremental compilation, which is incompatible with `sccache`; and
`RUSTFLAGS=-D warnings` and `RUSTDOCFLAGS=-D warnings` deny compiler and doc
warnings across both lanes. `RUSTC_WRAPPER` is deliberately absent from that
contract. The shared Rust setup action installs `sccache` and exports the
wrapper as the absolute path of the binary it installed, and it stands aside
when a caller has already set the variable. A workflow-level
`RUSTC_WRAPPER=sccache` would therefore leave every lane wrapped by whichever
`sccache` happened to be on `PATH` rather than the one the action provisioned,
which is reported as `metric setup-rust.sccache.wrapper=caller-set`. Cache
storage is job-specific. The Linux lanes leave the backend to `setup-rust`,
which selects Ubicloud's cache proxy from the runner, while `windows-compat`
sets `SCCACHE_GHA_ENABLED=true` in its own job environment because it is
GitHub-hosted and shares none of the Ubicloud constants.

### CI build caching

Every Linux job runs on an ephemeral Ubicloud virtual machine whose disk is
destroyed when the job ends, so all durable state is an archive. Every lane,
Ubicloud and GitHub-hosted alike, uses `actions/cache/restore` and
`actions/cache/save` pinned to `55cc8345863c7cc4c66a329aec7e433d2d1c52a9`
(v6.1.0).

One action and one pin serve both providers because Ubicloud's transparent
cache intercepts that version. This was verified from the Ubicloud console's
cache listing on 2026-09-03: Axinite's Linux keys written by v6.1.0 appear in
its Ubicloud listing while its Windows keys appear in GitHub's, and Whitaker's
older v4.3.0 pin (`0057852b`) had left nothing in Ubicloud's listing at all.
The deprecated `ubicloud/cache` fork is deliberately not used: it reads
`UBICLOUD_CACHE_URL` and `UBICLOUD_RUNTIME_TOKEN` from the virtual machine's
environment, which a GitHub-hosted runner never supplies, so it could not serve
the Windows lane. Check the first `main` run in the listing again with:

```sh
ubi gh leynos/whitaker list-cache-entries
```

No job archives a Cargo `target` tree, and none may. `sccache` is the single
owner of compiler output for every build shape. The lint and test lanes compile
ordinary debug objects while the coverage lane compiles
`-C instrument-coverage` objects; both shapes coexist in one `sccache` store
keyed by their flags, and run 33744418209 recorded 0 non-cacheable compilations
for the instrumented build. A `target` archive would be a second owner, would
be invalidated far more often than the registry, and could hold only one shape
at a time. That is why every caller of the shared `setup-rust` action passes
`cache-provider: external`: its `github` provider archives
`target/${BUILD_PROFILE}` alongside the registry. `windows-compat` was
archiving exactly that until it moved to the external provider and gained its
own registry cache. `release.yml` still calls the shared action with its default
`github` provider, as do the non-Linux legs of the two rolling-release
matrices, because nothing owns a cache for them; they no longer archive a
`target` tree either. The Linux legs pass `external` and own one registry
family each: `cargo-registry-rolling-v1-` for `build-lints`, which rebuilds ten
lint crates on every merge to `main`, and `cargo-registry-depbin-v1-` for
`build-dependency-binaries`, which installs every dependency crate from source
with `cargo install --locked`. The two jobs are keyed apart because their
registries hold different crate sets and their keys hash different manifests.
Their compiler cache is not an archive at all: like every Ubicloud job's, it
reads and writes Ubicloud's cache proxy through `setup-rust`.

Every caller pins one revision, a full 40-character SHA that
`tests/workflow_contracts/shared_action_pin_test.py` holds identical across all
workflows (it compares them with each other and with `ci.yml`, not with a
constant, so a shared-actions bump edits the workflows alone). At the time of
writing it was the merge of leynos/shared-actions#546, which sits on #523. From
that change `setup-rust` selects sccache's backend from the runner (ADR 0005
there); the `sccache` paragraphs below say what that retired here. It keeps the
rules the previous pin brought: the built-in provider does not archive
`target/<profile>`, the caller's Actions cache-service selection is restored
after `mozilla-actions/sccache-action` runs, and the `sccache` server starts
from a `run:` step after those exports. #546 adds a 60 s server startup
timeout, where sccache's own is a fixed 10 s that Ubicloud's cache proxy
intermittently outlasts, and makes a start that still fails fall back to an
uncached build instead of failing the job: a `sccache-fallback` warning
annotation, the line `sccache: FALLBACK (cache disabled for this job)` in the
job summary, and `sccache-status` on the action's outputs (`fallback`, or
`started`).

The lanes were briefly split, with the release boundaries held back until "a
tag has run on the newer wiring". That exit condition was the wrong one for
this repository, not because the risk was imaginary but because the evidence
was available far sooner elsewhere. Whitaker is a rolling release:
`rolling-release.yml` runs on every merge to `main` and publishes the artefacts
consumers install, so it is a release path that reports within minutes, while a
tag might be months away. The proof accordingly comes from the first merge
after the lanes converge rather than from a tag, and a revert restores the
previous pin if that run regresses.
`tests/workflow_contracts/shared_action_pin_test.py` holds every call to the
one constant by value, and rejects a workflow that calls `setup-rust` without
appearing in its list, so a new caller cannot end up pinned by nobody's rule.

Every cached path has exactly one owner inside its job, and every key family
has at most one job permitted to write it. The coverage families have none:
their readers run on GitHub-hosted runners, restore them, and miss.

Table: Cache ownership for the Ubicloud Linux lanes.

| Key family                    | Cached paths                                                                    | Writer       | Restore-only lanes             |
| ----------------------------- | ------------------------------------------------------------------------------- | ------------ | ------------------------------ |
| `cargo-registry-coverage-v1-` | `~/.cargo/registry`, `~/.cargo/git`                                             | none         | `coverage-check`               |
| `cargo-registry-lint-v2-`     | `~/.cargo/registry/index`, `~/.cargo/registry/cache`, `~/.cargo/git`            | `linux-full` | `linux-full`                   |
| `tools-coverage-v1-`          | `~/.rustup`, `~/.cargo/bin`, `~/.local/bin`, `~/.cache/uv`, `~/.local/share/uv` | none         | `coverage-check`               |
| `tools-lint-v1-`              | the same paths plus `~/.cache/merman`                                           | `linux-full` | `linux-full`                   |
| `dylint-tools-v1-`            | `~/.cache/whitaker-dylint-tools`                                                | `linux-full` | `linux-full`                   |
| `clippy-snapshot-v1-`         | `~/.cache/whitaker-clippy-snapshot`                                             | `linux-full` | `linux-full`, `coverage-check` |

`linux-full` leaves `~/.cargo/registry/src` out of its archive.
`make package-root-cli` stages the unreleased crates in a local registry, and
Cargo unpacks them there. Cargo reuses an unpacked crate while its version is
unchanged, so an archived copy made the root crate compile against the previous
`whitaker-installer` sources until the next version bump.

No Ubicloud leg archives a compiler cache, and no `sccache-*` family may appear
in the table. Every Ubicloud job's sccache reads and writes Ubicloud's cache
proxy directly, through `setup-rust`. The GitHub-hosted macOS and Windows legs
of the two rolling-release matrices are different: there `setup-rust` keeps
sccache on a local directory and, because those legs pass
`cache-provider: github`, archives that directory itself under its own keys,
saving only on a push to `main`. Those entries belong to the action, not to
this table.

Each key carries an explicit schema generation, such as `v1`, so the whole
family can be invalidated deliberately. Registry keys hash
`rust-toolchain.toml` and `Cargo.lock`; tool keys spell out each pinned tool
version and hash `rust-toolchain.toml`; the Dylint host-tools key names the
`cargo-dylint` and `dylint-link` versions the Makefile installs; and the Clippy
snapshot key hashes `installer/clippy-snapshot.toml`, which pins both the
snapshot commit and the Dylint release whose selection it records. Every key
except the Clippy snapshot's also carries `runner.os`, `runner.arch`, and
`runner.environment`, and the compiled-tool keys add the Ubuntu release because
a binary built on Ubuntu 24.04 must never be restored onto 22.04.

The Clippy snapshot key omits those discriminators on purpose. Its content is
platform-independent Git history, and `linux-full` saves and restores it in
Ubicloud's cache. `coverage-check` also asks for it, but a GitHub-hosted runner
cannot read that store, so it builds the snapshot itself. The Windows lane
never restores it.

Restores run on every event. Saves are guarded by
`github.ref == 'refs/heads/main'` and by a missed restore. A pull request
therefore reads the trusted generation without publishing a competing write and
without the `Unable to reserve cache` noise that two racing lanes produce.

The compiler cache is not one of these archives on the Linux lanes. It runs on
the Actions backend against Ubicloud's cache proxy, and every run both reads
and writes it, but the proxy is ref-scoped in the same way. "Who writes the
compiler cache" below explains what that means for a pull request's first push.
`rolling-release.yml`'s Linux legs reach the same proxy through `setup-rust`;
only its registry families are archives, and those follow the rule above.

`coverage-main.yml` runs as one job on a push to `main`. `coverage-upload`
measures coverage and uploads it to CodeScene on a GitHub-hosted `ubuntu-24.04`
runner, which is free on a public repository; it saves no cache.
`make coverage-build` compiles the instrumented tests `make coverage` builds
without judging them. No workflow runs it now that `coverage-check` is hosted.
`ci.yml`'s `linux-full` runs on push to `main` as well as on pull requests, and
on that push it publishes the lint-lane keys. A merge that `GITHUB_TOKEN`
performs, as the Dependabot automerge does, starts no push-event workflow, so
after one, or after changing a lint-lane tool pin, the pinned toolchain, or a
cache generation, dispatch the writer against `main`:

```sh
gh workflow run ci.yml --repo leynos/whitaker --ref main
```

Until it runs, a lane restores the previous generation through its
`restore-keys` prefix and reports the miss in the job summary.

An archive-based cache needs no empty-directory guard. A restore whose key
misses creates nothing at all, so a script cannot mistake a materialized mount
point for a populated cache. That hazard belonged to the Namespace cache
volume, which appeared as an existing directory whether or not it held a
generation.

Dylint's driver build reads Clippy history, and Whitaker owns that history.
`dylint_driver`'s build script reads `clippy_utils/src/sym.rs` at the revision
Dylint selects for the pinned nightly, and Dylint selects it by walking
first-parent history from the `HEAD` of the repository named by
`DYLINT_CLIPPY_REPO`. Left unset, Dylint clones public Clippy for every cold
driver build: an unowned network fetch that failed intermittently (runs
33692863541 and 33704041072) and then permanently, when Clippy renamed `master`
to `main` (#526).
[ADR 0009](adrs/adr-0009-verified-clippy-snapshot-for-the-dylint-driver-bootstrap.md)
records the decision; this section is the producer's side of it.

`installer/clippy-snapshot.toml` pins the snapshot. `make clippy-snapshot`
installs the verified generation at `$(CLIPPY_SNAPSHOT_ROOT)/<commit>` (default
`~/.cache/whitaker-clippy-snapshot`), reusing a generation that verifies and
otherwise installing `CLIPPY_SNAPSHOT_BUNDLE` or the published release asset.
The Makefile exports `DYLINT_CLIPPY_REPO` at that path and `DYLINT_DRIVER_PATH`
at `$(DYLINT_DRIVER_ROOT)/dylint-<version>/clippy-<commit>` for every recipe,
and `test` and `publish-check` depend on `clippy-snapshot`, so a missing
snapshot fails the gate before any build. Nothing falls back to public Clippy.

`make clippy-snapshot-bundle` is the only target that reads public Clippy. It
clones `main` (anonymously first, then with `GITHUB_TOKEN` passed through scoped
`GIT_CONFIG_*` variables), proves the pinned commit is on `main`'s
first-parent history, writes `whitaker-clippy-snapshot-<commit>.bundle` and its
`.sha256` sidecar into `CLIPPY_SNAPSHOT_DIST`, and installs the result into a
scratch root through the consumer's own verifier before reporting success. Pass
`CLIPPY_SNAPSHOT_SOURCE` to bundle from a local mirror instead. Before the
first release that publishes the snapshot, provision a local checkout with:

```sh
make clippy-snapshot-bundle CLIPPY_SNAPSHOT_DIST="$PWD/dist"
make clippy-snapshot \
  CLIPPY_SNAPSHOT_BUNDLE="$PWD/dist/whitaker-clippy-snapshot-$(awk -F '"' '/^commit = / {print $2}' installer/clippy-snapshot.toml).bundle"
```

In CI, the three Linux suite lanes restore `~/.cache/whitaker-clippy-snapshot`
before `Setup Rust`. After it, "Provision the Clippy snapshot" runs
`make clippy-snapshot-bundle` only on a cache miss, installs with
`make clippy-snapshot`, and appends `make dylint-env` to `GITHUB_ENV`. No job
saves the snapshot cache, so a lane bundles it afresh when it misses. The
Windows lane cannot restore a Linux archive, so it bundles and verifies on
every run.

As its last validation step, `linux-full` runs `make dylint-tools`, whose
pinned archives download from GitHub, and only afterwards denies `github.com` in
`/etc/hosts` (later steps would otherwise inherit the denial through the
resolver cache), proves the denial with a `git ls-remote` canary, and runs
`make dylint-smoke` with the lane's sccache `RUSTC_WRAPPER` in force. That
target empties the keyed driver directory, builds the driver once online
through the same `warm_driver` preparation `make fetch` uses, then runs the
ignored `no_std_fs_operations` `integration_exclusion` tests serially twice
with the harness forcing Dylint's Cargo calls offline. The outer `cargo test`
stays online. The target fails unless the driver file is byte-identical across
both offline runs, so the cold build is proven to be the only build. The cold
build cannot lean on `make fetch`, because the target deletes the keyed slot
after preparation would have filled it, so the build is an explicit online
phase of the smoke target itself. The target refuses to empty any
`DYLINT_DRIVER_PATH` except the exact keyed slot, so an exported shared driver
root is never deleted. The tests run real `cargo dylint` against fixtures and
assert named `no_std_fs_operations` diagnostics. A warm driver also stops later
parallel UI tests from racing to build it.

The pinned Dylint host tools follow the same rule.
`scripts/install-dylint-tools.sh` once ran `cargo install --locked` for
`cargo-dylint` and `dylint-link` into a `mktemp -d` root, so both were
recompiled on every run and never cached. It now downloads the upstream
`trailofbits/dylint` v6.3.0 prebuilt Linux release archives, verifies each
against a SHA-256 digest pinned in the script, and installs the executables
into the caller's root. Only a version with a pinned digest can be installed;
any other version is a hard error rather than an unverified download or a
fallback to a source build. The Makefile passes `DYLINT_TOOLS_DIR`, defaulting
to `~/.cache/whitaker-dylint-tools`, instead of a temporary root, and prepends
its `bin` directory to `PATH` before invoking the script. `linux-full` owns
that directory as a cache, so a warm generation skips the download entirely.
The coverage lanes restore no such cache. `coverage-check` and `coverage-main`'s
`coverage-upload` run `make dylint-tools` and then append the root's `bin` to
`GITHUB_PATH`. The two test lanes need the binary because `tests/parity.rs` runs
`cargo dylint` against a generated fixture, and Cargo discovers a subcommand
only through `PATH`, so installing without exporting leaves the test reporting
`no such command: dylint`. The step downloads the same digest-verified archive,
so a paid runner still never rebuilds the tool; the download is smaller than
the tool archive `linux-full` caches and not worth a second cache owner.
Upstream publishes no Windows archive for the pin, so the parity test is
skipped there rather than provisioned. The script keeps its `CARGO` and
`TOOLCHAIN` arguments only so the caller's contract is unchanged; neither
participates in the download-and-verify install path.
`DYLINT_TOOLS_SHA256_CARGO_DYLINT` and `DYLINT_TOOLS_SHA256_DYLINT_LINK` exist
solely so the behavioural tests can verify a locally generated fixture archive:
they replace the expected digest and cannot disable verification.

Presence in that durable root is not proof of a version. `cargo-dylint` can be
probed with `cargo-dylint dylint --version`, but `dylint-link` is a linker shim
that forwards `--version` to `cc`, so it cannot be. Every install therefore
records the version it wrote in a `.<tool>.version` marker beside the binary,
and a cached `dylint-link` is reused only when that marker matches the
requested pin. Without it, a shim installed for an older `DYLINT_LINK_VERSION`
would survive a version bump indefinitely in the unversioned root and be paired
with a newer `cargo-dylint`. A system copy on `PATH` is accepted only when the
tools root holds no `dylint-link` at all; it predates the script and carries no
provenance, so the script says so on stderr rather than implying it verified
anything.

The shared compiler cache is intentionally scoped to debug builds:

- `BUILD_PROFILE=debug` keeps cache paths centred on the profile used by the
  normal test and typecheck jobs.
- `CARGO_INCREMENTAL=0` disables incremental build artefacts, which are
  poorly suited to shared CI cache reuse and can make cache contents larger
  without improving repeatability.
- `RUSTFLAGS=-D warnings` and `RUSTDOCFLAGS=-D warnings` preserve the
  warnings-as-errors contract even when builds are routed through `sccache`.

`sccache` is configured in exactly one place: the shared `setup-rust` action,
at the pin above. It names the wrapper, starts and zeroes the server, and
selects the backend from the runner the job landed on (ADR 0005 in
leynos/shared-actions). On an Ubicloud runner `ACTIONS_CACHE_URL` names a proxy
on the private network, which stores objects in Ubicloud's own cache. The
action republishes that address and the runtime token through `GITHUB_ENV`,
because the runner hands them to action steps alone; clears
`ACTIONS_CACHE_SERVICE_V2`, because `sccache` prefers GitHub's v2 results
service whenever that flag is set and the proxy serves v1; and carries the
cleared value past `mozilla-actions/sccache-action`, which sets it again as its
last act. The server then comes up bound to the proxy, and every later
`actions/cache/save` in the job reaches the proxy too. Its `cache-backend`
output names the choice, and `scripts/record-sccache-effectiveness.sh` prints
it above the statistics as `SETUP_RUST_CACHE_BACKEND`, because `Cache location`
reads `ghac` for the proxy and GitHub's own service alike.

The Linux jobs pass `expect-cache: ubicloud`, so a missing proxy fails the job
rather than letting it compile against local disk unnoticed. The two
rolling-release matrices pass
`${{ runner.os == 'Linux' && 'ubicloud' || 'any' }}`: their Linux legs are all
Ubicloud and demand the proxy just as strictly, while their macOS and Windows
legs are GitHub-hosted, where the action keeps sccache on local disk it caches
itself.

This retired three hand-rolled pieces, each of which would now override the
action's choice without a word. An `Export the Ubicloud cache credentials` step
ran the shared `export-ubicloud-cache-credentials` action. A workflow-level
`SCCACHE_BACKEND` switch was translated by `scripts/select-sccache-backend.sh`
into either the Actions backend or a local directory. The rolling-release lanes
used that local directory, archived under the `sccache-rolling-v1-` and
`sccache-depbin-v1-` families, and it went wrong silently: its restores ran
before `Setup Rust` and read the proxy, its saves ran after it and went to
GitHub's v2 service, so every run started cold, and GitHub's cache held 18
`sccache-rolling-v1-` entries of about 190 MB each until an interim export on
those legs put the saves back on the proxy.
`tests/workflow_contracts/setup_rust_sccache_contract_test.py` holds the
arrangement for every Ubicloud job: one reviewed `setup-rust` call with sccache
on, the id `setup-rust` and the `expect-cache` its placement allows; no retired
variable, step or `~/.cache/sccache` archive; nothing touching sccache before
`Setup Rust` starts it; and the statistics naming the backend. Fixtures prove
the retired-piece reader catches each form and leaves the statistics report and
the Cargo registry cache alone. The GitHub-hosted Windows lane keeps its own
switch, because there the store is GitHub's own.

`gha` is the deployed backend on the Linux lanes, and the record of how it got
there is worth keeping, because the repository once concluded the opposite.
Runs [33748602187][whitaker-run-33748602187] and
[33756048103][whitaker-run-33756048103] each reported `Cache location ghac` in
both Linux jobs and then failed every store: 3,788 write errors against 3,788
attempts in `linux-full` and 2,245 against 2,245 in `coverage-check`, with 0
read errors both times. The same runs' GitHub-hosted `windows-compat` job used
the same backend and wrote 1,529 hits with 0 write errors. The conclusion drawn
at the time was that Ubicloud's cache proxy had a broken write path, and the
repository moved to `local`.

That conclusion was wrong, and the evidence for it was the defect. Those runs
exported `ACTIONS_RESULTS_URL`, which is GitHub's v2 address, rather than the
proxy's `ACTIONS_CACHE_URL`, and never cleared the v2 flag. `sccache` therefore
resolved past the proxy to GitHub on every store, which is why the Windows
lane, whose store really is GitHub's, was unaffected. One write error per store
attempt is that defect's signature, and netsuke measured the same shape
independently: 5,310 requests, zero hits, one write error per miss. Those runs
predate this repository's first use of `export-ubicloud-cache-credentials`:
until this change no workflow here called it.

With the credentials exported correctly the backend works on this runner class.
netsuke's coverage lane measures 99.6% hits with `Cache location ghac` on
`ubicloud-standard-2`, and shared-actions' `test-ubicloud-sccache-proxy`
workflow compiles on a billed `ubicloud-standard-2` and asserts, from both a
`run:` step and a composite action step, that the bound endpoint is a private
address literal and that the cleared v2 flag survived.

What `gha` buys here is that every run writes as it compiles, with no archive
step to own. The local-directory archive could only be written by a lane that
runs on the trunk, so an ordinary pull request restored whatever the last
`workflow_dispatch` run on `main` had saved, or nothing. `coverage-check`
measured 3.3% Rust hits on run 35597917956 under that arrangement. The proxy is
still ref-scoped, so a pull request's first push reads only what `main`'s trunk
writers compiled; see "Who writes the compiler cache" below.

There is no switch back any more. The health check below reports a lane whose
write errors exceed 10% of its store attempts, or whose lookup timeouts exceed
10% of its reads: as a failure on `main`, and as a warning on a pull request.
Treat a rate well under that but persistently above the measured 0.1%, or an
Ubicloud cache listing with no `sccache` entries for Whitaker, as the signal to
look again.

Each build lane starts from zeroed `sccache` counters and then runs
`scripts/record-sccache-effectiveness.sh`, which appends the human-readable
statistics to the job summary, retains the JSON statistics, and warns when
`sccache` reports zero compile requests. On the Linux lanes the zeroing is done
by the shared action's server start, which reports one bounded line,
`metric setup-rust.sccache.server=<state>`, over `started`,
`started-stats-not-zeroed` (a failed zero is visible rather than inferred),
`start-failed` (the fallback), `caller-set` and `missing-sccache-path`;
`windows-compat` still zeroes explicitly. A run with no compile requests paid
the compiler cache's setup cost while `RUSTC_WRAPPER` never reached a single
`rustc` invocation, so treat zero compile requests as a failed cache
integration, not as a clean zero-miss result. That failure mode is not
hypothetical: `mozilla-actions/sccache-action` exports only `SCCACHE_PATH` and
does not set `RUSTC_WRAPPER`, so before a wrapper was exported no Cargo
invocation in `coverage-main.yml` was wrapped at all.

The fallback is also countable. A start that fails writes
`metric setup-rust.sccache.server=start-failed` to the job log, a closed value
set with no run identifier or path, so the frequency over a period is a count
of that line per job, and the estate's daily `sccache-fallbacks.py` detector
counts the `sccache-fallback` annotation. The warning annotation, the run-page
line and the `sccache-status` output stay as the per-run signals. This
repository adds no metric of its own, because the pinned action already emits
the bounded one.

A fallback must not publish empty evidence. A server that never started has no
statistics; `sccache --show-stats` prints empty defaults for it rather than
starting one, which would read as a broken integration. Every step that reads
them (the record and upload steps in every job, and the health check) therefore
carries `steps.setup-rust.outputs.sccache-status != 'fallback'` as one conjunct
of its condition. A fallback run ends green, with the warning and the summary
line as its evidence. `sccache_health_contract_test.py` holds the guard on the
suite lanes' steps and their order; `sccache_fallback_guard_test.py` finds
every step that records, uploads or health-checks the statistics by the command
it runs, in any job, and refuses one whose condition omits, inverts, negates or
`||`-composes the guard.

Every job in `ci.yml` also starts `ci-telemetry-start` right after the checkout
and ends its work with `ci-telemetry-finish` under `if: always()`, both from
shared-actions. Finish prints one `DF12_CI_TELEMETRY` line that the central CI
observability collector reads from the job log: the busy cores (average, 95th
percentile and maximum), the peak memory and the smallest free disk, plus the
sccache hit ratio. It is given `setup-rust`'s `sccache-status` and reads the
`sccache-stats.json` that `scripts/record-sccache-effectiveness.sh` writes, so
it asks sccache for nothing a second time, and a fallback run carries null
counts rather than zeros. `windows-compat` carries the pair too; its record says
`unsupported-os` and has no CPU figures. A job added to `ci.yml` without the
pair reads as a missing record to the collector.

On the one gate lane that uses the `gha` backend, `linux-full` (the hosted
`coverage-check` and `coverage-upload` run with sccache off, since GitHub's
cache service throttles writes), the statistics are uploaded as a
`sccache-stats-<job>` artefact under `if: always()`, and then
`scripts/check_sccache_health.py --expect-location ghac` reads the JSON and
fails the job on a broken integration: a cache location other than `ghac`, zero
compile requests, every store failing, or every read failing. Those last two
are the signature of an endpoint the server cannot use, which is what runs
33748602187 and 33756048103 showed. It also reports write errors above
`ERROR_RATE_LIMIT`, one tenth, of the store attempts (writes plus write
errors), and lookup timeouts above it of the reads (hits plus misses).
`--error-rates` says what such a rate does. On a pull request the step passes
`warn`: a lost write there costs a later compile on the same branch, and says
nothing about the change under review. On every other event it passes `fail`,
because every branch reads what `main` writes, and a failed `main` run blocks
no pull request. The message gives the counts and the rate in both cases, so a
lasting outage stays visible. `sccache` counts a timed-out lookup as a miss, so
a timeout is judged against the reads and never the stores: a warm lane stores
almost nothing, and one timeout beside one store would otherwise read as a 100%
failure. Read errors have no rate of their own. `sccache` declares
`cache_read_errors` but never increments it, and a failed read lands in
`cache_errors` beside compile errors that say nothing about the cache. The rate
must exceed the limit; reaching it is not enough. The measured healthy rate is
about 0.1%: the cold run 35672193433 had one write error and one timeout
against 1,572 store attempts in `coverage-check` and 1,212 in `linux-full`. So
the limit sits two orders of magnitude above normal noise and still catches an
endpoint that loses one compile in ten. Isolated errors below it produce
warnings instead. A proxy hiccup costs one compile, and failing the lane on it
would make a pull request depend on an external service's good day, which is
what moving CodeScene off the pull-request lane removed. The upload comes
before the check so the evidence survives the failure.
`tests/workflow_contracts/sccache_health_contract_test.py` holds that order in
every gha lane, and `make test-sccache-health` tests the checker, including its
doctests; `linux-full` runs it.

`scripts/record-cache-observations.sh` renders every restore step's primary
key, the key it actually matched, and its `cache-hit` result into the job
summary, including the steps a lane does not use, so an operator can explain
any restore from the run evidence without re-reading the workflow. It runs under
`if: always()`.

A save needs disk headroom of its own. `actions/cache/save` stages a compressed
archive locally before uploading it, so a save costs roughly the size of the
archive on top of the tree it is archiving. Whitaker's first cache-writing run,
the merge of #393, died with `No space left on device` between two save steps on
`ubicloud-standard-2`. Every step before the saves had succeeded, so the
failure was capacity at save time rather than anything about the work.

These changes keep that from recurring, and none needs a larger runner. Every
job that saves now discards its scratch tree first, with no exemptions: the
coverage lanes drop `target/llvm-cov-target` once `cargo llvm-cov` has written
`lcov.info`, and `linux-full` and `windows-compat` drop `target` after their
last consumer. No job caches a target tree, so all three are pure scratch by
that point, and dropping the instrumented tree also gives the doctest build its
headroom. Every discard runs under `if: always()` so a later failure cannot
leave the disk full.

The three Linux lanes that build coverage or write a large compiler cache,
`coverage-upload` in `coverage-main.yml` and `coverage-check` and `linux-full`
in `ci.yml`, also run a first step,
`Free preinstalled toolchains the job does not use`, ported from cuprum's CI
(cuprum #645). Before the first cache restore, and on Linux only, it prints
`df -m /`, removes the runner image's preinstalled Android SDK and .NET
(`/usr/local/lib/android /usr/share/dotnet`, about 17 GiB the jobs never use),
and prints `df -m /` again; `rm -rf` of an absent path is a no-op. On PR #510,
available space on a `ubicloud-standard-2` runner rose from about 9.5 GB to
about 26.6 GB. `tests/workflow_contracts/disk_reclaim_contract_test.py` asserts
the step on all three jobs.

`windows-compat` stages a smaller archive onto a larger GitHub-hosted disk and
has never run out of space, but it is covered anyway. The rule follows from how
`actions/cache/save` stages an archive, which does not vary by platform, and a
contract with one exemption invites a second.

Free disk is then recorded rather than assumed.
`scripts/record-cache-observations.sh` prints `df -h` for the root volume and
for `RUNNER_TEMP`, where the cache action stages its archives, once in the main
observation block and again from its `headroom` form immediately before the
first save. The contract tests assert that every saving job discards its
scratch tree and records headroom before its first save step, so a new save
cannot be added without the headroom that makes it survivable.

The matched key, not `cache-hit`, is what classifies a restore. The cache
action reports `cache-hit: true` only for an exact primary-key match, so a
successful `restore-keys` restore and a complete miss both surface as a falsy
value. A warm restore of a run-keyed archive takes the prefix path, because its
key ends with the current `github.run_id` and can never match exactly. The
summary therefore reports `exact hit`, `prefix restore from <key>`, or `miss`,
and prints the raw `cache-hit` value verbatim beside it, showing an absent
value as `unset` rather than coercing it to `false`. Restore and save byte
counts and durations are not step outputs; read the cache action's own
`Cache Size` and transfer lines from the job log, and confirm an entry exists
on Ubicloud's side with the cache-entries API rather than assuming a save
succeeded.

Tool setup must not compile tools from source. `taiki-e/install-action` calls
pin a release whose catalogue contains each requested tool, disable fallbacks,
and use checksum-verified release artefacts. `mdtablefix` 0.6.1 is installed by
the SHA-pinned shared `install-mdtablefix` action at the version pinned in the
workflow's `MDTABLEFIX_VERSION`, and the action verifies the installed
executable against the SHA-256 pinned in `MDTABLEFIX_LINUX_X64_SHA256` (taken
from the release's `mdtablefix-linux-x86_64.sha256`), so a replaced release
fails the job. Update both together when the version moves. The tools cache
retains the installed executable under `~/.local/bin`; the action reinstalls it
whenever the cached version differs, without invoking Cargo. The shared
`install-nixie` action, pinned in `ci.yml`, owns Nixie 1.1.0 and Merman 0.7.0
setup. It verifies Merman's official release archive and cached executable
against pinned SHA-256 digests, reconciles the uv-managed Nixie installation,
and never falls back to a source build.

The uv cache contract includes downloads under `~/.cache/uv`, installed tool
environments under `~/.local/share/uv`, and their executable shims under
`~/.local/bin`. Restoring only the environment store can make uv report a tool
as installed while leaving its command unavailable, so all three live in one
cache step with one owner. The shared Nixie installer therefore forces
installation only when its shim is absent, which repairs a partial cache
generation from the cached uv artefacts.

Table: Test profiles and typical usage.

| Profile   | What runs                                                   | Typical use        |
| --------- | ----------------------------------------------------------- | ------------------ |
| (default) | All tests **except** `slow_`-prefixed installer integration | Local development  |
| `ci`      | All tests                                                   | CI and pre-release |

When working on `whitaker-installer` code, run the full suite locally before
pushing to catch installer regressions early.

#### Who writes the compiler cache

Ubicloud's cache proxy is ref-scoped, as GitHub's own Actions cache is. A run
can read its own ref's scope and the default branch's, and it writes only its
own. So a pull request's first push is warm only for the shapes that a push to
`main` compiles, and later pushes to the same pull request read what the
earlier ones wrote. The repository's first `gha` evidence came from those later
pushes, and it was read at the time as showing that the store was shared across
branches. It was not.

The measurements that showed it are these:

- Run [35825720438][whitaker-run-35825720438], the first push of a fresh
  branch cut from `main` just after the Linux lanes moved to the proxy. Its
  `linux-full` read 0 of 1,077 compilations from the cache and took 29m07s,
  against 11 to 14 minutes warm. Nothing in `main`'s scope had compiled its
  shapes: `ci.yml` then ran only on `pull_request` and `workflow_dispatch`, and
  `coverage-upload`, the only trunk job, built the instrumented shape.
- Run [35825656071][whitaker-run-35825656071], the first trunk run on the
  proxy, which was cold as well. It spent 35m54s in `Generate coverage` and was
  cancelled at the 40-minute limit before it reached its saves.
- Run [35834924110][whitaker-run-35834924110], the next trunk run, which was
  warm: 14m44s, with 1,452 Rust hits against 122 misses (92.2%).

The rule is therefore that every pull-request lane on the Actions backend has
exactly one trunk writer: a job that runs on a push to `main` and nothing
broader, runs unconditionally there, declares the same compile environment, and
runs every `make` or `cargo` command the lane runs, so the two compile the same
shapes. `linux-full` writes for itself, because `ci.yml` runs it on the push.
That makes its shapes the lane's by construction, where a separate job would be
a copy that could drift, and the lane's non-compiling steps add under a minute
to a warm run. No other job may run on that push, since each would be a second
writer to `main`'s scope. `windows-compat` is the exception that proves it: it
runs there to write GitHub's own store, which the Ubicloud lanes never read, so
a pull request's first Windows push starts from a warm compiler cache and a
restored Dylint driver instead of a cold one (#457). `coverage-check` is hosted
and compiles without a compiler cache, so it has no writer. A pull request
cannot write `main`'s scope at all. Its writes land in its own ref's scope, so
the pull-request lanes only ever read the trunk's store.

`tests/workflow_contracts/trunk_writer_contract_test.py` holds that shape, with
the recipe-level pairing in `trunk_writer_recipe_contract_test.py`. It requires
each pull-request lane to be registered with a writer in `TRUNK_WRITERS`. Each
writer's push trigger must be exactly `branches: [main]`, with no other filter.
The writer must carry no job condition, and run all of its reader's commands,
read line by line so a command beneath `set -euo pipefail` in a block script
still counts. The jobs that run on the push must be exactly the registered
writers, read over `ci.yml` and `coverage-main.yml`; `rolling-release.yml` also
runs on the push and writes `main`'s scope, but compiles only release shapes no
pull-request lane compiles. Job conditions are matched against a table of
reviewed spellings, and an unknown one fails the suite rather than being
guessed at.

`tests/workflow_contracts/trunk_writer_environment_contract_test.py` holds the
compile environment. A writer must declare each variable in
`COMPILE_ENVIRONMENT` (`BUILD_PROFILE`, `CARGO_INCREMENTAL`, `RUSTDOCFLAGS` and
`RUSTFLAGS`) with its reader's value, whether at workflow or job level. The
`make` recipes set `RUSTFLAGS` themselves, but `make test-doc` takes
`RUSTDOCFLAGS` from the environment, so `coverage-main.yml` declares both as
`ci.yml` does, and `main`'s doctests deny the warnings a pull request's do.

Nothing may cancel a writer's run on the push either. A cancelled trunk run
leaves `main`'s scope cold, and no failure reports it. The contract therefore
accepts a workflow-level or job-level `concurrency` on a writer only when it
cannot cancel: no `cancel-in-progress`, `false`, or the pull-request-only
expression `${{ github.event_name == 'pull_request' }}`, which is false on the
push. That expression must also come with `ci.yml`'s group, keyed on the pull
request's number or else on `github.ref`. A pull request's run then never
shares a group with the push run, because a run that starts with cancellation
on cancels the in-progress runs of its own group.

`windows-compat` reads GitHub's own cache, which is ref-scoped too, and only a
dispatch against `main` writes that lane's `main` scope. It is not cold today:
the first push in run [35825720438][whitaker-run-35825720438] hit 88.3% from a
generation dispatched on 2026-09-05. But that generation goes stale as `main`
moves, and a toolchain or flag change would leave every first Windows push cold
until the next dispatch. [Issue #457][whitaker-issue-457] tracks it.

### One execution of the test suite per pull request

A coverage job and a test-only job on the same platform bill twice for one
result. The coverage job is therefore the single execution of the Rust suite
per pull request on Linux, and no other Linux job executes tests at all.

Table: Jobs that execute the Rust test suite.

| Job               | Platform         | Command                                                          | Role                                      |
| ----------------- | ---------------- | ---------------------------------------------------------------- | ----------------------------------------- |
| `coverage-check`  | `ubuntu-24.04`   | `make coverage`, `make test-doc`, `make mutation-baseline-build` | the single Linux pull-request execution   |
| `coverage-upload` | `ubuntu-24.04`   | `make coverage`, `make test-doc`                                 | the trunk baseline, on `main` pushes only |
| `windows-compat`  | `windows-latest` | `make test NEXTEST_PROFILE=ci`                                   | a different platform                      |

`make coverage` delegates to the `make test` recipe and swaps the driver to
`cargo llvm-cov nextest`, so the instrumented run keeps one package set, one
feature set, and one target set: `--workspace --all-targets --all-features`
minus the eleven CI-excluded crates. Both coverage lanes run identical flags,
so the pull-request gate and the trunk baseline are comparable.

It differs from `make test` in one respect: it passes nextest a filterset
(`COVERAGE_NEXTEST_FILTER`) that skips nine of the ten trybuild
compile-contract tests, which assert that fixtures compile and add no coverage.
The skipped tests include `trybuild_cases_compile_without_diagnostics`, the
paragraph lint's fixture suite, which builds its fixture through nested Cargo.
The tenth, `fixture_expansion_lint_attribute_contract`, stays in because it
expands the `whitaker_test_macros` proc macro inside rustc and is worth four
lines of that crate's coverage. Naming a filterset replaces the profile's
`default-filter`, so `COVERAGE_BASE_FILTER` repeats the default profile's. The
skipped contracts run in the `windows-compat` lane, whose
`make test NEXTEST_PROFILE=ci` includes all ten; they are compile-time API
contracts, not platform-specific. No Linux lane runs them: `linux-full` builds
no test binaries, so a step there would pay for a cold, uninstrumented
workspace test build (a trial added 1,693 s and took `linux-full` from about 10
to 37 minutes). To run them yourself, use `make trybuild-contracts` (or plain
`make test`). Execution tests run the Makefile against a stub Cargo to check
the arguments each target passes.

`make test-doc` is the second half of that one executed set, not a second lane.
`cargo llvm-cov nextest` executes no doctests and `--all-targets` excludes
them, so without this step the workspace's doctest fences are compiled by
`cargo doc` in `make lint` and never run.

The recipe is `cargo test --doc $(CARGO_LOCKED) $(DOCTEST_CARGO_FLAGS)`, run
with `RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)"`. `DOCTEST_CARGO_FLAGS`
defaults to `--workspace --all-features $(DOCTEST_EXCLUDES)`, so a bare
`make test-doc` documents the whole workspace and the exclusions below are what
narrow it; overriding the variable replaces the selection and the exclusions
together. `CARGO_LOCKED` is empty by default and `CARGO_LOCKED=--locked` makes
the run refuse to touch the lockfile, as it does for the other Cargo recipes.

The recipe then runs a second, default-feature doctest pass for
`macro_aware_cognitive_complexity`. Its library links `rustc_private` only when
the `dylint-driver` feature is on, so the `--all-features` lane cannot compile
it, but its three policy examples are compiler-free and pass with the default
feature set. Without this step those examples would run in no gate at all.

Two things about the doctest lane are easy to get wrong.

Its `RUSTFLAGS` deliberately omit the
`-C prefer-dynamic -Z force-unstable-if-unmarked` pair that the test lane needs
for its `cdylib` lint crates. A doctest is compiled as its own crate, and
`force-unstable-if-unmarked` then makes every doctest fail to load the very
library it is documenting, with `E0658`. With the plain `-D warnings` flags the
same doctests pass.

`DOCTEST_EXCLUDES` drops the crates that link `rustc_private` without opting
in: the lint crates, the `rustc_*` proxy shims, `clippy_utils`, the `whitaker`
root, and the suite. For those crates a doctest has no
`#![feature(rustc_private)]` of its own and cannot compile at all, so the flags
exclude what cannot run rather than what is not worth running.
`bumpy_road_function` is no longer excluded: its examples carry the hidden
`#![cfg_attr(feature = "dylint-driver", feature(rustc_private))]` and
`extern crate rustc_driver;` lines that let the doctest crate link the same
`rustc_*` dependencies as the library. Its `normalize_settings` example also
carries the `compile_fail,E0432` contract for the removed legacy spelling. The
five doctested packages, `whitaker-common`, `whitaker-installer`,
`whitaker_sarif`, `whitaker_clones_core`, and `bumpy_road_function`, hold the
documented public API and contribute 375 doctests in about 18 seconds warm.

`linux-full` executes no tests. It survives as a job because
`main-required-checks` requires that context by name, and it carries the
formatting, spelling, Markdown, Mermaid, lint, Dylint, workflow-contract,
GLIBC-baseline, MSRV, and packaging work. Its former uninstrumented run inside
`make publish-check` is gone, and `make publish-check` no longer runs the suite
at all.

That removal does cost one thing worth naming. The `publish-check` run used
production-like static linking, without `-C prefer-dynamic`, which no surviving
lane exercises. Linking is still covered at build time by the workspace and
per-lint release builds that `publish-check` continues to run; what is no
longer covered is executing the suite under that linkage.

`tests/workflow_contracts/lane_deduplication_contract_test.py` holds this
shape. It fails if a second Linux execution appears, if the surviving gate
narrows its package, target, or feature set, if either coverage lane loses its
doctest step, or if `publish-check` starts running the suite again.

### Superseded pull-request runs

A second push to a pull request cancels the `ci.yml` run already in flight,
which would otherwise charge a full set of minutes for a result nobody reads.
`ci.yml` declares:

```yaml
concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.run_id }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

The group is stable across pushes to one pull request and distinct between
workflows and between pull requests. A key on `github.run_id`, `github.sha` or
`github.run_number` alone changes on every push and cancels nothing, and a
static key would let unrelated pull requests cancel each other. The
`github.run_id` fallback gives a dispatch, schedule or push a group of its own,
so GitHub never drops a pending run for an earlier push. Cancellation is
conditioned on the event rather than set to a literal `true`, so a dispatch
that shares the group, or the push to `main` that makes `linux-full` the lint
lane's cache writer, runs to completion.

Only `pull_request` is in scope. `dependabot-automerge.yml` runs on
`pull_request_target` and merges, so cancelling it mid-write is not a saving.
`coverage-main.yml`, `mutation-testing.yml`, `release.yml` and
`rolling-release.yml` start on push, dispatch or schedule and are untouched;
`coverage-main.yml` in particular must never cancel, because a cancelled
publisher abandons its upload and its cache saves.

### Runner placement policy

Linux developer-blocking jobs run on Ubicloud managed runners. Everything else
runs on GitHub-hosted runners.

Table: Runner placement for repository-owned jobs.

| Job                                               | Workflow                   | Runner                                                                      | Why                                     |
| ------------------------------------------------- | -------------------------- | --------------------------------------------------------------------------- | --------------------------------------- |
| `coverage-check`                                  | `ci.yml`                   | `ubuntu-24.04`                                                              | Not required; GitHub-hosted             |
| `fresh-consumer`                                  | `fresh-consumer.yml`       | `ubuntu-latest`                                                             | Not required; GitHub-hosted             |
| `linux-full`                                      | `ci.yml`                   | `ubicloud-standard-2-ubuntu-2404`                                           | Blocking Linux gate; trunk cache writer |
| `coverage-upload`                                 | `coverage-main.yml`        | `ubuntu-24.04`                                                              | Blocks no one; GitHub-hosted            |
| `windows-compat`                                  | `ci.yml`                   | `windows-latest`                                                            | Ubicloud has no Windows image           |
| `mutation`                                        | `mutation-testing.yml`     | Reusable workflow's own choice                                              | Nightly, not blocking                   |
| `automerge`                                       | `dependabot-automerge.yml` | Reusable workflow's own choice                                              | API-bound                               |
| Linux legs of both `rolling-release.yml` matrices | `rolling-release.yml`      | `ubicloud-standard-2-ubuntu-2204` and `ubicloud-standard-2-arm-ubuntu-2404` | Rebuilt on every merge from own caches  |
| Their macOS and Windows legs                      | `rolling-release.yml`      | GitHub-hosted matrix                                                        | Ubicloud has no macOS or Windows image  |
| Other release jobs                                | `release.yml`              | GitHub-hosted matrices                                                      | Release boundaries                      |

Ubicloud publishes Ubuntu images only, on x64 and arm64, so Windows and macOS
lanes have no Ubicloud counterpart and stay GitHub-hosted permanently. That is
not a temporary compromise: `windows-compat` queued for a median of two seconds
on `windows-latest` in the 2026-09-01 to 2026-09-03 sample, so GitHub-hosted
Windows is not the contention this migration targets. Public repositories pay
nothing for GitHub-hosted standard runners, which is also why the release and
administrative lanes stay there.

`ubicloud-standard-2-ubuntu-2404` is 2 vCPU and 8 GB. The label names the
Ubuntu release explicitly rather than relying on Ubicloud's default, so a
change to that default cannot silently move compiled artefacts between glibc
versions. `ubicloud-standard-4` is the ceiling, not the default. Escalate a job
to it only with evidence from at least three warm runs showing peak memory
above roughly 6 GB, or the larger shape at least halving the job's duration
(the per-minute rate doubles, so anything less increases billed minutes), or
the larger shape removing the job from the workflow's critical path. Whitaker's
earlier `linux-full` history on `ubicloud-standard-4-ubuntu-2404`, a median of
about 16 minutes, is not escalation evidence: those runs restored no Cargo
archive and installed tools from source on every run.

Every Ubicloud job declares `timeout-minutes`. Ubicloud runners register as
self-hosted just-in-time runners, so GitHub's five-day self-hosted limit
applies rather than the six-hour hosted limit, and a hung job would otherwise
bill for days.

A contract asserts it, which it did not before. This rule was documented and
unenforced, and two matrix jobs reached a pull request on paid runners with no
timeout at all before a reviewer caught it. The contract requires a declared
`timeout-minutes` on every lane in the Ubicloud list and bounds it to 340
minutes. The two suite lanes use 335 minutes to cover the 300-minute nextest
budget and its measured outer work; unrelated lanes retain their measured
30-minute `build-lints` and 45-minute `build-dependency-binaries` budgets.

Test and build concurrency is bounded by one named constant.
`LINUX_RUNNER_VCPUS` is declared once per workflow and a single step derives
both `CARGO_BUILD_JOBS` and `NEXTEST_TEST_THREADS` from it, so changing the
label cannot leave the suite oversubscribed. `windows-compat` keeps its own
value because `windows-latest` is a four-vCPU GitHub-hosted shape. No suite in
this repository uses `pytest-xdist`; if one adopts it, give it an explicit
worker count rather than `-n auto`.

#### Coverage lane time limits

`coverage-check` and `coverage-upload` run under the 335-minute ceiling that
"Test timeouts: four tiers, outermost last" derives from the suite's budgets,
and that section's contract pins it. The ceiling must also hold a cold compiler
cache, not only a warm one. A cold cache is not rare: every change to the
pinned toolchain or to a compiler flag invalidates all of it, and so did the
move to Ubicloud's cache proxy.

Table: Coverage-lane durations measured on `ubicloud-standard-2-ubuntu-2404`,
before the pull-request lane moved to a GitHub-hosted runner.

| Run                                     | Lane              | Cache | `Generate coverage` | Doctests           | Job                              |
| --------------------------------------- | ----------------- | ----- | ------------------- | ------------------ | -------------------------------- |
| [35825720438][whitaker-run-35825720438] | `coverage-check`  | cold  | 34m26s              | 3m22s              | 38m45s                           |
| [35825656071][whitaker-run-35825656071] | `coverage-upload` | cold  | 35m54s              | cancelled at 3m39s | cancelled at the 40-minute limit |
| [35834924110][whitaker-run-35834924110] | `coverage-upload` | warm  | 10m34s              | 2m38s              | 14m44s                           |
| [35831488853][whitaker-run-35831488853] | `coverage-check`  | warm  | 10m50s              | 1m05s              | 12m50s                           |

The previous 40-minute limit left `coverage-check` 75 seconds of headroom over
its cold run, and `coverage-upload`, which does more after the doctests (the
CodeScene upload and three cache saves), could not finish cold at all. A
cancelled writer keeps the compiler-cache entries it stored while it compiled,
which is why the next trunk run was warm, but it loses its doctests, its
CodeScene upload and its archive saves. The slowest cold job measured, 38m45s,
sits well inside the 335-minute ceiling, which leaves `coverage-upload` about
296 minutes after a cold `Generate coverage` for its doctests, upload and
saves. Re-measure the cold figure after a change that makes the suite
materially larger; if it approaches the ceiling, the tier derivation is where
to raise it, not a per-lane value.

#### Placement inside a matrix

`build-lints` and `build-dependency-binaries` are the jobs whose placement is
not readable off a `runs-on`. Each declares `${{ matrix.os }}` and GitHub runs
it five times, on five images; in both, the two Linux legs are on Ubicloud and
the other three are not. The contracts therefore speak of a *lane*, which is a
job together with the matrix leg that selected its runner, written
`build-lints[target]`. A job with no matrix is a lane whose leg is absent.
`tests/workflow_contracts/runner_lanes.py` resolves a lane to the label it
actually runs on, by reading the matrix entry rather than by evaluating the
expression: the only expression it understands is the deferral to the matrix,
and any other is refused rather than guessed at, because reporting an invented
label would be worse than reporting that it cannot be read.

Two consequences follow, and both are held by contract.

The x86_64 legs' image is not a default. Both are on
`ubicloud-standard-2-ubuntu-2204` while every other Ubicloud lane here is on
2404, because the glibc those legs link against is the floor every consumer of
whitaker's binaries inherits, and each job's own "Check glibc baseline" step
holds it at `GLIBC_2.35`, which is what 22.04 ships. The two jobs publish
artefacts a consumer installs side by side, so the floor is the higher of the
two and neither may be raised alone. In each job the image and the ceiling are
pinned together, since either alone is defeatable: an image can be raised while
the check still names the old ceiling, and the ceiling can be raised while the
image is untouched. The arm64 legs stay on the 2404 arm image they have always
built on, so this placement changed where they run and not what they link
against; no baseline check runs there.

A matrix job's cache keys must vary by leg. Both Linux legs share one restore
step and one save step, so if the rendered key does not carry `runner.arch`,
the second leg to finish overwrites the first leg's archive and both then
restore an archive built for the other architecture. The discriminator is
required in the primary key and in the fallbacks alike.

Steps that belong to some legs and not others carry a leg guard, and the
contracts read it rather than refusing it. A step that must survive a failure
says `always() && runner.os == 'Linux'`, which is the same promise as a bare
`always()` with the legs the rule is not about excluded; an input that differs
per leg is written as one conditional whose Linux arm the contracts read. Rules
that are about running this repository's own gates, the concurrency constant,
the Clippy source mirror and the tools cache, are keyed on the suite jobs
rather than on every Ubicloud job, because `build-lints` runs no gates: it
cross-compiles the lint crates and packages them.

`windows-compat` keeps the shared Rust setup action's own `sccache` setup,
which installs the binary and exports the Actions cache credentials. It needs
no separate export step, and it owns one registry archive of its own keyed by
`runner.os` and `runner.arch` so a Linux archive can never be restored onto
Windows.

`.github/actionlint.yaml` registers the paid runner labels the workflows use.
actionlint knows GitHub's own labels and whatever it has been told, so a label
it has not been told about is reported as unknown, and a workflow that is
correct then fails a linter, which teaches a reader to ignore it.

A contract holds the registry and the workflows equal, in both directions. An
unregistered label is the fault above; a registration left behind after a lane
moved is its own fault, because it names a runner assignment that has been
retired and hides that the lane moved. A subset assertion catches the first and
not the second.

What counts as in use is read from every job in every workflow, through a
matrix's legs and through both arms of a conditional `runs-on`, less the labels
GitHub hosts. Both arms matter because a lane on the fork fallback bills for
either depending on the head that triggered it. The exclusion is keyed on what
GitHub hosts rather than on a vendor's prefix, so the fork fallback's
GitHub-hosted arm never reaches the registry question and a second paid
provider needs a registration rather than a second prefix to match against.
This is the estate's shape, taken from chutoro.

The `main` ruleset requires the `linux-full` and `windows-compat` status-check
contexts. GitHub derives a context from the job's name, so neither job may gain
an explicit `name` or a matrix that embeds the runner label; either change
would leave the ruleset waiting for a context the workflow no longer emits. The
migration deliberately changed no job name, so no ruleset edit was needed.
`tests/workflows/test_ubicloud_runner_placement.py` enforces this.

The pre-migration baseline was captured on 2026-09-01 with the following
read-only commands:

```sh
gh run view 33410178021 --repo leynos/whitaker \
  --json name,url,status,conclusion,createdAt,startedAt,updatedAt,jobs
gh run view 33369228466 --repo leynos/whitaker \
  --json name,url,status,conclusion,createdAt,startedAt,updatedAt,jobs
gh run view 33345742967 --repo leynos/whitaker \
  --json name,url,status,conclusion,createdAt,startedAt,updatedAt,jobs
gh run view 33340945546 --repo leynos/whitaker \
  --json name,url,status,conclusion,createdAt,startedAt,updatedAt,jobs
gh run view 33322310248 --repo leynos/whitaker \
  --json name,url,status,conclusion,createdAt,startedAt,updatedAt,jobs
```

All five GitHub `CI` runs completed successfully. Their workflow wall times
were 18m37s, 20m53s, 29m25s, 41m30s, and 59m29s respectively. Job execution
times were:

| Run                                     | `linux-full` | `windows-compat` | `coverage-check` |
| --------------------------------------- | ------------ | ---------------- | ---------------- |
| [33410178021][whitaker-run-33410178021] | 18m27s       | 15m54s           | 10m36s           |
| [33369228466][whitaker-run-33369228466] | 20m30s       | 16m57s           | 12m28s           |
| [33345742967][whitaker-run-33345742967] | 24m11s       | 25m18s           | 13m53s           |
| [33340945546][whitaker-run-33340945546] | 26m16s       | 26m44s           | 14m15s           |
| [33322310248][whitaker-run-33322310248] | 26m06s       | 25m47s           | 13m29s           |

The corresponding job queue waits were 9s/24s/25s, 23s/23s/23s, 20s/246s/21s,
8s/885s/21s, and 8s/2,021s/8s in the same column order. Median queue/execution
times were 9s/24m11s for `linux-full`, 246s/25m18s for `windows-compat`, and
21s/13m29s for `coverage-check`. After migration, compare queue time and
execution time separately, and read Ubicloud queue time as the roughly
20-second cost of creating a virtual machine per job rather than as contention.

### Workflow pins and Dependabot

Dependabot owns the upgrade of GitHub Actions and reusable workflows, including
calls into `leynos/shared-actions`. Contract tests that assert a caller's exact
commit SHA create a lockstep dependency: every time Dependabot opens a bump PR,
the test fails until a human edits the pinned constant to match. That defeats
the purpose of automated dependency updates and turns a routine bump into a
manual chore.

Contract tests may still verify the *shape* of a reusable-workflow caller. They
must not verify the specific SHA value.

- Do assert the workflow references the correct reusable workflow path.
- Do assert the ref is pinned to a full 40-character commit SHA, not a
  mutable branch such as `main` or `rolling`.
- Do assert the expected `on:` triggers, least-privilege `permissions:`, and
  the inputs the caller relies on.
- Do not hard-code the current SHA value as an expected string. Match it with
  a pattern instead.
- Do not fail a test purely because Dependabot bumped the pinned SHA.

```python
import re

SHA_RE = re.compile(r"^[0-9a-f]{40}$")

def test_uses_pinned_full_sha(caller_step):
    ref = caller_step["uses"].split("@")[-1]
    assert SHA_RE.match(ref), f"expected a 40-hex commit SHA, got {ref!r}"
```

If a workflow's behaviour genuinely depends on a feature only present from a
particular commit onwards, express that as a comment or a changelog note, not
as a test assertion on the SHA string.

### Failure-mock test helpers

`installer/src/toolchain/tests/failure_mocks.rs` provides reusable helpers for
installer error-path tests that should stay deterministic and offline. They let
tests exercise failure handling without talking to `rustup`, downloading a
toolchain, or relying on network state.

`TOOLCHAIN_INSTALL_FAILURE_MESSAGE` and `COMPONENT_INSTALL_FAILURE_MESSAGE` are
the verbatim stderr payloads emitted by the mocks. The assertions match those
messages with exact equality, so wording changes fail immediately instead of
being hidden by looser substring checks.

`FailureSetup` packages the `InstallFailure` variant under test together with
any `additional_components` needed for that scenario. Pass the resulting value
to `setup_failure_mocks` to configure the command-runner sequence, and then to
`assert_failure_error` to check the resulting `InstallerError` variant.

```rust
let setup = FailureSetup {
    failure: InstallFailure::ComponentAdd,
    additional_components: &["rustfmt"],
};
setup_failure_mocks(&mut runner, &mut seq, channel, setup);
let err = toolchain.ensure_installed_with(&runner, setup.additional_components)
    .expect_err("component-add scenario should fail");
assert_failure_error(err, channel, setup);
```

`setup_failure_mocks(runner, seq, channel, setup)` wires the
`MockCommandRunner` sequence for the failure described by `setup` on the given
channel. It covers the shared rustc-version probe and the branch-specific mock
responses for toolchain install failure, component-add failure, or post-install
unusable toolchain.

`assert_failure_error(err, channel, setup)` checks that `err` matches the
expected `InstallerError` variant for the same scenario. When the shape does
not match, it panics with a message like
`"<Variant> for channel {channel} while exercising {failure}"`, which makes
multi-toolchain or multi-failure test failures much easier to diagnose.

### Other useful commands

```sh
make lint           # Run the composed Python and Rust lint gates (see below)
make typecheck      # Type-check every target without producing code
make test-doc       # Run the workspace doctests, which `make test` does not
make check-fmt      # Verify Rust, Markdown, and Python formatting
make fmt            # Apply Rust, Markdown, and Python formatting
make test-root-lib  # Run the whitaker root library's unit tests
make test-lint-core-gated  # Run the `dylint-driver`-gated lint-core tests
```

`make test` runs `whitaker_lint_core` without `dylint-driver`, because that
feature links compiler-private crates. `make test-lint-core-gated` runs the
crate's gated unit tests instead, which is where the compiler-bound helpers
such as `LocalItemKey` are exercised. Run it after changing anything under
`crates/whitaker_lint_core` that is gated on the feature.

`make test-doc` is a separate lane, not a subset of `make test`:
`cargo nextest` runs no doctests, and `--all-targets` excludes them, so only
this target compiles the examples in the public API documentation. It passes
`$(RUST_FLAGS)` and `$(DEV_STANDARD_FLAGS)` but deliberately omits the
`-C prefer-dynamic -Z force-unstable-if-unmarked` pair that `make test` and
`make typecheck` add; a doctest is compiled as its own crate, and
`force-unstable-if-unmarked` makes it fail to load the library it tests.
`DOCTEST_EXCLUDES` keeps out the crates whose doctests cannot compile without
`#![feature(rustc_private)]`, leaving the packages that carry the documented
public API. The default-feature rerun afterwards executes the three
`macro_aware_cognitive_complexity` policy examples that the all-features
selection deliberately excludes.

The selector handed to `cargo test --doc` is `DOCTEST_CARGO_FLAGS`, whose
default is `--workspace --all-features $(DOCTEST_EXCLUDES)`. Override it to run
a smaller selection, for example
`make test-doc DOCTEST_CARGO_FLAGS='-p whitaker_common'`. `CARGO_FLAGS` does
not narrow doctests: this lane never reads it, so a caller who narrows
`CARGO_FLAGS` still doctests the whole workspace.

The recipe assigns `RUSTFLAGS` itself but not `RUSTDOCFLAGS`, so the rustdoc
invocation inherits whatever the caller exported; the coverage workflow exports
both for that reason.

#### The `lint` gate is a composition

`make lint` is a composition, not a single command: it declares `interrogate`,
`skill-manifest-check`, `lint-python`, `lint-clippy`, and `lint-whitaker` as
prerequisites, and any lane can be dropped without any recipe line changing.

`lint-python` runs the pinned Ruff release over the repository root. Ruff
discovers its own source set from the checked-in `ruff.toml`, whose
`include = ["**/*.py"]` keeps discovery to Python files and which relies on
Ruff's default exclusions and the repository's ignore files. The configuration
names the rule families rather than inheriting Ruff's defaults, and the recipe
must not pass `--isolated`: that flag discards the configuration and silently
restores the default rule set. The policy itself is described under "Python
lint and formatting", and `tests/workflow_contracts/ruff_gate_contract_test.py`
pins the composition, the source set, and the configuration.

`lint-clippy` builds rustdoc for the workspace and then runs Clippy over
`CLIPPY_FLAGS`, which is
`--workspace --lib --bins --tests --benches --all-features`. `--all-targets` is
deliberately absent: the Dylint UI fixtures under `examples/` exist to contain
the anti-patterns the suite detects, so the workspace lint policy cannot
meaningfully apply to them. Warning denial comes from the variables, not from
the flags inline: `RUSTDOC_FLAGS` (`--cfg docsrs -D warnings`) is passed to
`cargo doc` and `RUST_FLAGS` (`-D warnings`) to `cargo clippy`. Drop either and
the gate turns green rather than red.

`lint-whitaker` runs the installed `whitaker` binary over every workspace
member (DF12-120), in two runs. The first selects `--workspace` with every
target and excludes the crates in `WHITAKER_FIXTURE_CRATES`
(`no_expect_outside_tests` and `no_unwrap_or_else_panic`). Those two crates
keep deliberately violating `fail_*` UI fixtures under `examples/`, and the
suite does not honour an in-source `#[allow]` or `#[expect]` for its own lints
(<https://github.com/leynos/whitaker/issues/270>), so the fixtures cannot be
scoped in place. The second run selects those two crates with their library,
binaries, tests, benches, and `pass_*` examples. Only the `fail_*` examples are
unlinted, and they are named here for that reason. The lint crates, the
`rustc_*` shims, the aggregate suite, and the `whitaker` root crate all build
under the suite, so none of them needs a name-based exclusion.

The vendored `dylint_testing` crate is a path dependency of every lint crate,
so the suite lints it too. It is a patched copy of an upstream crate, so
`dylint.toml` exempts it by name from `no_std_fs_operations`. Test targets that
stage ambient fixture trees go through
`whitaker_common::test_support::fixture_fs::open_root` instead of naming an
exemption. That function is the single ambient grant: it returns a `cap_std`
`Dir` for a test's root (a `TempDir`, `CARGO_MANIFEST_DIR` or the workspace
root), opened once per test or fixture, and the test works through it with
relative paths (`root.write("x", ..)`, `root.create_dir_all("a/b")`), taking
the absolute paths it gives the code under test from the root's path. Among
test targets, `ui::harness_lock` is the one exempt by path, because the
cross-process lock of the rstest-helper UI harness shares absolute canonical
lock paths that a `Dir` cannot express; `dylint.toml` also exempts two
unit-test modules that capture `tracing` output (`::tests`), two more
(`whitaker::adapters::check::tests` and `whitaker::cli::check::tests`) that
stage installations, snapshot bundles and stub `cargo` scripts at ambient
temporary paths, and a production module that classifies symlinked library
directories.

`fixture_fs` exports four more items beside `open_root`. `Dir` and
`CapSystemTime` are re-exports of cap-std's `Dir` and `SystemTime`, so a test
needs no direct cap-std dependency; `CapSystemTime` is the type of the
timestamps fixtures set and compare. `lock_exclusive(root, name)` opens `name`
inside `root`, creating it when absent, and takes an exclusive cross-process
lock on it, blocking until the lock is free. It returns a `FileLock`, which
releases the lock when it is dropped. The lock comes from the `fs2` crate, not
from `File::lock`, because `File::lock` needs Rust 1.89 and the installer's
minimum supported Rust version is 1.88.

The suite is selected with `--lib whitaker_suite` rather than `--all` because
`cargo-dylint` warns and exits 0 when it discovers no libraries; naming the
aggregate turns a missing or partially installed suite into an error instead of
a silent pass.

The `whitaker` binary is a prerequisite the Makefile cannot install. The
`linux-full` CI job provides it in its own `Install Whitaker` step, after
restoring the installer cache and before the `Lint` step, and pins it at the
workflow-level `WHITAKER_INSTALLER_VERSION`. The pin matters: the installer
carries the embedded `dependency-binaries.toml` that pins `cargo-dylint` and
`dylint-link`, and the Clippy snapshot must match the resolved Dylint libraries.

#### `test-root-lib` and the root package

The separate target exists because of the lint crate that used to live at the
repository root. Under a workspace-wide `--all-features`, Cargo unified the
`dylint-driver` feature into its integration-test binaries, which cannot link
`rustc_private`; rustc failed the whole build with "cannot satisfy dependencies
so `std` only shows up once" across 19 prelude crates. The lint code now lives
in `whitaker_lint_core`, which keeps the same exclusion and feature-free pass,
and the root package declares no features of its own. Its library builds in
every configuration, so its unit tests run in the separate `test-root-lib`
target, which `make test` invokes and which uses `--lib` to keep the package
named by a gate.

Those tests are not incidental: the root library's adapters, including
forwarding and library-path resolution, run there under a gate that names the
package. The Dylint copy-library guard no longer lives in the root package. The
vendored `dylint_testing` (`build_env`) treats the library the harness built
with `dylint-driver` as prepared and computes its location itself, and
`whitaker_lint_core` passes the flag to its own library build, so
`dylint_testing` does not copy its default-feature rebuild over that library.
Without the guard the UI harnesses fail with
``could not find `dylint_version` ``. If the underlying link problem is ever
fixed, `test-root-lib` may be retired; the contract test in
`tests/workflow_contracts/lint_makefile_test.py` applies only when a
`TEST_EXCLUDES` override names the root package, and then requires that
`test-root-lib` still runs its library tests.

`crates/whitaker_lint_core/tests/nextest_ui_filter.rs` is an integration binary
of `whitaker_lint_core`, another package `TEST_EXCLUDES` skips, so the main
pass does not run it and `test-root-lib`'s `--lib` does not reach it either.
The feature-free core pass runs it. It guards `.config/nextest.toml`, where the
`serial-dylint-ui` group serializes the Dylint UI harnesses and the
slow-timeout overrides size their builds. A filter that stops matching, or an
override shadowed by an earlier broad clause, does not fail any build; it
silently stops serializing and sizing, and the symptom appears later as flaky
Windows CI, far from the configuration that caused it. Two dedicated targets,
`test-nextest-filter` and `test-nextest-slow-scope`, used to rebuild whole
trees to check this and the slow-installer selection, and were removed because
they tested harness configuration with real builds (ruling DF12-109); the
in-process guards in `nextest_ui_filter.rs` and `tests/nextest_slow_filter.rs`
remain.

The contract suite checks that `test-root-lib` selects `--lib` and not
`--tests`; the opposite mistake would produce a green gate that runs the wrong
binary.

## Module layout and test placement

### The 400-line module budget

`AGENTS.md` states that no single code file may be longer than 400 lines. The
limit has a machine implementation — `module_max_lines`, one of Whitaker's own
dylint lints, measures the source lines occupied by a module and warns when the
count exceeds a configurable `max_lines` threshold, which defaults to 400 — but
that implementation does not yet run against this repository. See
[Where the budget is checked](#where-the-budget-is-checked) for what does and
does not execute.

The budget is a readability rule. A module of that length has stopped being
reviewable in one sitting, so growth past the limit is answered by decomposing
the module, not by raising the threshold.

The reasoning behind the layout rules below, including the alternatives that
were rejected, is recorded in
[ADR 0006](./adrs/adr-0006-directory-based-module-layout.md).

### Directory modules

A module that has grown into submodules becomes a directory whose root file is
`mod.rs`, for example `installer/src/install_flow/mod.rs` and
`installer/src/toolchain/mod.rs`. The self-named-sibling form, where
`install_flow.rs` sits next to an `install_flow/` directory, is not the
convention here: 48 `mod.rs` files are tracked outside `vendor/`, and no path
has both `name.rs` and `name/mod.rs`. The last two single-child outliers,
`installer/src/cli.rs` and `crates/conditional_max_n_branches/src/driver.rs`,
were converted, so the form is now absent rather than merely discouraged.

Directory modules nest. `installer/src/toolchain/tests/` is a `tests/`
directory module with its own `mod.rs`, holding `test_helpers.rs` and a further
`failure_mocks/` subdirectory.

### Sibling test modules

An inline `#[cfg(test)] mod tests { … }` block that grows large enough to
threaten the 400-line budget moves to a sibling file. The declaration keeps the
module's name, and an explicit `#[path]` attribute points it at the file:

```rust
#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
```

Three shapes of this appear in the tree.

- **File-module sibling.** The extracted file is a sibling of the module file,
  wired with `#[cfg(test)]` plus `#[path = "<name>_tests.rs"]`.
  `installer/src/list.rs` gains `installer/src/list_tests.rs`,
  `installer/src/dependency_binaries/install/downloader.rs` gains
  `downloader_tests.rs`, and `installer/src/deps/tests.rs` gains
  `policy_tests.rs` and `tests_repository.rs`.
- **Directory-module `tests.rs`.** Inside a directory module the attribute is
  unnecessary, because Rust already resolves it, so a bare
  `#[cfg(test)] mod tests;` resolves to `tests.rs` in the same directory.
  `installer/src/toolchain/mod.rs` ends with that declaration, and
  `installer/src/install_flow/mod.rs` reaches `dependency_check_tests.rs` the
  same way, with a bare `#[cfg(test)] mod dependency_check_tests;`.
- **Nested tests directory.** When the tests themselves need helpers and
  submodules, they become a `tests/` directory module with a `mod.rs`.

The `#[path]` form is preferred for the file-module case because `mod tests;`
keeps the test module's name, `tests`, and therefore its module path unchanged,
while the attribute places the file beside the module rather than in a
directory of its own. Left to the default location, a bare `mod tests;` in
`list.rs` resolves to `list/tests.rs`; naming the declaration after the file, as
`mod list_tests;`, would rename the module to `crate::list::list_tests` and
still resolve to `list/list_tests.rs`, not to a sibling. Only the attribute
puts the file beside `list.rs` while keeping the module named `tests`.

Renaming the module would not break `super::`, since the module stays a child of
`list`; what breaks is `crate::` paths such as `crate::list::tests::…` and
`cargo test` filters naming `tests`. With the attribute the production file
drops back under the budget without folding a behaviour change into a purely
structural edit. A test file extracted this way still carries a `//!`
module-level doc comment, matching the repository rule that every module begins
with one.

`installer/src/deps/tests.rs` shows the one variation on this. It is not a
module file in its own right: `installer/src/deps/mod.rs` declares it as
`#[cfg(test)] mod tests;`, so the whole file is already test-only. Its own
children therefore omit `#[cfg(test)]`, which would be redundant. They still
carry `#[path]`, because no `deps/tests/` directory exists for a bare `mod` to
resolve into:

```rust
#[path = "policy_tests.rs"]
mod policy;

#[path = "tests_repository.rs"]
mod repository;
```

Add `#[cfg(test)]` to an extracted test module only when nothing above it
already restricts it to test builds.

The convention is repository-wide rather than installer-only: 65 tracked `.rs`
files contain a `#[path = "` anchor.

### Where the budget is checked

`make lint` includes a Python lane that does not affect this budget. Its three
Rust steps are the ones that do, and the last of them enforces the budget:

1. `cargo doc --workspace --no-deps` under `RUSTDOCFLAGS="-D warnings"`.
2. `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
3. `make lint-whitaker`, which runs the Whitaker Dylint suite:

   ```sh
   whitaker --lib whitaker_suite -- <packages> --all-targets --all-features
   ```

`module_max_lines` is one of Whitaker's own Dylint lints, and the suite
aggregate `whitaker_suite` includes it. Naming the aggregate library rather than
`--all` is deliberate: `cargo-dylint` warns and exits zero when it discovers
no libraries, so `--all` would let a missing or partially installed suite pass
silently. The third step therefore fails the gate if the lint crates are not
installed, and runs `module_max_lines` over every listed package's targets.

The lint measures each module's source span and fires above
`ModuleMaxLinesConfig::default_max_lines()`, which is 400. Crate roots are not
measured, which is why `installer/src/main.rs` and `tests/bootstrap_run.rs` may
exceed the budget: they are entry points, not modules another file can split.
Out-of-line `mod name;` declarations are measured by the file they reference,
so moving tests into a sibling file reduces the parent's count.

The threshold is configured as TOML under `[module_max_lines]`, not by a
compiler flag. The shape is documented in
[`docs/whitaker-cli-design.md`](./whitaker-cli-design.md). This workspace uses
the default, so there is no `[module_max_lines]` table in `dylint.toml`.

`dylint.toml` does configure one lint: `[no_std_fs_operations]` lists crates
excluded from the capability-based filesystem policy. That table is the only
working suppression for that lint, because the exclusion check matches on
`tcx.crate_name()`, the Rust crate identifier, rather than the hyphenated Cargo
package name.

The layout convention itself is recorded in
[ADR 0006](./adrs/adr-0006-directory-based-module-layout.md).

## Lint policy checks

The workspace lint policy is declared in three places, and the compiler checks
none of them against the others: the `[workspace.lints.*]` tables in the root
`Cargo.toml`, the `[lints] workspace = true` opt-in in every member manifest,
and the `lint` recipe that applies them through `cargo doc` and `cargo clippy`
with `-D warnings`. Each can drift without a diagnostic. A member that drops
the opt-in compiles under Cargo's default lint set, and a narrowed recipe keeps
exiting zero while checking fewer targets.

[`tests/workflow_contracts/lint_gate_contract_test.py`](../tests/workflow_contracts/lint_gate_contract_test.py)
pins all three, so any drift fails `make test-workflow-contracts` rather than
quietly reducing coverage. `vendor/dylint_testing` is the recorded exception:
`cargo vendor` writes a Cargo-normalized manifest that cannot inherit the
workspace table, so that crate carries its own inline `[lints.*]` tables. It
stays a workspace member precisely so it is still built and linted, which the
contract also pins.

The Clippy lane runs two commands:

```sh
RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" cargo doc $(CARGO_LOCKED) --workspace --no-deps
cargo clippy $(CARGO_LOCKED) $(CARGO_FLAGS) -- $(RUST_FLAGS)
```

The Python lane (`make lint-python`) runs separately and reads `ruff.toml`
rather than any Cargo flag.

`CARGO_FLAGS` defaults to `--workspace --all-targets --all-features` and
narrows the Clippy lane only; `cargo doc` always covers `--workspace`.
`RUSTDOC_FLAGS` defaults to `--cfg docsrs -D warnings`, so a rustdoc warning
fails the gate as well as a Clippy one, and `RUST_FLAGS` defaults to
`-D warnings`. `CARGO_LOCKED` is empty by default, so a local run may update
the lockfile; pass `CARGO_LOCKED=--locked` to require a clean one. All four are
Make variables: override `CARGO_FLAGS` to check a narrower Clippy set while
iterating, but leave the `?=` defaults alone when validating a commit.

## Python lint and formatting

`make lint` includes `lint-python`, and `make check-fmt` includes
`ruff format --check .`; `make fmt` applies the same formatter. All three read
the repository-root `ruff.toml`. The `RUFF_VERSION` Make variable pins the
release, and the version is part of the policy: raise it deliberately, with the
configuration and this document, rather than letting a floating tool change
what the gate certifies.

The configuration states the policy instead of inheriting Ruff's defaults,
which changed materially in 0.16 and 0.17. The effective settings are:

```toml
target-version = "py314"
line-length = 88
include = ["**/*.py"]

[lint]
select = ["E4", "E7", "E9", "F", "D", "ANN", "E501", "S101", "PLR0913", "PLR0917"]

[lint.pydocstyle]
convention = "numpy"

[lint.per-file-ignores]
"**/tests/**" = ["S101", "PLR0913", "PLR0917"]
"**/test_*.py" = ["S101", "PLR0913", "PLR0917"]
"**/*_test.py" = ["S101", "PLR0913", "PLR0917"]
```

`E4`, `E7`, `E9`, and `F` are the core Pyflakes and pycodestyle set the old
invocation ran. `D` enforces NumPy-convention docstrings, the style these
modules already use; `ANN` requires argument and return annotations; and `E501`
enforces the 88-column limit. `S101` and the two `PLR` argument-count rules
apply to production code. Test modules and shared test helpers assert and take
long parameter lists by design, so the three test patterns ignore those rules
only there. `include` keeps Ruff off the Markdown tree: since 0.16 the
formatter discovers Markdown code blocks, and this repository's documentation
is not a Python source set.

The rule set is stable rather than preview. A preview rule can change between
releases, and a gate should not change what it certifies because a pin moved.
Never re-add `--isolated` to make a release pass: it discards this
configuration and restores the default rule set, which is the defect the gate
was created to remove.

`tests/workflow_contracts/ruff_gate_contract_test.py` pins the composition, the
repository-root source set, the formatter halves, the rule families, the
test-only ignores, and the CI ordering that installs uv before `check-fmt`. It
also runs the pinned Ruff over the working tree and compares the files it
discovers with `git ls-files '*.py'`, so a shrunken source set fails
`make test-workflow-contracts` rather than passing quietly.

## Python script interpreter convention

Every Python script that a workflow or the `Makefile` runs by path carries the
same preamble, a shebang above a script-metadata block, and is committed with
its executable bit set:

```python
#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
```

Call sites invoke the script directly, never as `python <script>`. The reason
is release-specific. The x86_64 GNU/Linux legs of `release.yml` and
`rolling-release.yml` run on `ubuntu-22.04` to hold the `GLIBC_2.35` baseline,
and that image's `python` is 3.10. A script handed to that interpreter runs on
a version nobody chose, so the first use of a newer standard-library feature,
`tomllib` being the one that has already happened, fails at release time and
nowhere else. `setup-rust` installs `uv` on every runner, so the shebang
resolves on Linux, macOS, and Windows alike.

The executable bit matters as much as the shebang: without it a fresh checkout
fails with exit code 126, and files created by tooling default to mode 644.

`tests/workflows/test_ci_script_interpreter_contract.py` discovers the call
sites rather than listing them, so a new script or a new caller is covered
automatically. It fails if a call site reverts to an ambient interpreter, if a
directly invoked script loses its shebang or its `requires-python`, or if Git
records the script as non-executable.

## Markdown formatting checks

`make fmt` runs `mdformat-all`, which applies the repository's `mdtablefix`
options and then fixes Markdown lint findings. `make check-fmt` invokes
`scripts/check-markdown-format.sh` after the Rust formatter check. The Makefile
passes every Markdown source outside repository and tool caches to that script
in batches.

The checker owns only the non-mutating comparison boundary. It copies each
source to a temporary directory, asks `mdtablefix` and `markdownlint-cli2` to
apply the same fixing passes as `mdformat-all`, and compares the result with
the original source. It accepts either LF or CRLF when the content is otherwise
identical, and removes the temporary directory on exit. It never formats or
rewrites a working-tree file. `mdtablefix` remains the owner of table padding
and paragraph wrapping; `markdownlint-cli2` remains the owner of Markdown lint
rules and its fixing pass. The `linux-full` CI job installs both pinned tools
before running `make check-fmt`; it caches `mdtablefix` but the shared action
verifies its workflow-level version pin. This makes a cold runner and a stale
cache produce the same canonical output.

Keep the script scoped to `make check-fmt` and its focused process tests. Reuse
it when another repository-owned gate needs to verify this exact Markdown
canonical form, rather than reproducing the staging and line-ending logic in a
second wrapper. Keep its formatter flags in step with `mdformat-all`, and use
the `MDTABLEFIX` or `MDLINT` Makefile override when a locally installed
formatter is not on the default `PATH`.

Run the focused checker tests with:

```sh
make test-markdown-format
```

The target uses isolated `uv` dependencies and does not rewrite Markdown
sources or other tracked files.

## Python docstring coverage

`make lint` depends on `make interrogate`, which requires a docstring on every
module, class and function in the Python files under `installer/scripts`,
`scripts` and `tests`. The target runs interrogate 1.7.0 through `uv tool run`
with `-vv --fail-under 100`, so it needs `uv` on the path, and it also fails on
any `MISSED` row because the rounded percentage can hide a single gap. Add a
new Python directory to `INTERROGATE_TARGETS` in the Makefile.
`tests/workflow_contracts/interrogate_gate_test.py` holds the wiring: it checks
that `lint` reaches the target, the pin and the flags, that every directory
holding Python is a target, and that a failing or `MISSED` report fails the
target.

## Skill manifest checks

Every directory under [`skills/`](../skills/) carries a `SKILL.md` whose YAML
frontmatter is an Agent Skills manifest. The manifest `name` is the discovery
name a strict loader uses, so a manifest that omits it is not discoverable.

`make lint` depends on `make skill-manifest-check`, so the contract is enforced
by the standard gate sequence rather than by a separate opt-in run. Four
targets implement it:

- `make skill-manifest-check`
  - Aggregate target; runs all three targets below.
- `make skill-frontmatter-lint`
  - Extracts the YAML frontmatter block of each `SKILL.md` with `awk` and pipes
    it to `yamllint` under the inline `SKILL_YAMLLINT_CONFIG`. That
    configuration is the default rule set with `line-length` disabled, because
    a manifest `description` is legitimately one long line.
- `make skill-manifest-validate`
  - Runs `skills-ref validate` over each skill directory to enforce the Agent
    Skills manifest schema.
- `make skill-metadata-check`
  - Runs `scripts/check_skill_metadata.py` directly over each skill directory,
    rejecting a `metadata` key that is present but is not a mapping, and any
    `metadata` value that is not a string. The script's own uv shebang and
    inline dependency pin select its interpreter and YAML parser.

Run the checker's unit tests with `make test-skill-metadata-check`.

All four read `SKILL_DIRS`, which defaults to every `skills/*/SKILL.md`
directory and can be overridden to check one skill or a fixture:

```sh
make skill-manifest-check SKILL_DIRS=skills/addressing-whitaker-findings/
```

Whitaker has no Python project manifest to hold a development dependency group,
so the three tool pins live in the Makefile beside the other uv tool pins:
`YAMLLINT_VERSION` for the `yamllint` release from PyPI, `SKILLS_REF_COMMIT`
for the Agent Skills reference validator, fetched from the `agentskills`
repository at a full commit SHA in the `skills-ref` subdirectory, and
`PYYAML_VERSION` for the `pyyaml` release, mirroring the inline pin in
`scripts/check_skill_metadata.py`. All three run through `uv`, so a cold runner
and a warm cache resolve the same versions.

`skill-frontmatter-lint` enables `errexit` and `pipefail` so the target fails
on the first offending manifest. Without them the shell `for` loop would exit
with the status of its final iteration, letting a conformant trailing skill
mask a malformed earlier one, and a manifest that `awk` cannot read would be
reported only by the pipeline.

`skills-ref` coerces every `metadata` value with `str(v)` rather than rejecting
other shapes, so a YAML sequence survives validation but reaches consumers as a
Python repr. Keep `metadata` a mapping of strings to strings and encode
multi-valued entries as one string; `skill-metadata-check` rejects the
coercible shapes because the schema check cannot see them.

The contract is pinned by
[`tests/workflow_contracts/skill_manifest_contract_test.py`](../tests/workflow_contracts/skill_manifest_contract_test.py),
which runs with the rest of the gate contracts under
`make test-workflow-contracts`. It asserts that the shipped manifests validate,
that the default `SKILL_DIRS` glob discovers every one of them, and that
manifest validation cannot pass vacuously: an absent or empty `name`, a
malformed non-final manifest, and a manifest `awk` cannot read must each fail
the gate. It also pins what the metadata checker must reject: a sequence value,
an integer value, and a sequence `metadata`, plus a conformant fixture that
must still pass. It asserts that a schema failure ordered before a conformant
skill fails `skill-manifest-validate`. Finally, it asserts that
`skill-manifest-check` still depends on `skill-metadata-check`, and that `lint`
still depends on `skill-manifest-check`, so dropping either prerequisite fails
the contract rather than silently disabling validation.

## Mutation-testing workflow contract tests

Whitaker runs scheduled, informational mutation testing through a thin caller
workflow,
[`.github/workflows/mutation-testing.yml`](../.github/workflows/mutation-testing.yml),
which delegates to the shared reusable workflow
`leynos/shared-actions/.github/workflows/mutation-cargo.yml`. The heavy lifting
— running `cargo-mutants`, sharding, and summarizing survivors — lives in
`shared-actions`; this repository carries only declarative configuration. The
run is **informational only**: it never gates a pull request. Survivors are
reported through the job summary and downloadable artefacts so they can be
triaged into tests, not enforced as a blocking check.

The workflow runs in two modes. A **daily schedule** (04:50 UTC) fires a
change-scoped run that mutates only the source files touched within the
detection window, so quiet days are cheap no-ops. A **manual dispatch** (the
Actions "Run workflow" control) mutates the whole workspace; select a branch in
that control to exercise a feature branch.

The caller passes a small set of configuration inputs, each carrying intent:

- `paths` — `src/,cli/,common/,crates/,installer/,suite/`, the workspace member
  prefixes rooted at the repository root; there are no top-level `examples/` or
  `benches/` directories to add. Every member must appear here, because a
  member missing from `paths` is invisible to change detection: a day whose
  only Rust changes land in it produces no matrix entry and the run is skipped.
  The workflow contract tests ask Cargo for the effective member list and each
  package's targets, so a path dependency Cargo promotes implicitly and a
  custom target outside `src/` are checked as well.
- `exclude-globs` — scaffolding whose surviving mutants would be noise rather
  than genuine test gaps: the `rustc_*` proxy crates and the `clippy_utils`
  stub (both re-export compiler internals), each lint's `ui/` and `examples/`
  dylint fixtures, shared test infrastructure in
  `crates/whitaker_lint_core/src/testing` and `common/src/test_support`, and
  `vendor/dylint_testing`, the vendored fork of an upstream crate that
  `--workspace` would otherwise reach. It also excludes source that the
  default-feature baseline never compiles: the lint crates'
  `dylint-driver`-gated driver, config, diagnostics, context, and helper
  modules, `suite/src/driver.rs`, the Kani harnesses, and the Windows-only
  installer test module. `cargo-mutants` enumerates module files without
  evaluating their `cfg`, so an unexcluded feature-gated module would report
  survivors for code the tests never built. Kani-only items that share a file
  with production code cannot be removed by path without losing the compiled
  code, so a mutant-name filter removes them instead.

A change set consisting only of excluded files is still detected as source and
then enumerates nothing. The pinned shared workflow fails that empty unsharded
run by default rather than reporting success, so it is a visible failure rather
than a silent pass. Detection does not receive `exclude-globs`, so turning that
failure into a distinct skip is an upstream change in `leynos/shared-actions`.

It passes `extra-args: --workspace --test-tool nextest` plus the Kani-only
`--exclude-re` filter, and selects no features, so cargo-mutants tests each
package with its default features under nextest. The test tool matters:
`make test` and every other gate use nextest's process-per-test isolation, and
the installer tracing test depends on it because `cargo test` shares global
callsite interest between tests. The `setup-commands` input installs nextest in
each mutants job. `--workspace` is load-bearing: this workspace has a root
package alongside its members and sets no `default-members`, so without it
`cargo-mutants` mutates only the root package, and a changed file under `cli/`,
`common/`, `crates/`, `installer/` or `suite/` enumerates no mutants at all.
The two inputs have to agree: detection scopes the run through `paths`, and
`--workspace` is what makes the corresponding packages mutable once it does.
Passing `--all-features` enabled `dylint-driver` on the lint crates, Cargo
unified that feature into their integration-test binaries, and those binaries
cannot link the compiler's `rustc_private` libraries: every shard of run
33961579896 failed its baseline with 19 "only shows up once" errors before
testing a mutant. The root `whitaker` package declares no features, so its
default set is the whole of it. The driver configuration is still exercised
elsewhere: `make publish-check` builds every lint crate with
`--features dylint-driver`, which is the configuration users load.

Unlike the all-feature `make test` pass, the mutation caller includes
`whitaker_lint_core` and the `function_attrs_follow_docs`, `module_max_lines`,
and `no_expect_outside_tests` lint crates in mutation scope (only their
`ui/`/`examples/` fixtures are excluded), now under their default features. The
root `whitaker` package is an ordinary CLI crate; compiler-private driver code
and its `feature(rustc_private)` use live in `whitaker_lint_core`. The three
listed lint crates still enable `feature(rustc_private)` under `dylint-driver`
and need the dynamic-linking `RUSTFLAGS`
(`-C prefer-dynamic -Z force-unstable-if-unmarked`) that the `test` and
`typecheck` Makefile targets inject per invocation — see the note in
[`.cargo/config.toml`](../.cargo/config.toml), which deliberately keeps that
flag out of workspace-wide configuration because it would break `cargo install`
for `whitaker-installer`. The shared mutation workflow has no equivalent
per-crate RUSTFLAGS step, so it cannot reproduce `TEST_CARGO_FLAGS` faithfully
across the whole workspace. Consequently this adoption is **pin-only**: the
caller declares the best approximation of the CI scope it safely can, rather
than a `--test-workspace` equivalent of `make test` crate-for-crate, and the
contract test asserts that this declared configuration holds.

### The mutation baseline guard

`make mutation-baseline` runs two default-feature baselines:
`cargo test --locked -p whitaker`, the caller's own package, and
`cargo test --locked -p whitaker_lint_core`, whose `ui_harness`,
`lint_template`, and `config_loading` test binaries the original run failed to
link. Both use no feature flags and the lane's standard `-D warnings`, with
none of the Dylint dynamic-linking flags. The `coverage-check` pull-request
lane compiles them, without running them, in a step named "Build the mutation
baseline", after the doctests, through `make mutation-baseline-build`. A
baseline that stops linking therefore fails the pull request instead of a
scheduled run. Running the tests as well would repeat what other lanes execute,
including a nested trybuild build
(`ortho_config_and_clap_derives_compile_together`) that took about ten minutes
cold; `windows-compat` runs that test through `make test`. The root package
declares no features, so its default set is its whole set; what no other lane
builds is the shape. `make test` and `make coverage` add
`-C prefer-dynamic -Z force-unstable-if-unmarked`, `test-root-lib` builds only
the root library, and the core package's ordinary pass uses Nextest with
`--no-default-features`. The workflow contract tests check the two packages,
and that each recipe command's feature tokens match the caller's `extra-args`.

`coverage-check` is hosted and has no compiler cache, so no trunk job compiles
these shapes for it.

[ADR 0004](adrs/adr-0004-pin-only-mutation-testing-contract.md) records this
decision, its 2026-11-11 amendment, its alternatives, and the accepted
limitations.

The `uses:` reference pins the shared workflow to a full 40-character commit
SHA rather than a branch or tag, so a force-push upstream cannot silently
change what runs here. The contract test asserts only that the pin is a full
commit SHA, not a particular value, so Dependabot bumps it automatically
without any accompanying test edit.

### Workflow contract tests

Because the caller is configuration rather than code, a contract test suite,
[`tests/workflow_contracts/mutation_testing_test.py`](../tests/workflow_contracts/mutation_testing_test.py),
pins the shape it must uphold, failing the pull request when the caller drifts
— repointing the pin at a branch, widening the token scope, or dropping a
configuration input — rather than letting the breakage surface only in a
scheduled run. Run it locally with:

```sh
make test-workflow-contracts
```

which wraps
`uv run --with 'pytest>=8' --with 'pyyaml>=6' --with 'hypothesis>=6' pytest
tests/workflow_contracts --doctest-modules -q`.

Two of those flags are load-bearing rather than incidental. `--doctest-modules`
collects the examples in the support modules' docstrings, so an example that
states what a reader answers is executed rather than merely read; a helper
whose documented answer drifts from its behaviour fails here. `hypothesis` is
required by the property suites in this directory, and running the target
without it fails during collection rather than skipping them: those modules
import it at module scope, so pytest reports `ModuleNotFoundError` for each and
stops.

The suite validates:

- the `uses:` reference targets `mutation-cargo.yml` pinned to a full commit
  SHA;
- the `with:` block carries exactly the expected `paths` and `exclude-globs`
  configuration described above;
- the caller selects no feature that enables `dylint-driver`, in any spelling
  cargo-mutants accepts, including one nested inside a `--cargo-arg` or
  `--cargo-test-arg` value, and the root package's default features exclude the
  driver;
- job permissions are least-privilege (`contents: read`, `id-token: write`)
  and the workflow-level default token scope is empty;
- `concurrency` serializes runs per ref without cancelling one in progress;
  and
- the triggers keep the daily schedule and a plain `workflow_dispatch` with no
  legacy branch input.

## Proof workflows

Whitaker now ships repository-managed proof tooling for the formal verification
work introduced around decomposition advice and the clone-detector pipeline.
Run these commands from the workspace root.

### Clone-detector index structure

The clone-detector index code is grouped under
`crates/whitaker_clones_core/src/index/` by the candidate-generation feature it
serves. The module split keeps the public constructor contracts small enough to
test and verify directly:

- `fragment_id.rs` owns the `FragmentId` newtype. It is intentionally separate
  from the LSH and pair types because its lexical ordering is a contract that
  unit tests, BDD scenarios, and the Verus sidecar all rely on.
- `types.rs` owns `CandidatePair`, `LshConfig`, and the fixed MinHash
  signature types. `CandidatePair::new` consumes already validated `FragmentId`
  values, suppresses self-pairs, and canonicalizes distinct pairs by the
  ordering supplied by `FragmentId`.
- `lsh.rs` and `minhash.rs` own the indexing and sketching algorithms that use
  those small domain types, while `error.rs` keeps the index error contract out
  of the algorithm modules.
- `mod.rs` re-exports the public index surface so callers import
  `FragmentId`, `CandidatePair`, `LshConfig`, `LshIndex`, and `MinHasher`
  through `whitaker_clones_core` rather than depending on the internal module
  layout.

The `FragmentId` reorganization was done to remove a type-ownership tangle in
`types.rs`. Keeping the identifier newtype in its own module makes the trusted
ordering bridge in `verus/clone_detector_candidate_pair.rs` easy to audit:
Verus trusts the derived production ordering for `FragmentId`, while ordinary
tests pin the concrete string-backed behaviour.

The direct `CandidatePair::new` coverage lives in the clone-core crate:

- Unit tests in `crates/whitaker_clones_core/src/index/tests.rs` cover
  self-pair suppression, already ordered inputs, reversed inputs, and the
  lexical edge case `fragment-10 < fragment-2`.
- The BDD harness in
  `crates/whitaker_clones_core/tests/candidate_pair_behaviour.rs` exercises the
  same public constructor through `rstest-bdd` steps.
- The feature file is
  `crates/whitaker_clones_core/tests/features/candidate_pair.feature`.
- The test dependencies are declared in
  `crates/whitaker_clones_core/Cargo.toml` as `rstest`, `rstest-bdd`, and
  `rstest-bdd-macros`.

The direct `MinHasher::sketch` invariant coverage is split between ordinary
tests and Kani:

- Unit tests in `crates/whitaker_clones_core/src/index/tests.rs` cover
  deterministic sketches, duplicate-hash insensitivity, reordered set
  semantics, empty input, and representative full-width `u64` hash values.
- The BDD harness in
  `crates/whitaker_clones_core/tests/min_hash_lsh_behaviour.rs` includes a
  duplicate-retained-hash candidate-generation scenario.
- Verus proves the Type-3 cosine model in
  `verus/clone_detector_type3_cosine.rs`: cross-multiplication equivalence
  (P1), the six-decimal rescale (P2), the square-root brackets (P3), forward
  printed-score honesty (P4), Cauchy–Schwarz (P5) and the one-million bound
  (P6). The file uses no trust shortcut. `#[verifier::nonlinear]` on the lemmas
  that need integer multiplication is a solver annotation, not an assumption.
  The runtime ties itself to the model by mirroring the spec functions
  expression for expression, asserting the same witnesses row for row, and
  re-checking the brackets at runtime.
- The loop-free threshold-order comparison is **not** bounded-model-checked.
  Kani 0.67's CBMC cannot discharge symbolic 128-bit products at any domain
  size: a probe of two 8-bit symbolic operands multiplied as `u128` also missed
  a 600 s budget at under 400 MiB, so the cost is the multiplier's bit-blast,
  not the value space. `run1/kani.rs` instead states the widening bound as a
  compile-time assertion (`WIDENING_IS_LOSSLESS`), which is the whole
  justification for widening two `usize` operands to `u128`, and carries eight
  concrete `rstest` rows over the contract at its boundaries. `BigUint`-oracle
  property tests in `run1::classify` cover the comparison itself, and the Verus
  proofs cover the arithmetic. No harness covers it, and a normal group run
  says nothing about it; `scripts/run-kani.sh` explains the omission only when
  a harness matching `verify_threshold_order*` is requested by name.
- Kani checks the empty-input error through `MinHasher::sketch`, the lane
  minimum for the fixed mixed hashes of `0` and `u64::MAX` through
  `minimum_mixed_hash`, and sorting/deduplication of four fixed fingerprints
  through `unique_hashes`. These bounded proofs do not establish non-empty
  full-signature determinism or general duplicate-hash insensitivity; ordinary
  tests retain those broader runtime obligations.

The direct `LshIndex` invariant coverage is also split between ordinary tests
and Kani:

- Unit tests in `crates/whitaker_clones_core/src/index/tests.rs` cover no
  self-pairs, canonical pair ordering, repeated-band deduplication, and
  insertion-order independence through the public `candidate_pairs()` API.
- The BDD harness in
  `crates/whitaker_clones_core/tests/min_hash_lsh_behaviour.rs` exercises LSH
  candidate generation as part of the token-pass behaviour surface.
- The Kani harnesses in `crates/whitaker_clones_core/src/index/kani.rs` use a
  proof-specific candidate-generation model. In Kani builds, `insert` records
  up to four fragments and their compact band keys;
  `candidate_pair_summary_for_kani` compares each recorded fragment pair
  directly, emits it when any recorded band matches, and applies
  `CandidatePair::new`. This model does not execute production
  `candidate_pairs` or `add_bucket_pairs`, nor the production B-tree bucket
  enumeration and cross-bucket deduplication. Runtime tests and the BDD
  scenario cover those production paths. The canonical-order harness uses
  `CandidatePair::new` for both its modelled and expected pairs, so it checks
  reversal invariance but is not an independent oracle for that constructor's
  ordering rule.

### Clone-detector AST structure

The clone-detector AST code is grouped under
`crates/whitaker_clones_core/src/ast/`. It is deliberately split into one
parser adapter and several parser-agnostic domain modules:

- `lowering.rs` is the only AST source file that may import `ra_ap_syntax`,
  `ra_ap_parser`, or `rowan`. It parses a Rust file, maps byte spans to the
  smallest covering syntax node, and lowers that node into the owned
  `NormalizedTree` representation.
- `tree.rs` owns the lowered domain types: `NormalizedTree`,
  `NormalizedNode`, `KindId`, `Depth`, `LeafClass`, and `ByteSpan`. `KindId` is
  an in-memory token and must not be persisted.
- `hash.rs` owns `AstHash` and `canonical_hash`.
- `features.rs`, `hash.rs`, and `cover.rs` operate only on the lowered domain
  types. They must not depend on parser crates or import the adapter module.
- `tests.rs` and the `tests/ast_*` behavioural suites cover feature math,
  parser lowering, snapshots, property tests, and the module-boundary guard.

The `tests/ast_boundary.rs` guard enforces this boundary. If it fails, fix the
module ownership problem rather than relaxing the guard: parser vocabulary
belongs in `lowering.rs`, and reusable AST algorithms belong in the lowered
domain.

AST feature vectors use an exact count substrate. `kind_counts` records exact
`(KindId, Depth) -> u32` counts, `kind_histogram` derives dyadic fixed-point
weights from those counts, `production_multiset` records deterministic
parent-child and parent-child-grandchild production counts, and
`canonical_hash` emits an `AstHash` seeded with `PARSER_SCHEMA_VERSION`.
Changing the parser pin, normalization rules, hash algorithm, or schema string
must produce a reviewable snapshot change.

Parser-backed lowering enforces a 10,000-node budget over every emitted
`NormalizedNode`, including non-trivia token leaves, and a depth limit of 256.
Those bounds keep parser-produced per-kind counts within `u32` and depths within
`u16`, so the production saturating operations cannot saturate for lowered
parser trees. Public callers can construct larger `NormalizedTree` values
directly; the Verus sidecar's mathematical-`nat` accumulator proof does not
establish saturation behaviour for those arbitrary trees.

#### Run 1 structure

`crates/whitaker_clones_core/src/run1/` holds the AST pass, split so each file
has one job:

- `cosine.rs` owns the exact kernel (`CosineScore`), the `accept_parts` and
  `micros_parts` functions that mirror the Verus model, and the public
  `CosineMicros` newtype. The kernel is generic over any sorted sparse
  `(key, u128)` vector, so a change of feature vector does not touch the proofs.
- `config.rs` owns `AstPassConfig` and `RefinementInput`.
- `classify.rs` owns the threshold vocabulary and validation; `tables.rs` owns
  the verdict and token-rule enums, both decision tables and the lowering
  dispositions. Keep the tables exhaustive: a new variant must break the
  compile rather than fall through a wildcard.
- `refine.rs` groups accepted pairs and candidates by physical location,
  memoizes lowering by physical location, applies the tables and returns a
  `Refinement`.
- `refinement.rs` owns `Refinement` — the results, one `PairClassification` per
  physical pair and the lowered-fragment count — and
  `record_refinement_metrics`, the only call that reports those counts. The
  pass records none of the Run 1 counters itself, so a caller that wants them
  asks for them. It does still reach lowering telemetry indirectly:
  `refine_candidate_pairs` lowers through `lower_span`, which records its own
  `lower_span` metrics on every call. That ownership is deliberate — Run 1 must
  never emit lowering metrics itself. `refine_with_lowering` is **public** and
  re-exported from `run1`: it is the injection seam, so a caller can supply any
  `Fn(&str, ByteSpan) -> AstResult<NormalizedTree>` and must accept that
  contract. `refine_candidate_pairs` is the convenience form that supplies
  `lower_span`.
- `refine_labels.rs` holds the pure helpers the pass applies to its grouped
  state: the physical-location index, the per-pair result builder and the two
  metric labels. Split out so `refine.rs` keeps only the pass.
- `physical.rs` owns `PhysicalPair`, the profile-independent
  `(location, location)` key that makes one code region count once however many
  normalization profiles propose it.
- `evidence.rs` lowers one fragment, summarizes the tree into `FragmentFacts`
  and scores a pair. It records no metrics: the pass counts its own lowerings
  and reports them through `record_refinement_metrics`.
- `outcome.rs` owns `RefinedPair`, `AstEvidence` and `PairClassification`. It
  carries no SARIF vocabulary; `emit.rs` maps an outcome to `BaselineState` and
  `RefinementKind` through its own `baseline_state` and `refinement_kind`.
- `error.rs` owns `Run1Error` and its `Run0Error` conversions.
- `emit.rs` turns `RefinedPair` values into SARIF results.
- `metrics.rs` owns the two run-1 metric names and their bounded labels.
- `kani.rs` holds the `#[cfg(test)]` bounded checks that run under Kani.
- `calibration_tests.rs` is the K1 gate and the measurement record for the
  feature choice.

`crates/whitaker_clones_core/src/pair_result/` holds the SARIF helpers both
emitters share: fragment resolution, the fragment and digest fingerprints,
region mapping and the canonical result ordering. `region_for_range` emits
SARIF's exclusive `endColumn` — one greater than the column of the region's
last character — and measures a trailing line break at its own position so
`endLine` stays on the line that contains it. It is owned by the emitters. Its
only permitted callers are `run0` and `run1`, and it composes `whitaker_sarif`
builders without adding policy: rule choice, scoring and classification stay in
the calling run. A new caller needs the module's scope and re-use policy
extended here first.

Run 1 also owns the SARIF vocabulary that only it needs, all exported from
`whitaker_sarif`: the `BaselineState` enum (`new`, `updated`, `unchanged`), the
`RefinementKind` enum that records whether a result was carried, reclassified
or added, the `AST_PASS_TOOL_NAME` and `TOKEN_PASS_TOOL_NAME` producer names,
and the `AST_HASH_KEY`, `TOKEN_HASH_KEY` and `WHITAKER_FRAGMENT_KEY`
`partialFingerprints` keys. `NormalizedTree::new` takes the parsed span and the
covering span and exposes `covering_span()`, which is what the refinement
pass's expansion guard compares against; `TokenFragment::new` takes a
`FragmentLocation` rather than a separate URI and span.

#### Run 1 operational metrics

`run1::metrics` owns two counters, both with bounded labels:
`whitaker_clones.ast.feature_vector.total` increments once per physical
fragment whose tree was built, and `whitaker_clones.run1.pair.total` counts
each pair outcome under
`classification ∈ {carried, reclassified, added, rejected, inconclusive}`.
`lower_span` remains the sole emitter of lowering metrics, so run 1 must never
emit them again.

#### AST operational metrics

The parser-agnostic `ast::metrics` module owns metric names and the bounded
`AstError` outcome mapping. The public `lower_span` boundary emits one latency
sample and one categorized outcome per call, plus a separate parser-recovery
counter when recovery occurred. Metric labels must not include nodes, spans,
paths, offsets, or source text. This telemetry is an intentional side effect of
the public lowering boundary; the private lowering helper retains the
transformation and parser work.

Describe metrics through the active recorder when recording them. A process-wide
`Once` can send descriptions to a no-op or test-local recorder and leave a
later production recorder without metadata. The library emits metrics but never
installs a recorder; applications should initialize their recorder before
calling `lower_span`. Feature-vector emission metrics belong to the 7.3.2
scoring and SARIF Run 1 consumer, and count vectors only when that consumer
uses them.

`ra_ap_syntax` is exact-pinned in `Cargo.toml` because its parser vocabulary
and MSRV move with `0.0.x` snapshots. The dependency is behind the default
`parser` feature of `whitaker_clones_core`: normal builds compile the real
adapter, while Kani runs pass `--no-default-features` and compile the
parser-free adapter stub. Keep that split unless Kani's pinned toolchain can
compile the parser snapshot directly.

`crates/whitaker_clones_core/build_support.rs` owns pure build-time parser
dependency parsing. Only that crate's `build.rs` and its integration
verification test may import it; runtime code must not use it.

### Make targets

Use the Makefile targets for normal proof runs:

```sh
make verus                 # Run all Verus proof files
make verus-clone-detector  # Run clone-detector Verus proofs only
make verus-node-origin     # Run the node-origin provenance proof only
make verus-brain-type      # Run the brain_type gate proof only
make verus-brain-trait     # Run the brain_trait gate proof only
make verus-string-literals # Run the string-literal Verus proof only
make verus-paragraph       # Run the paragraph I/O Verus proof only
make verus-async-trait     # Run the async-trait proofs and the kernel mirror
make kani                  # Run all Kani harness groups
make kani-clone-detector   # Run clone-detector Kani harnesses only
make kani-string-literals  # Run string-literal Kani harnesses only
```

`make verus-async-trait` runs the mirror tripwire before the three async-trait
proof files. The tripwire records its digest in
`verus/async_trait_family_closure.rs` on the `// production-kernel-sha256:`
line and hashes the kernel text between the `// verus-mirror: begin` and
`// verus-mirror: end` markers in `common/src/async_trait_hygiene/closure.rs`.
After changing that kernel, re-read the model, update the recorded digest with
the value the script prints, and commit both together; changing only one side
fails the check, and a PR that runs `make verus` alone does not run the
tripwire, which is why `ci.yml` calls it directly.

`make verus` and `make kani` each cover both proof groups; the narrower targets
exist so a change to one sidecar can be proved without paying for the other.
`make verus-node-origin` wraps the explicit-file invocation
`./scripts/run-verus.sh verus/node_origin.rs`; it is also part of the `all`
group, so `make verus` covers it. `make verus-brain-type` likewise wraps the
`brain-type` group, which reads `verus/brain_type_gate/mod.rs`, and is also
part of `all`. `make verus-brain-type` additionally pins the proof's obligation
count: `VERUS_EXPECTED_VERIFIED=$(BRAIN_TYPE_VERIFIED_COUNT)` makes
`scripts/run-verus.sh` fail unless the isolated run reports
`verification results:: 27 verified, 0 errors`. `make verus` repeats that
isolated invocation because its combined run cannot attribute a summary to a
particular proof file, so a deleted lemma is caught by the aggregate target
too. Both narrow targets delegate to the same group argument in their script:
`./scripts/run-verus.sh string-literals` reads
`verus/string_continuation_rewrite.rs`, and
`./scripts/run-kani.sh string-literals` runs the bounded continuation-scanner
harness. `make verus-brain-trait` wraps the `brain-trait` group, which reads
`verus/brain_trait_gate/mod.rs` and is part of `all`. It pins the proof's
obligation count with `VERUS_EXPECTED_VERIFIED=$(BRAIN_TRAIT_VERIFIED_COUNT)`
and passes `--no-cheating`, so the isolated run must report
`verification results:: 14 verified, 0 errors`; `make verus` repeats that
invocation. `make proof`-style aggregate targets do not exist; run `make kani`
and `make verus` as separate targets, in the order
`.github/workflows/proofs.yml` uses.

The Makefile prepends `~/.cargo/bin` and `~/.bun/bin` to `PATH` for all
make-target invocations
(`PATH := $(HOME)/.cargo/bin:$(HOME)/.bun/bin:$(PATH)`). This ensures that
`cargo`, `kani`, and Bun-based tooling installed in those locations are
resolved ahead of any system-level copies, without requiring developers to
modify their shell environment permanently.

`CARGO` and `MDLINT` are resolved at make-invocation time using `$(or ...)`
shell probes rather than fixed command names. `CARGO` is resolved at
make-invocation time: `command -v cargo` is tried first (it returns a
POSIX-safe path on all platforms, including Windows/Git Bash), falling back to
`~/.cargo/bin/cargo` when that file is executable. This ordering avoids Windows
drive-letter paths that confuse the shell that runs make recipes. `MDLINT`
prefers the `markdownlint-cli2` binary found on `PATH` (typically a global npm
or Bun install), falling back to `~/.bun/bin/markdownlint-cli2`. Both variables
honour an existing environment value if set before invoking make, allowing
per-developer overrides without modifying the Makefile.

Make selects the shell for recipes itself, and the Makefile declares it
(`SHELL := bash`). The `shell: bash` default in a workflow's `defaults.run`
governs the workflow's own `run` steps and does not reach make recipes; Make
would otherwise use `/bin/sh`, which is `dash` on the CI runner and rejects the
`set -o pipefail` that validation targets such as `skill-frontmatter-lint`
require.

Make ends a recipe at the first line that does not begin with a tab. A command
line that loses its tab becomes a variable assignment instead: the recipe ends
early, that step runs nothing, and the target still exits 0. The test lane is
exposed to this because `make test` delegates `test-root-lib` and
`workflow-test` to their own targets.
`tests/workflow_contracts/make_recipe_contract_test.py` dry-runs each of them
with `make -n` and requires the pass's own command to appear, so a stripped tab
fails a contract instead of silently skipping a suite. `make -n test` itself is
not used: it evaluates the recipe's `$(shell)` expansions and is too slow for a
contract.

`make verus` runs every proof group: the three decomposition-advice proofs (the
cosine threshold, the positional vector algebra, and the sparse-map refinement
bridge), the four clone-detector sidecars (`LshConfig::new`,
`CandidatePair::new`, AST feature-count accumulation, and the Type-3 cosine
refinement in `verus/clone_detector_type3_cosine.rs`), the CLI dispatch and
`whitaker check` argument proofs, the node-origin provenance proof, the
string-literal proof, the paragraph I/O algebra, and the three async-trait
proofs (`verus/async_trait_family_closure.rs`,
`verus/async_trait_family_closure_witness.rs`, and
`verus/async_trait_family_restrict.rs`). `make verus-paragraph` runs
`verus/paragraph_io_summary.rs`, which declares the `paragraph_io_model`,
`paragraph_io_compose`, `paragraph_io_fold`, `paragraph_io_scoping`, and
`paragraph_io_witnesses` modules; Verus verifies the whole module crate from
that root file. `make verus-async-trait` runs those three proofs plus the
kernel mirror tripwire, which `make verus` does not run; the list matches the
`all` group in `scripts/run-verus.sh` and the Makefile targets. `make kani`
runs the provable decomposition harness and the clone-detector and
string-literal harness groups in one pass. Three label-propagation harnesses
are excluded from that default because they cannot reach a verdict: CBMC spends
the entire budget in the propagation loop's `Vec` and iterator model without
discharging the assertions. They remain runnable by name, and the design
document and roadmap item 6.4.6 record the open modelling work.

### Spelling gate

Run `make spelling` to enforce en-GB-oxendict spelling in tracked text. The
pinned `typos-config-builder gate` command regenerates `typos.toml`, runs the
Typos binary it pins over the whole tracked tree, and enforces the shared
phrase corrections Typos cannot express. `make markdownlint` runs the same gate.

`TYPOS_CONFIG_BUILDER_VERSION` in the `Makefile` pins the
`typos-config-builder` release the gate runs (currently `v0.1.3`). Raise it
together with the regenerated `typos.toml`, never on its own.

`typos.toml` is regenerated on every run from the live shared dictionary and
the narrow `typos.local.toml` overlay. Add narrow repository-specific
terminology to the overlay; because the dictionary is live, `typos.toml` must
never be drift checked in continuous integration. The gate refreshes the
untracked local cache only when the authoritative dictionary is newer, so an
already populated cache remains usable offline.

The overlay excludes every non-English catalogue directory under
`common/locales/` by name, because the en-GB dictionary reads words such as
Czech `modul` or German `Zweig` as English misspellings. `en-GB` and `en-US`
stay checked. A new locale needs its directory added to that `[files] exclude`
list; the catalogue parity tests, not the spelling gate, check the structure of
every catalogue.

Do not edit `typos.toml` directly. Preserve public and serialized SARIF terms,
localization compatibility identifiers, compiler fixtures, workflow keys, and
formal diagnostic text through narrow local policy. The exact phrase gate
rejects the hyphenated variant in favour of `handwritten`, including in hidden
tracked source.

`make nixie` validates the repository's Mermaid diagrams. Continuous
Integration installs Nixie 1.1.0 and its Merman 0.7.0 dependency on the Linux
documentation leg through the SHA-pinned shared `install-nixie` action. When
`XDG_RUNTIME_DIR` exists and is writable, the target uses it for Nixie's
temporary working files; otherwise it falls back to the system temporary
directory. This keeps those files off the shared `/tmp` volume while nested
Cargo fixture builds may also be using it.

### Verus scope and trust boundary

The clone-detector Verus files are intentionally implementation-shaped models
or algebraic sidecars, not direct proofs of the compiled Rust bodies in
`crates/whitaker_clones_core`.

This distinction matters. In the current sidecar setup, Verus can describe the
contract of an external Rust function with mechanisms such as
`assume_specification`, `external_fn_specification`, or `external_body`, but
those routes add trusted assumptions rather than proving the production
implementation itself. The repository therefore keeps the Verus proof honest:
it mirrors the real branch order and `checked_mul` overflow behaviour, while
Kani calls the actual constructor and checks its runtime behaviour directly.

The async-trait family proofs follow the same discipline. The closure kernel in
`common/src/async_trait_hygiene/closure.rs` is modelled by
`verus/async_trait_family_closure.rs`, which proves that the worklist returns
the least closed superset of the dyn-used traits for every finite graph, and by
`verus/async_trait_family_closure_witness.rs`, which supplies the concrete
witness and refutes two seeded faults. `verus/async_trait_family_restrict.rs`
proves that keeping only local nodes loses nothing for local nodes, and its
counterexample shows the no-foreign-to-local-edge premise is necessary. Because
the workspace denies `indexing_slicing`, the kernel reads through `.get()` and
can never be textually identical to the model, so
`scripts/check-verus-async-trait-mirror.sh` fingerprints the kernel between its
`verus-mirror` markers and fails when it changes without the recorded digest
being revisited. An exhaustive small-scope test and a property test compare the
real kernel with an independent fixpoint oracle.

For the current clone-detector constructors, the split is:

- Verus proves the `LshConfig::new` constructor model rejects zero bands,
  rejects zero rows, accepts only exact products of `MINHASH_SIZE`, and rejects
  overflowing products via the same `checked_mul` semantics as the runtime code.
- Verus proves the `CandidatePair::new` constructor model suppresses equal
  inputs, preserves already ordered distinct inputs, and swaps reversed
  distinct inputs into canonical order. The sidecar now formulates that proof
  over a trusted `FragmentId` bridge lemma: `FragmentId::partial_cmp` is
  modelled as a strict total order via a ghost `nat` ranking, rather than being
  left as an implicit assumption.
- Kani executes the real constructor with one concrete acceptance harness, one
  bounded symbolic harness over `[0, 128]²`, and one overflow harness that
  forces the `checked_mul(None)` branch.
- Verus proves the Type-3 cosine model in
  `verus/clone_detector_type3_cosine.rs`: cross-multiplication equivalence
  (P1), the six-decimal rescale (P2), the square-root brackets (P3), forward
  printed-score honesty (P4), Cauchy–Schwarz (P5) and the one-million bound
  (P6). The file uses no trust shortcut. `#[verifier::nonlinear]` on the lemmas
  that need integer multiplication is a solver annotation, not an assumption.
  The runtime ties itself to the model by mirroring the spec functions
  expression for expression, asserting the same witnesses row for row, and
  re-checking the brackets at runtime.
- The loop-free threshold-order comparison is **not** bounded-model-checked.
  Kani 0.67's CBMC cannot discharge symbolic 128-bit products at any domain
  size: a probe of two 8-bit symbolic operands multiplied as `u128` also missed
  a 600 s budget at under 400 MiB, so the cost is the multiplier's bit-blast,
  not the value space. `run1/kani.rs` instead states the widening bound as a
  compile-time assertion (`WIDENING_IS_LOSSLESS`), which is the whole
  justification for widening two `usize` operands to `u128`, and carries eight
  concrete `rstest` rows over the contract at its boundaries. `BigUint`-oracle
  property tests in `run1::classify` cover the comparison itself, and the Verus
  proofs cover the arithmetic. No harness covers it, and a normal group run
  says nothing about it; `scripts/run-kani.sh` explains the omission only when
  a harness matching `verify_threshold_order*` is requested by name.
- Kani checks the empty-input error through `MinHasher::sketch`, the lane
  minimum for fixed mixed hashes through `minimum_mixed_hash`, and sorting and
  deduplication of fixed fingerprints through `unique_hashes`. These bounded
  proofs do not establish non-empty full-signature determinism or general
  duplicate-hash insensitivity; ordinary tests retain those broader runtime
  obligations.
- Kani checks no self-pairs, canonical pair ordering, bounded shared-band
  scenarios, and insertion-order independence through a proof-specific model. In
  `#[cfg(kani)]` builds, `insert` records up to four fragments with at most
  two compact band keys. `candidate_pair_summary_for_kani` checks each recorded
  pair for any shared band, then uses `CandidatePair::new` and a fixed-array
  pair summary. It does not run production `candidate_pairs` or
  `add_bucket_pairs`, so the production B-tree bucket emissions and final
  cross-band deduplication remain covered by runtime tests and BDD scenarios.
- Kani verifies AST span-cover selection and bounded AST feature invariants
  over synthetic `NormalizedTree` values. The missing-cover harness checks that
  empty and concrete non-covering candidate lists return `None`; it does not
  execute parser-root fallback. The parser adapter's pruned tree walk and the
  parser-independent `select_smallest_covering` helper share the same covering
  and minimal-width decision predicate, which Kani checks without compiling or
  modelling `ra_ap_syntax`. Compact bounded tree fixtures keep feature proofs
  independent of parser internals. The full-range `u16` `KindId` round trip has
  its own harness. The depth-only harness uses fixed kinds and checks the
  shared preorder depth visitor with a four-slot array tally, so it proves the
  five-node depth counts without entering production `BTreeMap` internals. Its
  unwind bound of six covers five node visits and the loop's final termination
  check; the child loop has at most two children plus exhaustion. Unwinding
  assertions remain enabled. A separate scalar harness checks `KindId` equality
  and ordering against raw `u16` comparisons for each pair among the root, two
  child labels, and query label. Four values from two symbolic bits represent
  every equality partition and relative ordering those four roles can have. It
  has no loops to unwind and does not model map operations. Unit tests and
  proptest cover the production traversal and `BTreeMap` count accumulator. A
  generated-source property also varies identifier and integer-literal payloads
  while checking normalized AST-hash equality.
- Verus proves the AST feature-count accumulator algebra for supplied
  `(kind, depth)` contributions. `lemma_fold_count_is_permutation_invariant`
  establishes that equal contribution multisets yield equal exact counts for
  every queried bucket. It does not prove that production traversal emits those
  multisets; Rust unit tests and `proptest` exercise that traversal
  correspondence.
- Ordinary unit tests and `rstest-bdd` scenarios pin the concrete lexical
  `FragmentId` ordering contract that the `CandidatePair` proof's bridge still
  trusts rather than proving from `String` internals, and they pin the AST
  adapter's parser-facing behaviour.

### Decomposition vector-algebra refinement

`verus/decomposition_vector_algebra.rs` proves dot-product commutativity,
squared-norm non-negativity, and the zero-dot-product condition over positional
`Seq<nat>` values. The runtime in `common/src/decomposition_advice/vector.rs`
holds sparse `BTreeMap<String, u64>` values and sums only the keys both maps
contain, so those theorems describe the implementation only once the two
representations are connected.

`verus/decomposition_vector_algebra_refinement.rs` supplies that connection. It
includes the positional file as a module, so the refinement theorem speaks
about the same `dot_product` and `norm_squared` definitions rather than
drifting copies. The abstraction function `to_seq` lifts a map into a sequence
aligned with a feature universe, and `sum_matching_keys` specifies the runtime
key-intersection loop over that universe. The universe is a proof-model choice:
the shipped `dot_product` builds none and iterates the smaller map, so the
universe is the list of keys the model chooses to visit.
`lemma_dot_product_refinement` proves that the positional dot product of two
lifted maps equals `sum_matching_keys` whenever the universe is duplicate-free
and contains every key of both maps, and `lemma_norm_squared_refinement`
derives the corresponding statement for the squared norm. Coverage stops a term
being lost and duplicate-freedom stops it being counted twice; order is
irrelevant, so a canonical sorted universe works but is not required. The
unconditional `lemma_dot_product_refinement_core` carries the induction,
because a coverage precondition is not preserved by taking tails of the
universe; the preconditioned lemma is the statement clients apply.

The proof models features as `nat` keys and assumes, but does not prove, a
bijection from the runtime feature strings. It does not model `BTreeMap`
iteration order, `u64` overflow, or the feature encoder; the unit, BDD, and
Kani suites keep those runtime obligations.

### Node-origin provenance facility

Lints that charge complexity must distinguish authored code from code a macro
or compiler pass produced. That policy lives in `whitaker_common::node_origin`;
the rustc adapter that reads a `Span`'s syntax context lives in
`crates/whitaker_lint_core/src/hir/node_origin/mod.rs` and is compiled only
behind the `dylint-driver` feature. The decision and its evidence are recorded
in [ADR 0013](adrs/adr-0013-node-origin-provenance-classifier.md).

The contract is:

- `ExpansionMark` is `Desugaring`, `Macro`, or `AstPass`.
- `classify` reads marks outermost first. A desugaring is transparent; the
  first macro or AST-pass mark returns `Generated`; an exhausted sequence,
  including the empty one, returns `Authored`.
- `MarkCursor` pops outermost marks with `SyntaxContext::remove_mark` and maps
  `ExpnKind` exhaustively. `Root` yields no mark; the cursor stops first.

Reuse rules:

- `whitaker_common::node_origin` is the only policy. Do not re-derive origin
  with `Span::from_expansion`, `Span::source_callsite`, span chains, or
  `recover_user_editable_hir_span`.
- The policy stays free of rustc types and I/O. Only the adapter names
  `SyntaxContext`, `ExpnId`, or `ExpnKind`.
- A consumer receives an origin and nothing else. Generated nodes do not update
  return-adjacency state, and a match guard's origin is independent of its
  enclosing match. A guard's charge is not an expression, so it must not update
  return adjacency either; it is charged while the enclosing `match` is
  visited, exactly as pinned Clippy counts it.
- Origin alone does not decide how far a consumer descends. Because a
  desugaring is transparent, a consumer that walks every expression is charged
  for lowering scaffolding nobody wrote. A consumer may therefore claim a
  recognized lowering — `match`, `for`, or `?` — descend only into the parts
  the author wrote, and record its own charge for the construct. The
  `bumpy_road_function` consumer does exactly that; see
  [the `bumpy_road_function` consumer](#the-bumpy_road_function-consumer) for
  which shapes it claims and what it does when it does not recognize one.
- Adding a mark kind requires changing `ExpansionMark` and the adapter's
  `ExpnKind` match together; the exhaustive match makes omission a compile
  error.

The first consumer is `crates/macro_aware_cognitive_complexity`. Its driver
asks the adapter for one origin per visited expression and keeps no provenance
logic of its own; the scoring arithmetic lives in that crate's compiler-free
`policy` module, where `rstest`, `proptest` and an independent oracle exercise
it. Two boundaries are deliberate and must not be widened by a later change
without a design decision:

- The shared policy has three mark kinds, `Desugaring`, `Macro` and `AstPass`.
  There is no separate generating-desugaring kind, so every desugaring is
  transparent.
- A generated function or closure is skipped as a scoring unit, but the
  enclosing body's walker enters a macro-generated closure and every `async`
  block, so their authored contents are charged to the enclosing function (RFC
  0010 section 7.5). An authored closure stays its own unit and is not entered.
  An authored `async` block is entered too: `#[async_trait]` builds its block
  from the method body's own span, so provenance cannot tell it from one the
  author wrote. The `generated_closures` and `generated_closure` fixtures pin
  the behaviour. The `Result` return credit follows the body that owns each
  `return`: the selected body for its own, and the innermost entered block for
  one inside a closure or `async` block, because `#[async_trait]` leaves the
  root a boxed future. The two kinds are `Observed::Return` and
  `Observed::BlockReturn`, and the kernel credits them separately.
- The walker charges an authored node once per source position and charge
  category. A macro that duplicates its argument, as `tracing` does with its
  `log` feature, puts the same authored node in the expansion twice; the first
  visit charges. A later copy is skipped with its descendants, so it leaves the
  event stream as if it had never been expanded, and the adjacency of the
  `return`s around it is as in the macro-free form. `policy::ChargeLedger`
  holds the decision as a pure function of charge class, provenance and byte
  offsets, which the property tests exercise without the compiler. A `return`
  is one class whether the walk sees it in the body or in a transparent block,
  because copies of one `return` can sit on both sides of a generated closure. A
  `return` in a transparent block also reads its operand's type, since a block
  that ends in a diverging expression has type `!` and would otherwise lose the
  `Result` credit. The key leaves out the syntax context because each copy of a
  `for`, `?` or `.await` is lowered under its own context. The
  `duplicated_arguments` fixture pins the behaviour.

Configuration reaches the lint only through the `ConfigReader` seam in
`src/driver/config.rs`, the shape `no_std_fs_operations` established:
`dylint_linting::config` backs it in production and a mock reader replaces it
in unit tests, so the fallback taken for an absent or unparsable `dylint.toml`
is exercised without an ambient configuration file. The fallback warns rather
than logging at debug level. A mistyped key otherwise substitutes the default
limit without telling the operator who mistyped it, and the warning is also
what the unit test asserts.

The proof boundary is narrow and must be described accurately.
`verus/node_origin.rs` proves the mark-sequence policy: `scan`'s early exit
agrees with an existential specification, both classes have non-empty
witnesses, concatenation is generated when either part is, and inserting a
desugaring leaves the origin unchanged. It does not prove rustc hygiene
extraction, `MarkCursor`'s iterator plumbing, HIR visitor order, or body
boundaries. The adapter's synthetic tests and the real-lowering fixtures cover
those, and the correspondence between production transitions and model
transitions is tabulated in ADR 0013. `make verus-node-origin` runs the proof.
Injected wrong rules were required to fail: making `Macro` transparent failed 8
policy tests and 2 proof assertions, and stopping at an outermost desugaring
failed 7 policy tests and the `scan` postcondition.

#### The `bumpy_road_function` consumer

`bumpy_road_function` is a further consumer. Its `SegmentBuilder` asks the
shared classifier through `is_generated` and keeps no provenance logic of its
own. Because a desugaring is transparent, the lowered `for`-loop and `?`
scaffolding is classified as authored, and the ordinary walk would charge it as
branching the author never wrote.

`visit_for_loop` walks the iterator expression and charges one nesting level
over the authored body, matching the one nesting level `handle_while_loop`
charges over a `while` loop's body. `extract_for_loop_body` selects the
authored arm of the lowered `Iterator::next` match by shape rather than by
position: it is the arm that does not `break`.

`visit_try` walks the `?` operand, the scrutinee of `Try::branch`, then charges
the `?` token as the authored early-return `if` it abbreviates: one predicate
branch and one depth (1.5 at the defaults), and nothing for the lowered `match`
arms or the generated `return`
([ADR 0016](adrs/adr-0016-question-mark-is-a-branch.md)). Changing that charge
needs a superseding ADR approved by the maintainer.

Both helpers return `false` when they do not own the shape in front of them, so
the caller falls back to the ordinary match walk rather than dropping authored
structure. Declining records no segment of its own. What the fallback then
charges depends on which helper declined.

An authored `match` is not a lowering, so `visit_try` declines it every time
and the ordinary walk is the correct one. A `for` lowering that
`extract_for_loop_body` cannot read is the other case, and there the arms the
author never wrote are charged one nesting level and one control-flow weight
apiece. That is the inflated pre-provenance score the recognizer exists to
remove, so an unrecognized lowering is over-charged rather than under-counted.
Declining is still the right default, because the alternative — claiming the
shape and recording nothing — would lose the loop body's authored structure
outright. The recognizer may therefore over-charge an unrecognized lowering; it
must never miss authored structure.

That branch is nearly unreachable, but not quite. `visit_for_loop` is called
only when `MatchSource::ForLoopDesugar` is stamped on the match, and an ordinary
`for` loop — including one written with an empty body — always emits the
`Iterator::next` match into the loop block's statement list, which is exactly
what `extract_for_loop_body` reads. Ordinary `for` loops are therefore claimed.

The exception is experimental `for await`. Its lowering wraps the inner match
in an outer `ForLoopDesugar` match whose arm body is a `match` rather than the
`loop`, so `extract_for_loop_body` returns `None` at its `LoopSource::ForLoop`
check and the ordinary arm walk scores the scaffolding. Nothing pins that from
a fixture: `for await` requires `async` blocks, so the fixture harness, which
compiles at edition 2015, rejects it before the lint runs. The `None` paths
therefore stand as a guard for that shape and for any future lowering, with no
fixture able to reach them.

`pass_loop_fallback_shapes` records the shape of both outcomes. Its `for` loops
are claimed and silent. Its `while let` body is also claimed: rustc lowers
`while` and `while let` through the same `lower_expr_while_in_loop_scope` and
stamps both `LoopSource::While`, so `handle_while_loop` owns it and
`extract_while_components` reads the `if` the condition becomes. Only the plain
`loop` is declined — its source is `LoopSource::Loop` — and scored by the
ordinary block walk. All are flat, so all are silent.

The paragraph I/O sidecar (`verus/paragraph_io_summary.rs` and its modules) is
a model of the compiler-free algebra in `common/src/paragraph/summary.rs`, not
of the HIR adapter. It proves identity, associativity, fold agreement with the
declarative specification, the backward construction, the slicer update rule,
and preservation of well-formedness for unbounded statement sequences, plus
non-vacuity witnesses and counterexamples. It does not prove that the adapter
computes those facts from rustc's HIR; the reviewed statement snapshot and the
Rust unit tests cover that correspondence.

### Tooling scripts

Kani and Verus are installed by the shared `rust-prover-tools` package, pinned
in `tools/rust-prover-tools/REF`, with the releases pinned in
`tools/kani/VERSION` and `tools/verus/VERSION` (the Verus archive digest is in
`tools/verus/SHA256SUMS`). Run `make install-kani` and `make install-verus`
locally (Linux and macOS; Kani builds from source off Linux x86_64); CI
installs through the shared `install-prover-tools` action. The proof targets
are thin wrappers over repository scripts, which install nothing:

- `scripts/run-verus.sh` selects proof groups and runs them through
  `prover-tools verus run`, including `verus/clone_detector_ast_features.rs` and
  `verus/clone_detector_type3_cosine.rs` for the clone-detector group and
  `verus/string_continuation_rewrite.rs` for the `string-literals` group. The
  Type-3 file proves the cosine's cross-multiplication acceptance rule, its
  floor bracket and the printed-score equivalence. It forwards extra arguments
  to Verus.
- `scripts/run-kani.sh` sets the Kani-specific environment, runs the
  decomposition/common harnesses through the existing workflow, and runs the
  clone-detector harnesses one harness per `cargo-kani` invocation so each
  proof appears explicitly in the output, including the overflow-specific
  harness for `LshConfig::new`, the bounded `MinHasher::sketch` harnesses, and
  the bounded `LshIndex` candidate-pair invariant harnesses. The
  `string-literals` group runs the bounded continuation-scanner harness
  `verify_scanner_matches_bounded_parity_reference` from
  `crates/whitaker_string_literals/src/continuation/kani.rs` at
  `--default-unwind 9`, so it stays within the limited runner's budget. Each
  group is invoked by name rather than by running every harness in the
  workspace. Clone-detector Kani invocations use `--no-default-features` so
  parser-independent proofs do not compile `ra_ap_syntax`. Every invocation
  runs through `scripts/run-kani-limited.sh`, which applies an 8 GiB
  process-tree memory cap, disables swap for that cgroup, and enforces a
  ten-minute timeout. It records peak memory and duration. A timeout, resource
  failure, or missing resource measurement is a failed or inconclusive proof,
  never a pass. The `WHITAKER_KANI_MEMORY_MAX_BYTES` and
  `WHITAKER_KANI_TIMEOUT_SECONDS` overrides can lower these limits but cannot
  raise them.

The limited runner requires Linux, a running user systemd session,
`systemd-run`, `systemctl`, GNU `timeout`, and cgroup v2 with its memory
controller enabled. It stops before starting a proof when any prerequisite is
unavailable. Kani runs through this wrapper are unsupported on macOS; use a
Linux host for Kani proofs. On systemd 258 and later, the wrapper disables
systemd's command environment expansion so the child Bash receives its script
unchanged
([`systemd-run` manual](https://man7.org/linux/man-pages/man1/systemd-run.1.html)).

The workflow contract tests keep preflight-failure inputs in the private
`_PreflightCase` rows in
[`kani_runner_contract_test.py`](../tests/workflow_contracts/kani_runner_contract_test.py).
The type is local to that module: each row pairs runner arguments, stubbed
prerequisites, environment overrides, and the expected diagnostic for one
parameterized test. Keep this case shape local unless another contract module
needs to exercise the same runner boundary.

The installer scripts are idempotent. The first proof run may take longer while
toolchains and verifier binaries are downloaded; later runs reuse the cached
installation.

### Release builds keep overflow checks on

`[profile.release]` sets `overflow-checks = true`. Lint libraries are shipped
as release builds — `installer/src/builder/mod.rs` passes `--release` — while
UI tests build in debug, where checks are already on. For byte-offset
arithmetic that difference decides whether an underflow panics or wraps
silently in the artefact users actually load. The `checked_*` calls in the
source are the primary defence; this profile setting makes the fallback fail
loudly instead of producing an off-by-a-huge-number span.

### Examples

Run the narrow clone-detector proof workflow during iteration:

```sh
make verus-clone-detector
make kani-clone-detector
```

Run a Verus group directly through the wrapper:

```sh
./scripts/run-verus.sh clone-detector
./scripts/run-verus.sh all --time
```

Run one clone-detector Kani harness while iterating:

```sh
./scripts/run-kani.sh clone-detector-harness verify_kind_counts_stop_at_max_depth
```

Run all Kani groups, a specific decomposition harness, or the clone-detector
group directly:

```sh
./scripts/run-kani.sh
./scripts/run-kani.sh decomposition verify_propagate_labels_preserves_label_indices
./scripts/run-kani.sh clone-detector
```

## Toolchain and parser maintenance runbooks

Use these runbooks when the Rust nightly or `ra_ap_syntax` parser snapshot must
move. They are intentionally procedural because both changes affect Dylint,
parser APIs, snapshots, and proof tooling.

### Toolchain policy exception

The estate's `rust-toolchain-policy` rule (RT-023, RT-024, RT-025) expects a
pinned nightly to be at most 56 days old and moved by Dependabot's
`rust-toolchain` entry. Whitaker is the recorded exception: the pinned channel,
`nightly-2026-05-28`, is coupled to the `ra_ap_syntax` parser snapshot and to
the vendored `clippy_utils`, which track `rustc_private` APIs of one specific
nightly. A bare date bump breaks both, so the pin moves only through the
runbooks below, never through an automated bump or to satisfy the freshness
window. The same coupling means no stable toolchain builds the Dylint lint
crates, so there is no stable MSRV for RT-025 to ask for of them. The exception
does not cover the three published crates, which build on stable Rust and
declare their minimum: `whitaker-common` and `whitaker-installer` 1.88, and
`whitaker` 1.91. The [fresh consumer check](#fresh-consumer-check) validates
all three, and the [installer check](#installer-compatibility) also validates
the installer with the committed lockfile.

This section names the pinned channel on purpose. The rule treats an exception
as current only while it names the channel in `rust-toolchain.toml`, so every
toolchain bump must update the channel written here as part of the runbook
(step 7 below). A stale exception stops exempting anything.

### Rust toolchain bump runbook

Before step 1, check the caller-repin precondition. An installer built before
the installer release defines its generation (installers up to 0.3.0) requests
the legacy `manifest-<target>.json` and takes its toolchain from the clone of
the default branch, so the publish that follows the move would hand every such
caller the new generation and break it (whitaker #555 did exactly that). The
move may merge only once an installer release that embeds its own toolchain is
published and every pinned caller of `install-whitaker` has repinned to it. The
rolling release keeps the previous generation, so repinned callers continue
with prebuilt libraries while the move rolls out.

1. Change `rust-toolchain.toml` to the target pinned nightly channel.
2. Install or refresh the required components:

   ```sh
   rustup component add rust-src rustfmt clippy rustc-dev llvm-tools-preview rust-analyzer
   ```

3. Rebuild the whole workspace with the newly pinned channel before making
   feature changes. Fix `clippy_utils`, lint-crate, and `rustc_private` API
   drift in the production code rather than suppressing warnings.
4. Confirm `cargo-dylint` and `dylint-link` can drive the pinned nightly. If
   no compatible Dylint release exists, stop and record the blocker. Prove it
   with a cold probe, not `--version`: an empty `DYLINT_DRIVER_PATH`, the real
   lint libraries, a deliberate violation that must emit its named diagnostic,
   and public Clippy denied, repeated warm and with `RUSTC_WRAPPER` set.
5. Re-pin the Clippy snapshot in `installer/clippy-snapshot.toml`:
   - set `toolchain` to the new channel and, when Clippy has moved on, `commit`
     to a newer `main` commit;
   - choose a nightly that Clippy itself pinned (`rust-toolchain.toml` on
     Clippy `main` names it), because verification requires the selected
     revision to name exactly the pinned channel;
   - set `selected_revision` to the first commit on `main`'s first-parent
     history that introduced that channel, and `dylint_version` to the pinned
     Dylint release;
   - run `make clippy-snapshot-bundle`, which installs the bundle through the
     consumer's verifier and fails if the recorded selection is wrong, then
     run the ignored companion test against the result with
     `WHITAKER_CLIPPY_SNAPSHOT_REPO=<generation> cargo nextest run -p
     whitaker-installer --lib --run-ignored ignored-only -E
     'test(the_published_snapshot_selects_the_recorded_revision)'`, which
     checks Dylint's own walk as well as Whitaker's;
   - run `make dylint-smoke` against the new generation.

   The rolling release publishes the new bundle on the next push to `main`.
   Older snapshot assets stay published for installers that pin them.
6. Run the UI tests and re-baseline `.stderr` fixtures only after reviewing the
   diagnostic drift. Treat changed spans, wording, and suggestions as evidence
   to review, not as an automatic blessing.
7. Update load-bearing toolchain references, including installer package
   scripts, release workflow strings, ADR-001 notes, and any design or roadmap
   text that names the old channel, and the channel named in the "Toolchain
   policy exception" section above.
8. Run the normal gates in order: `make check-fmt`, `make lint`, `make test`,
   and `make markdownlint`. Run relevant proof targets if the bump touches
   clone-detector or decomposition proof surfaces.
9. Keep the Makefile's `CARGO_LOCKED=--locked` default. Use the explicit
   `CARGO_LOCKED=` opt-out only for a deliberate lockfile update. Nested test
   Cargo calls remain offline after preparation; directly owned calls use
   `--frozen`, while generated trybuild manifests may write local lockfiles.
10. Re-run the `string_continuation_style` source probe, described in
    [Early-pass maintenance](#early-pass-maintenance), and re-record the
    transcript. The items it pins are listed there; the failure that matters
    most is a semantic change in `FormatArgs::is_source_literal`, which
    converts firing cases into silence without failing any test.

### Clippy nightly-gap monitor

Whitaker's lints build against Clippy's internals through Dylint, so the pinned
nightly can move only to one Clippy's `main` supports. Nothing in the build
notices when the distance grows: a pinned nightly stays green for as long as
the APIs it uses do, and each month of drift is absorbed in one large upgrade.
`.github/workflows/clippy-nightly-gap.yml` measures the distance.

The workflow runs weekly and on `workflow_dispatch`, on a GitHub-hosted runner
with no Rust toolchain and no build. It fetches Clippy's `rust-toolchain.toml`
from `main` with one bounded raw request, reads Whitaker's pin from the local
checkout, and compares the two dates. It warns from `WARNING_THRESHOLD_DAYS`
(45) and fails above `FAILURE_THRESHOLD_DAYS` (60); a failing gap carries both
annotations, because the warning marks 45 days or more. Both thresholds are
named constants in `scripts/check_clippy_nightly_gap.py`; the request timeout
and response byte limit live in its `clippy_nightly_gap_fetch.py` transport
module. Neither channel is restated in either file, so a pin change is read
from the two files rather than from the check.

The monitor stays out of the pull-request lane. The gap is already wider than
the failure threshold, so a PR-blocking check would redden every pull request
until the coordinated move lands, and the external fetch would add a network
dependency to unrelated work. A scheduled failure is visible without blocking
anything else.

Run the check, or its offline test suite, from the repository root:

```sh
scripts/check_clippy_nightly_gap.py
make test-clippy-nightly-gap
```

The test target runs the suite against two selected Cyclopts releases, the
pinned 5.2.0 and the last 2.x patch 2.9.9, both admitted by the script's
`cyclopts>=2.9` metadata. Cyclopts 2.x returns the command's integer from
`app()` while 5.x exits with it, so the script wraps the call in `sys.exit` and
the suite exercises both behaviours.

The monitor is a lag signal only. A failure does not authorize, prepare, or
prove a safe nightly move; the
[Rust toolchain bump runbook](#rust-toolchain-bump-runbook) and the installer
rollout in [#561](https://github.com/leynos/whitaker/issues/561) still own that
move. A network failure is transient: re-run the workflow. The monitor reads
both files and edits neither, and it is separate from the offline Clippy
snapshot path in
[ADR 0009](adrs/adr-0009-verified-clippy-snapshot-for-the-dylint-driver-bootstrap.md).

### `ra_ap_syntax` re-pinning runbook

1. Choose a `ra_ap_syntax` snapshot contemporaneous with the pinned Rust
   nightly rather than backwards-bisecting to an older parser unless the plan
   explicitly requires that trade-off.
2. Exact-pin the parser dependency in the workspace `Cargo.toml` under
   `[workspace.dependencies]`. The accepted outcome is an entry such as
   `ra_ap_syntax = "=0.0.334"` with one equality comparator and a complete
   major/minor/patch version. The build guard parses the version and rejects
   partial versions, extra comparators, loose pins, and a missing workspace
   dependency. If more than three transitive crates need manual
   `cargo update --precise` pins, stop and record the mismatch.
3. Keep parser imports confined to `src/ast/lowering.rs`. If a parser API
   change tempts domain code to import `ra_ap_syntax`, update the lowered
   `NormalizedTree` boundary instead.
4. After a parser re-pin, rebuild `whitaker_clones_core` and confirm the build
   script re-derives the parser-version component of `PARSER_SCHEMA_VERSION`
   automatically; do not hand-edit that component. For a normalization change
   that alters the lowered AST shape, bump the AST schema revision (the
   `whitaker_ast=N` prefix in `hashing.rs`). Either way, a missing or non-exact
   workspace dependency pin must still fail before the hash module composes the
   value.
5. Refresh and review the AST snapshots, especially the parser schema
   snapshot and named-kind feature-vector snapshot, so syntax-kind drift is
   visible.
6. Run the parser-pin integration target
   `cargo test -p whitaker_clones_core --test build_script_integration` after
   changing the `[workspace.dependencies]` pin; it must confirm acceptance and
   the exported parser version for an exact pin, and rejection for
   loose/invalid and missing-dependency cases. Then run
   `cargo build -p whitaker_clones_core`, the AST-focused tests,
   `make check-fmt`, `make lint`, `make test`, `make verus-clone-detector`,
   `make kani-clone-detector`, and `make markdownlint`.
7. Preserve the default `parser` feature and the Kani `--no-default-features`
   proof path unless the Kani-pinned toolchain can compile the parser snapshot
   directly. Without the feature `lower_span` is a stub returning
   `ParserUnavailable`, so the four integration-test targets that lower real
   Rust — `ast_boundary`, `ast_feature_extraction_behaviour`, `run1_pipeline`
   and `run1_sarif_behaviour` — declare `required-features = ["parser"]` in the
   crate manifest and are skipped, not failed, in a `--no-default-features`
   run. The remaining targets stay auto-discovered. Run the gated ones with
   `cargo nextest run -p whitaker_clones_core --all-features --test <name>`.

## Kani bounded model checking

Whitaker uses the [Kani model checker](https://model-checking.github.io/kani/)
to verify critical algorithms with bounded symbolic verification. Kani proofs
complement traditional testing by exhaustively checking properties over all
possible inputs within configured bounds.

### Writing Kani harnesses

Kani harnesses live colocated with the code they verify, typically in a
`#[cfg(kani)]` verification submodule. For example:

```rust
#[cfg(kani)]
mod verification {
    use super::*;

    #[kani::proof]
    fn verify_property() {
        // Generate symbolic inputs
        let input: u32 = kani::any();

        // Add preconditions
        kani::assume(input > 0);
        kani::assume(input < 100);

        // Call function under test
        let result = function_to_verify(input);

        // Assert postconditions
        assert!(result.is_valid());
    }
}
```

Key principles:

- **Bounded symbolic inputs**: Use fixed-size arrays or bounded ranges to keep
  the state space tractable. Rust's standard `sort_by` and nested loops can
  cause CBMC (C Bounded Model Checker) state-space explosion at higher bounds.
- **Input contracts**: Use `kani::assume` to constrain symbolic inputs to match
  the preconditions that production code guarantees. Model the actual input
  contract, not arbitrary malformed inputs.
- **One property per harness**: Separate harnesses simplify root-cause analysis
  when a property fails. Focused harnesses are clearer than one combined check.
- **Crate visibility**: Kani harnesses can call `pub(crate)` functions directly,
  avoiding the need to widen the public API for verification purposes.

### `cfg(kani)` configuration and crate visibility

Kani harnesses are gated behind `#[cfg(kani)]`, which is only defined when Kani
compiles the crate. Under the Rust 2024 edition, any `cfg` name not registered
with the compiler triggers an `unexpected_cfgs` lint warning. To suppress this,
register `cfg(kani)` in the crate's `Cargo.toml`:

```toml
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }
```

This tells `rustc` that `kani` is an expected configuration name, so normal
`cargo check` and `cargo clippy` runs do not emit spurious warnings. The entry
lives in `common/Cargo.toml` for the decomposition harnesses and in
`crates/whitaker_clones_core/Cargo.toml` for the clone-detector harnesses.

Kani harnesses verify private helpers that are not part of the public API.
Rather than making these helpers fully public, the following items are promoted
to `pub(crate)` visibility:

- **`community` module** (`common/src/decomposition_advice/mod.rs`): Promoted
  from `mod community` to `pub(crate) mod community` so that
  `test_support::decomposition` helpers and unit tests can import
  `SimilarityEdge` and `build_adjacency`.
- **`build_adjacency` function**
  (`common/src/decomposition_advice/community.rs`): Promoted from `fn` to
  `pub(crate) fn` so that unit tests and the test-support adjacency report can
  call it directly without widening the crate's public API surface. Adjacency
  invariants are checked through generated property tests; CBMC's Vec models
  exceeded the configured process-tree memory cap.
- **`SimilarityEdge::new(left, right, weight)`**
  (`common/src/decomposition_advice/graph.rs`): A `pub(crate)` constructor in
  the private `graph` module, re-exported through `community` for
  crate-internal tests and test-support code. It creates edge values without
  exposing a public constructor on the production type. `adjacency_report` uses
  it to convert validated `EdgeInput` values before delegating to
  `build_adjacency`, which remains in `community.rs`. External callers should
  use `adjacency_report` rather than constructing `SimilarityEdge` directly.

This pattern keeps the runtime API narrow while giving verification and test
code the access it needs.

### Test-support APIs for adjacency testing

The `common::test_support::decomposition` module provides declarative helpers
for integration and behaviour-driven tests:

- **`adjacency_report(node_count, edges)`**: Validates edge input (canonical
  order, in-bounds, positive weights), builds adjacency lists via
  `build_adjacency`, and returns `Result<AdjacencyReport, AdjacencyError>`.
  Callers can `match` on the result, `.expect(...)` in tests, or propagate the
  error upward when invalid declarative input should fail the caller.
- **`AdjacencyError`**: Typed validation failure for the `Err` branch. The
  shipped variants are `NonCanonicalEdge { index, left, right }` when
  `left >= right`, `EndpointOutOfRange { index, right, node_count }` when an
  endpoint exceeds the graph size, and `ZeroWeight { index }` when a weight is
  non-positive for the production contract. Callers should inspect these
  variants when they need to assert a specific rejection path.
- **`AdjacencyReport`**: Wrapper around adjacency vectors on the `Ok` branch,
  with methods for testing properties:
  - `is_symmetric()`: Checks that all edges appear in both directions
  - `all_indices_in_bounds()`: Verifies neighbour indices are valid
  - `is_sorted()`: Confirms neighbours are sorted by index
  - `neighbours_of(node)`: Returns neighbours of a node (or `None` if
    out-of-bounds)
- **`EdgeInput`**: Declarative edge struct with `left`, `right`, `weight`
  fields, passed to `adjacency_report` and interpreted on the `Ok` branch as
  canonical-order, in-range, positive-weight edge input for behaviour-driven
  development (BDD) scenarios.

The test-support API validates input and delegates to the shipped
`build_adjacency` function, keeping raw adjacency vectors crate-internal while
providing a clean testing interface.

See
[`docs/execplans/6-4-5-use-kani-to-verify-build-adjacency-preserves-similarity-edges.md`](./execplans/6-4-5-use-kani-to-verify-build-adjacency-preserves-similarity-edges.md)
for the complete design rationale and implementation decisions.

### Test-support APIs for label-propagation testing

The `common::test_support::decomposition` module also provides a declarative
label-propagation helper for integration and behaviour-driven tests:

- **`label_propagation_report(method_names, edges, max_iterations)`**:
  Validates edge input by delegating to `validate_edges`, constructs minimal
  method vectors from `method_names`, runs deterministic label propagation for
  up to `max_iterations` passes, and returns
  `Result<LabelPropagationReport, AdjacencyError>`. The same `AdjacencyError`
  variants used by `adjacency_report` apply, because malformed declarative
  graph input is rejected before runtime propagation is called.
- **`LabelPropagationReport`**: Wrapper around the runtime propagation report
  on the `Ok` branch, with methods for testing properties:
  - `labels()`: Returns the final label vector
  - `label_of(node)`: Returns the propagated label for a node, or `None` when
    the node is out of bounds
  - `iteration_count()`: Returns the number of propagation passes performed
  - `has_active_nodes()`: Reports whether the validated input graph contains at
    least one non-isolated node
  - `all_labels_in_bounds()`: Verifies every final label is a valid node index

The test-support API validates input and delegates to the shipped label
propagation runtime, keeping raw adjacency vectors and runtime reports
crate-internal while providing a clean testing interface.

See
[`docs/execplans/6-4-6-kani-verification-propagate-labels-preserves-indices.md`](./execplans/6-4-6-kani-verification-propagate-labels-preserves-indices.md)
for the complete design rationale and implementation decisions.

## Installer release helper binaries

The `whitaker-installer` crate exposes several internal release-helper binaries
used by GitHub workflows and packaging scripts. These are part of the build
contract even though they are not user-facing CLI entry points.

### Why `autobins = false` is required

`installer/Cargo.toml` sets `autobins = false` and declares every binary target
explicitly. This is required because the release workflows invoke specific bin
names that do not always match Cargo's filename-derived defaults.

Current explicit targets:

- `whitaker-installer` from `src/main.rs`
- `whitaker-package-lints` from `src/bin/package_lints.rs`
- `whitaker-package-installer` from `src/bin/package_installer_bin.rs`
- `whitaker-package-dependency-binary` from
  `src/bin/package_dependency_binary.rs`

The four helpers (`whitaker-package-lints`, `whitaker-package-installer`,
`whitaker-package-dependency-binary` and `whitaker-clippy-snapshot`) declare
`required-features = ["release-tools"]`, so `cargo install` and
`cargo binstall` build and expect only `whitaker-installer` (issue #509). Every
command that builds or runs a helper passes `--features release-tools`; the
test build enables it through the self dev-dependency. The contract in
`tests/workflow_contracts/helper_binaries_feature_test.py` fails when a command
naming a helper omits the feature.

Without explicit declarations, Cargo would infer fallback names such as
`package_lints` and `package_installer_bin`. Those names do not match the
workflow invocations, so release and rolling-release builds would fail even
though the source files exist.

### The installer release defines the toolchain generation

An installer takes its toolchain from the Clippy snapshot manifest compiled
into it (`installer/clippy-snapshot.toml`, field `toolchain`), not from
`rust-toolchain.toml` in the clone of the default branch. `--toolchain` still
overrides it. A pin move on the default branch therefore no longer changes
which toolchain, prebuilt library or Clippy snapshot an already released
installer asks for. A unit test keeps the embedded `toolchain` equal to the
channel in `rust-toolchain.toml`, so a pin move changes both in one commit.

The rolling release names its per-target manifests accordingly:

- `manifest-<toolchain>-<target>.json` is what an installer built for that
  generation requests, for example
  `manifest-nightly-2026-05-28-x86_64-unknown-linux-gnu.json`.
- `manifest-<target>.json` is the legacy name that installers up to and
  including 0.3.0 request. `whitaker-package-lints` writes it with the same
  bytes as the toolchain-named manifest, so those installers keep working for
  as long as the rolling release is on the generation their callers expect. It
  exists only for them; do not request it from new code.

The release serves the current and the previous generation:
`scripts/publish-rolling-release.sh` keeps the two newest toolchain-named
manifests per target (`RETAINED_GENERATIONS`) and the archives they name, and
withdraws older ones. That window is what lets callers repin over days after a
pin move without a source build of the suite on every CI run.

Because the legacy name always carries the current generation, a toolchain move
on the default branch breaks any caller still on a legacy-name installer. Move
the pin only after every caller has been repinned to an installer that names
its own toolchain. Both names are checked by
`scripts/check-forced-rolling-assets.sh` and `scripts/check_prune_safety.py`.

### Which libraries the rolling archive ships

`whitaker-package-lints --release-dir` ships `libwhitaker_suite` and the crates
in the installer's `LINT_CRATES` that `PINNED_INSTALLER_LINT_CRATES`
(`installer/src/bin/package_lints.rs`) also names. Experimental lints, in
`EXPERIMENTAL_LINT_CRATES`, are compiled into every suite and run only in a
repository that opts in through `dylint.toml`, except in a suite built locally
with `--experimental`, which enables every experimental lint by default. The
rolling archive does not ship them as standalone libraries. A standalone
experimental library beside the suite is the failure shape of issue #565: both
libraries register the lint, and rustc aborts with
`duplicate specification of lint`.

The pinned list is the `LINT_CRATES` of the oldest installer that
`install-whitaker` still offers (v0.2.9, whose nine crates v0.2.10 and v0.2.11
share). It guards consumers that still pin an installer released before
filename-based pruning: such an installer removes an unrequested standalone
library only when its compiled-in `LINT_CRATES` names the crate, so a library
for any newer crate would load beside the suite and rustc would reject the
duplicate lint registration (issue #565, where `string_continuation_style`
shipped both ways). Add a crate to the pinned list only when the oldest pinned
installer lists it.

The `--release-dir` allowlist and `OLDEST_INSTALLER_TAG`
(`.github/workflows/rolling-release.yml`) must remain unchanged until the
oldest consumer pin is a release with filename-based pruning (v0.2.12 or
later). A newer installer removes every unrequested library staged for the
toolchain, so expanding the allowlist beyond what the oldest pinned installer
knows would reintroduce the duplicate for consumers still pinning an older
release. The unit tests and the process test in
`installer/tests/behaviour_packaging_cli.rs` package a release directory that
holds every library and assert the archive and manifest hold exactly the
standard lints and the suite. The release-executable packager's process tests
live in the sibling `installer/tests/behaviour_release_packaging_cli.rs`, which
covers all ten package/target pairs and asserts single-member layout, bytes,
and Unix mode bits.

### The pre-publish installer check

The `publish` job runs `scripts/check_prune_safety.py` before it uploads
anything. It reproduces the behaviour of the oldest installer any caller pins
(`OLDEST_INSTALLER_TAG` in `rolling-release.yml`, today v0.2.11); it does not
run that installer, which has no route to install from a local archive. Two
checks, both offline after fetching the tag and one table:

- **Prune.** The script reads the installer's `LINT_CRATES` and
  `EXPERIMENTAL_LINT_CRATES` from its release tag (never a committed copy),
  lists the real entries of every built `.tar.zst` archive, removes the crates
  that installer prunes from a suite install, and fails unless only
  `libwhitaker_suite` is left. A standalone library the installer cannot prune
  loads beside the suite, and rustc rejects the duplicate lint registration
  (issues #355 and #565). It also fails when a sidecar manifest's `files`
  disagree with its archive.
- **Toolchain.** Each manifest's `toolchain` must equal the toolchain that
  `leynos/shared-actions` `install-whitaker/clippy-snapshots.tsv` maps that
  installer to. A mismatch names both values and stops the publish (issue #555).

Library names are checked with the archive's target rules (`lib` prefix and
`.so`, `.dylib` or `.dll` as the installer derives them), and each archive's
file name must equal the one its manifest implies (`git_sha`, `toolchain`,
`target`).

The checker is split along its adapter/policy boundary.
`scripts/check_prune_safety.py` owns the filesystem and process adapters: it
fetches the tag with git, lists archives with tar, reads manifests, and parses
arguments. The pure naming and parsing rules — the installer constants,
archive-name parsing, target library affixes, crate extraction, and the
surviving-crate calculation — live in `scripts/prune_safety_rules.py` and
perform no I/O. The split keeps both modules under the repository's 400-line
limit and lets the rules carry property tests over the input space they accept.
Keep new pure rules on the rules module and new reads or subprocesses on the
checker side.

The clean-up after an upload removes a superseded lint archive only when no
manifest currently on the release still names it. A build leg that failed
publishes nothing for its target, so that target's old manifest stays and keeps
its archive. (The `publish` job runs with `always()` after partial matrices, so
this case is reachable.)

Publishing never moves the `rolling` tag. Installs read assets through the
release by tag name, and the manifest records the commit built. A tag move
needs a token that may update a ref onto commits touching `.github/workflows`,
which `GITHUB_TOKEN` is not (HTTP 403), and it ran before the
superseded-archive clean-up, so a failure left stale archives behind. The
release is created once, with `--target` at the published commit, and the tag
is left where it is.

An unreadable tag or table, a missing `git` or `tar`, or a malformed manifest
exits 2: a failed check never counts as a pass. A failure ends the job before
the upload, so the published `rolling` release stays as it was.
`make test-prune-safety` runs the tests, including the #565 and #555 shapes. The
`verify-published-bootstrap` job still lints a fixture after publication.

### Validation coverage and purpose

Workflow validation in `tests/workflows/` protects this contract from drift:

- `test_installer_packaging_bins_match_release_workflow_contract` asserts that
  the workflow-facing binary names exist in workspace metadata.
- The same test also asserts that filename-derived fallback target names are
  absent, proving the crate still relies on explicit target declarations rather
  than accidental Cargo defaults.
- `workflow_test_helpers.py` centralizes the `cargo metadata --no-deps` lookup
  used by these contract tests so packaging changes fail with one clear error
  path.

When modifying release helpers, keep the workflow YAML, `installer/Cargo.toml`,
and the metadata-based tests in lock-step.

### The release packager packages either executable

`whitaker-package-installer` (`installer/src/bin/package_installer_bin.rs`)
packages one release executable per invocation. A required
`--package <whitaker|whitaker-installer>` argument is parsed by the binary's
CLI-only value enum and mapped to the closed `ReleaseBinary` enum in
`installer/src/release_binary.rs`; `--crate-version` is parsed into the
path-safe `ReleaseVersion` in `installer/src/release_version.rs`, and an
inadmissible version fails before any output directory is created. The
packaging library is `whitaker_installer::release_packaging`
(`installer/src/release_packaging.rs`). Its path fields are
`camino::Utf8PathBuf` and it opens and writes files through
`cap_std::fs_utf8::Dir` capabilities; the packager CLI rejects a non-UTF-8 path
before calling it. The crate name comes from `ReleaseBinary::package_name()`,
so no hard-coded crate name remains. The release workflow and
`release-installer-dry-run` pass `--package` explicitly for each executable;
pass `RELEASE_DIST_DIR=<empty-or-absent dir>` to the dry run to keep its
archives.

Ownership is split so that each module has one job: `release_binary` owns the
identity of the two executables without CLI or metadata concerns, the packager
binary owns its CLI value enum, `release_version` owns version validation,
`release_packaging` owns archive naming and layout, and `binstall_metadata`
owns the template constants and expansion and translates a `ReleaseBinary`,
version, and target into its `BinstallRelease` fields through `release_for`.
The workflow and Makefile reach packaging only through the packager binary;
tests may call the library directly. No workflow step computes an archive name
by hand, except the `release-compatibility` selection globs and
`scripts/release_assets.py`, whose naming scheme the contract tests hold to the
Rust library. The contract test classifies each compatibility selector, expands
the `${package}` selector against the dependency manifest, and asserts the
selector's exact, non-empty archive matches. `make package-root-cli` runs the
verified three-crate `cargo package`; see `docs/publishing.md`.

`tests/release_naming_properties.rs` in the root package is the naming oracle:
it renders each manifest's `pkg-url` and `bin-dir` by literal substitution and
compares the result with the packager's names for both executables across every
target. For each target it applies that target's `overrides` entry to both
templates, falling back to the top-level value independently where an override
omits a field. It reads the real manifests and fails when the rendered names
disagree with the packager. If both produce the same incorrect name, this
comparison passes. The manifest oracle and dependency-prefix helpers live in the
`tests/release_naming_support/` submodule so both files stay under the
repository's line limit. The namespace check derives every dependency prefix
from `dependency_binaries::parse_manifest` over the embedded
`installer/dependency-binaries.toml` and strips `v<version>.<ext>` from
`archive_filename`, so a renamed dependency or changed target cannot hide a
collision.

### Release verification scripts

Three scripts under `scripts/` support the release, each with a contract test in
`tests/workflow_contracts/`. Their Python code imports only the standard
library (`dependencies = []`), so `uv run --script` installs no Python
packages. That guarantee covers Python dependencies only. At runtime,
`verify_binstall_local.py` and `verify_binstall_server.py` require `openssl` on
`PATH` to create the throwaway TLS certificate, and `verify_binstall_local.py`
also requires `cargo-binstall` (`cargo binstall`) on `PATH`.

- `release_assets.py` holds the naming scheme and the checks that depend on it:
  `check-archive` (exactly one regular-file member and a verifying sidecar,
  rejecting extra directories, symlinks, sparse entries, and the DOS directory
  attribute), `check-complete` (all five targets carry both packages and both
  sidecars; `--host-target` is the dry run's host-only mode; build-metadata
  versions are refused), `cli-archives-expected` (the 0.4.0 CLI-archive floor),
  and `manifest-version` (a member's inherited workspace version). Its layout
  and checksum rules live in `release_asset_layout.py` and its SemVer and
  manifest rules in `release_asset_versions.py`; both are standard-library-only
  Python siblings imported by the script.
- `publish_crates.py` publishes the three crates through one re-runnable,
  verified `cargo publish`, skipping any version the registry already has.
- `verify_binstall_local.py` runs the real `cargo binstall` against archives the
  real packager produced, served over local HTTPS, before a release exists. Its
  release-artefact naming and manifest rewriting live in
  `verify_binstall_artefacts.py`, the per-case command and assertions in
  `verify_binstall_runner.py`, and the local TLS server and request log in
  `verify_binstall_server.py`; all are standard-library-only Python siblings
  imported by the script. The `verify-binstall-local` job packages host-built
  bytes under every supported target triple and runs the check at the release
  version and the `0.4.0-rc.1` pre-release version, deduplicating when they
  match, then runs its `--negative-control` to prove the check can fail. The
  negative control requires the selected archive's successful request,
  binstall's disabled-strategy exit code, and failure output naming the
  complete corrupted `absent-dir/<binary>[.exe]` path. Build-metadata versions
  are rejected at the release boundary and by the verifier. The packager does
  not execute cross-target bytes; binstall resolves and extracts every target's
  archive, including the Windows `.zip` override and `.exe` member.

These scripts use `uv run --script` with `dependencies = []`, so a release
never installs a Python package, and each passes Ruff under `ruff.toml`.

### Archive entries are regular files

Every `tar::Builder` that produces a published archive calls
`archive.sparse(false)`: `create_tgz_archive` in `release_packaging.rs` and
`dependency_packaging.rs`, and `create_archive` in `artefact/packaging.rs`. The
`tar` crate stores a file with holes as a GNU sparse entry (typeflag `S`) by
default, and a linked release binary often has holes on the build runner's
filesystem. cargo-binstall's extractor unpacks only regular files and
directories and skips anything else without an error, so it found no binary in
the installer archive and fell back to compiling from source on every install,
as [issue #461][whitaker-issue-461] reported. GNU tar and the `tar` crate read
a sparse entry correctly, so nothing but the entry type shows the defect.

`installer/src/archive_entry_type_tests.rs` drives all three packagers over a
file with a four-megabyte hole and requires every entry to be `Regular` or
`Directory`. On Linux, where `tar` detects holes with `SEEK_HOLE`, it also
proves that a default builder stores the same file as `GNUSparse`, so the
fixture cannot pass by never producing the case. Any new packager that builds a
tar archive must disable sparse entries and join that module.

After a tagged release publishes, `release.yml` calls
`.github/workflows/verify-binstall.yml`, whose `verify-binstall` job (read-only
permissions, and dispatchable on its own with a published tag) installs the new
version, authenticated with the workflow token so the release lookup is not
rate limited, with `cargo binstall --disable-strategies compile,quick-install`,
so an archive binstall cannot use fails the release run rather than compiling
quietly. `tests/workflow_contracts/release_binstall_contract_test.py` holds
that job's command, its pinned `cargo-binstall` and its condition.

The same workflow defines three more jobs. `verify-binstall-cli` installs the
root `whitaker` from its archive and compares `whitaker --version`; it reads
`release_assets.py cli-archives-expected` first and skips below the
first-CLI-archive version (0.4.0), so the 0.3.0 gap is a skip, not a failure.
`release.yml` calls it through the workflow's `verify: cli` input, as a
separate caller so the installer's verified shape is untouched. Both callers
wait for `publish-crates-io`, because they install the versions it publishes.
`verify-binstall-manifest` runs on a pull request with a `package` matrix
dimension and reads each manifest's inherited version through
`release_assets.py manifest-version`. `verify-binstall-local` packages the
host-built executable bytes under all five target triples and runs
`scripts/verify_binstall_local.py` against them over local HTTPS, then its
`--negative-control`. `release_cli_artefacts_contract_test.py` holds the caller
wiring, the floor gate, the local job's all-target packaging, paths, and
timeout, and the negative control; `release_fail_closed_contract_test.py` holds
the fail-closed producer guard and the build leg's `v`-prefix and
build-metadata rejections.

The `publish-crates-io` job in `release.yml` publishes the three crates by
trusted publishing. It exchanges the job's GitHub identity for a short-lived
crates.io token, so the repository stores no registry secret that could leak or
expire. It is the only job with `id-token: write`. It runs in the `crates-io`
environment, which admits only `v*` tags and waits for a maintainer's approval,
and it refuses a commit that is not on `main`. Each crate's crates.io settings
must name this workflow and environment as its trusted publisher; see
[Publish](publishing.md#publish) for the values and for the manual fallback.

A dispatch of `verify-binstall.yml` takes the same `verify` input as its
reusable call (`installer` or `cli`, default `installer`), and can also take
`scripts-ref` (the verification scripts from another ref) and `installer-ref`
(an installer built from that ref, replacing the released one), so a fix to the
installer's bootstrap or to the scripts is proved against the published assets
before a release carries it. The job uploads the bootstrap logs as an artefact,
and the PowerShell verifier prints the driver files and the warm run's output
when a warm run rebuilds the driver.

On Windows, Dylint reuses a persisted driver only if `dylint-driver -V`
succeeds, and the probe needs the pinned toolchain's `bin` directory on `PATH`
to load the compiler DLLs; without it the probe exits with
`STATUS_DLL_NOT_FOUND` and every warm run rebuilds the driver for about two
minutes. `bootstrap::child_path` appends that directory to the child's `PATH`
on Windows only.

[whitaker-issue-461]: https://github.com/leynos/whitaker/issues/461

### Workflow test support and local runner configuration

The rolling-release contract tests share YAML and shell-parsing helpers in
`tests/workflows/rolling_release_workflow_test_support.py`. Keep parsing and
failure messages centralized there when adding more rolling-release assertions,
instead of duplicating small YAML walkers or shell-branch extractors across
multiple test modules. In particular, `_workflow_dispatch_branch_body()`
returns only the matched branch body and excludes the closing `fi`, so
follow-on assertions can stay focused on the branch contents rather than shell
framing.

#### GitHub-expression helpers

Four helpers in `rolling_release_workflow_test_support.py` analyse `if` guard
expressions on workflow steps:

| Helper                                         | Signature                                    | Purpose                                                                                                                                                               |
| ---------------------------------------------- | -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `_github_operand_pattern`                      | `(operand: str) -> re.Pattern[str]`          | Builds a regex that matches the operand as a standalone token, preventing partial-name false positives (e.g. a prefix or suffix sharing characters with the operand). |
| `_github_expression_mentions_operand`          | `(expression: object, operand: str) -> bool` | Returns `True` when the normalized expression contains the operand as a whole token.                                                                                  |
| `_github_expression_negates_operand`           | `(expression: object, operand: str) -> bool` | Returns `True` when the expression contains `!operand` or `!(operand)`. Double negation (`!!operand`) is not flagged.                                                 |
| `_github_expression_compares_operand_to_false` | `(expression: object, operand: str) -> bool` | Returns `True` when the expression contains `operand == false` (or `false == operand`) in any quoting style. Strict-equality only; `!=` comparisons are not matched.  |

Use these helpers together in step-guard assertions to verify gating semantics
rather than exact expression strings, making tests resilient to harmless
formatting changes in the workflow YAML.

Local workflow tests use the Makefile variables `UV` and `WORKFLOW_TEST_VENV`:

- `UV` selects the `uv` executable used to create and populate the
  workflow-test virtual environment.
- `WORKFLOW_TEST_VENV` selects the virtual-environment path, defaulting to
  `.venv`.

Use `make workflow-test-deps` to create or refresh that environment, and
`make workflow-test` to run the opt-in `act` plus `pytest` workflow smoke tests
against it.

The opt-in suite also rehearses the rolling-release guard and publisher under
`act`. The rehearsal builds a single-job workflow from the real publish steps'
`name`, `if`, `env` and `run`, stages a synthetic installer tag in a local bare
origin, and installs a fail-closed `gh` fake through `$GITHUB_PATH`. It asserts
that a failing guard skips the publisher and logs no release mutation, that a
safe archive publishes, and that a publisher condition prefixed with
`always() &&` (a mutation control) does mutate after the same guard failure.
The mutation control is what proves the no-mutation assertion can fail.

The guard and publisher guarantees are described in the
[publishing guide](publishing.md#rolling-release-publication): the guard runs
before any upload and exits non-zero on a target-grammar, prune, manifest or
toolchain problem; the publisher fails closed when an expected manifest is
missing from its download; the publish job serializes writers of `rolling`; a
failure after uploading new asset names leaves them for the next successful
publish to reconcile; and a failed replacement can leave the replaced asset
absent until a later publish uploads it again. Run the rehearsal with:

```sh
ACT_WORKFLOW_TESTS=1 make workflow-test
```

### Worked example: adding another packaging binary

When adding a new internal helper binary, make all of the following changes in
one patch:

1. Add the Rust entry point under `installer/src/bin/`.
2. Add a matching `[[bin]]` stanza in `installer/Cargo.toml`.
3. Keep `autobins = false` so Cargo does not expose unexpected fallback names.
4. Update any workflow or script that invokes the helper to use the explicit
   bin name.
5. Extend the workflow contract test so the new target is asserted alongside
   the existing helpers.

Example `Cargo.toml` entry:

```toml
[[bin]]
name = "whitaker-package-example"
path = "src/bin/package_example.rs"
```

If the workflow should invoke that helper, add an assertion to
`test_installer_packaging_bins_match_release_workflow_contract` before relying
on it in release automation. That keeps the breakage in unit-style Python tests
instead of the rolling-release pipeline.

## Dependency binary packaging

Whitaker publishes repository-hosted copies of `cargo-dylint` and `dylint-link`
for the installer's supported targets. The installer prefers these repository
assets before falling back to `cargo binstall` and then `cargo install`.

### TOML (Tom's Obvious, Minimal Language) manifest schema

The committed manifest at `installer/dependency-binaries.toml` declares each
required dependency binary as a TOML array-of-tables entry. Every entry must
contain the following fields:

Table: Manifest schema for crate entries

| Field        | Type   | Description                                                                        |
| ------------ | ------ | ---------------------------------------------------------------------------------- |
| `package`    | string | Cargo package name (must be unique across entries)                                 |
| `binary`     | string | Executable basename without platform suffix                                        |
| `version`    | string | Required upstream version                                                          |
| `license`    | string | SPDX (Software Package Data Exchange) licence expression for provenance disclosure |
| `repository` | string | Upstream source repository URL                                                     |

Example entry:

```toml
[[dependency_binaries]]
package = "cargo-dylint"
binary = "cargo-dylint"
version = "6.3.0"
license = "MIT OR Apache-2.0"
repository = "https://github.com/trailofbits/dylint"
```

The Rust domain model (`DependencyBinary`) enforces all fields as mandatory
during deserialization. The manifest parser also rejects duplicate `package`
values to prevent ambiguous resolution.

### Manifest and public APIs

The committed manifest lives at `installer/dependency-binaries.toml`. It is
loaded through `whitaker_installer::dependency_binaries`, which exposes:

- `DependencyBinary` for typed manifest entries
- `required_dependency_binaries()` for the full manifest set
- `find_dependency_binary()` for package lookup
- archive and binary naming helpers shared by packaging and installation
- repository-install traits for archive download and extraction

The packaging surface lives in `whitaker_installer::dependency_packaging`:

- `DependencyPackageParams` for one packaging request
- `package_dependency_binary()` for one deterministic `.tgz` or `.zip`
  archive
- `render_provenance_markdown()` and `write_provenance_markdown()` for the
  shared provenance and licence sidecar

### Control flow

The dependency-install path is split into focused modules under
`installer/src/dependency_binaries/install/`:

- `metadata.rs` computes target-specific archive names, binary names, and the
  exact archive member path
- `downloader.rs` resolves rolling-release asset URLs, downloads the
  archive, re-opens it through the capability, and orchestrates the
  checksum-verification call
- `checksum.rs` fetches and parses the `.sha256` sidecar, then verifies the
  SHA-256 checksum: `compute_sha256` streams the archive in fixed-size chunks
  and renders the digest with `to_lower_hex`, and `verify_archive_checksum`
  compares it against the expected value
- `extractor.rs` extracts the exact packaged member into a temporary file and
  atomically renames it into the local bin directory
- `installer.rs` orchestrates directory discovery, download, extraction, and
  executable permission fixes

`downloader.rs` performs all archive filesystem I/O through a capability-scoped
`cap_std::fs_utf8::Dir` rather than ambient `std::fs`.
`open_download_destination` first converts the destination to a
`camino::Utf8Path`, rejecting a non-UTF-8 path up front with an
`io::ErrorKind::InvalidInput` error. It then calls `open_destination_dir`,
which opens the destination's parent via
`Dir::open_ambient_dir(parent, ambient_authority())`; this is the single point
where the `ambient_authority()` grant bootstraps the capability. Every
subsequent archive operation — create, write, and re-open for checksum
verification — goes through that `Dir` handle.

The crate-level `installer/src/hex.rs` module (not part of the `install/`
subdirectory above) provides `to_lower_hex`, which renders bytes as lowercase
hex. It exists because `sha2` 0.11 changed `Sha256::finalize()` to return
`hybrid_array::Array<u8, _>`, which does not implement `LowerHex`, and `Sha256`
no longer implements `io::Write`, so neither `format!("{:x}", digest)` nor
`io::copy(reader, &mut hasher)` compile against it any more. `to_lower_hex` is
shared by `downloader.rs`, `artefact/packaging.rs`, and the `sha256_hex` test
helper.

`installer/src/deps/mod.rs` drives the high-level fallback order:

1. Attempt the repository-hosted dependency archive for the current target.
2. Verify the installed tool is now usable. `cargo-dylint` is checked by
   running `cargo dylint --version`. A repository-release `dylint-link` is
   accepted on the strength of its install pipeline and is never executed; see
   "Why `dylint-link` is never probed" below.
3. If the repository download reports `NotFound`, skip `cargo binstall` and
   fall back directly to `cargo install`.
4. For other repository failures, fall back to `cargo binstall` when available
   and then to `cargo install` if `cargo binstall` is absent or fails.

### Dependency fallback details

`installer/src/deps/install.rs` uses the `InstallOutcome` enum to describe how
each dependency tool was satisfied. `install_tool()` returns
`RepositoryRelease`, `CargoBinstall`, or `CargoInstall`, and
`update_status_after_install()` uses that outcome to decide whether it should
re-check for `dylint-link` after installing `cargo-dylint`.

The HTTP download layers in
`installer/src/dependency_binaries/install/downloader.rs` and
`installer/src/artefact/download.rs` both map
`ureq::Error::StatusCode(404 | 410)` to a semantic `NotFound` error variant.
All other `ureq` failures become `Download` or `HttpError`. Callers inspect
`error.is_not_found()` to distinguish the missing-asset source-build path from
the generic Cargo fallback path.

`install_missing_tools()` iterates across `DEPENDENCY_TOOLS`, calls
`should_install_tool()` to skip any tool already present in `remaining_status`,
then calls `install_tool()` and feeds the returned `InstallOutcome` into
`update_status_after_install()`. This keeps `remaining_status` accurate for
later iterations so a successful `cargo-dylint` install can suppress a redundant
`dylint-link` install.

After resolving the dependency metadata entry, `install_tool()` copies
`dependency.version()` into `CargoInstallPlan` before attempting the
repository-release install. That means every subsequent `run_cargo_install()`
fallback, including the direct missing-asset path, invokes
`cargo install --locked --version <version>`. This preserves the version
recorded in `installer/dependency-binaries.toml` instead of silently using the
latest upstream release.

`update_status_after_install()` delegates the local-install re-check decision to
`should_refresh_companions()`. That helper returns `true` only when the
install outcome was not `RepositoryRelease` and `dylint-link` is still missing,
so the code checks for a resolvable `dylint-link` binary only after local
`cargo-dylint` installs and does not re-check it when the pre-built repository
artefact was used or when `dylint-link` was already present.

#### Why `dylint-link` is never probed

`dylint-link` is a linker wrapper: it forwards its entire argument list to the
underlying linker. It therefore has no reliable self-reporting subcommand.
`--version` exits early, and `--help` succeeds only when a usable linker and
toolchain are present in the ambient environment, so it reports on the
environment rather than on the artefact. Executing it as a health check
rejected valid, checksum-verified release artefacts and forced a
`cargo install --locked --version 6.3.0 dylint-link` fallback that cannot
compile on toolchains below the crate's rustc floor, breaking consumers pinned
to older toolchains.

The trust boundary for a repository-release install is the install pipeline:
the release asset name pins the package and version, the `.sha256` sidecar
establishes integrity, extraction confirms the expected archive member, and the
permission step establishes launch eligibility. The implementation lives in
`installer/src/deps/install_repository.rs`. Its `RepositoryInstallRequest`
groups the command executor, dependency tool and release metadata;
`attempt_repository_install()` returns either `RepositoryInstall::Installed` or
`RepositoryInstall::FallBack`, including the reason and whether Binstall should
be skipped. The private `repository_install_verified()` helper therefore accepts
`dylint-link` as soon as that pipeline reports success, and retains the
generic version check for `cargo-dylint`. Genuine pipeline failures still fall
back to Cargo.

A Cargo-managed `dylint-link` already on `PATH` is checked by resolving an
executable file and comparing the version Cargo recorded for it, which needs no
execution either.

The `dylint-link` verification in `installer/src/deps/mod.rs` is implemented by
six small private helpers:

- `find_binary_on_path(binary_name)` returns a `PathScanResult` containing the
  first executable path and classified failures encountered during the scan.
- `scan_path_directories(directories, binary_name)` scans the supplied ordered
  `PathBuf` entries and returns a `PathScanResult` with the first match and
  failures from entries checked before that match.
- `find_binary_in_directory` checks candidates relative to one PATH entry and
  returns the first match joined to the original directory. Its inputs make the
  path, binary name, and failure accumulator explicit:

  ```rust
  fn find_binary_in_directory(
      directory: &Path,
      binary_name: &str,
      failures: &mut Vec<PathScanFailure>,
  ) -> Option<std::path::PathBuf>
  ```

  It converts the entry to `camino::Utf8Path`, opens a `cap_std::fs_utf8::Dir`,
  and checks candidate names relative to that capability. Non-UTF-8 entries and
  directories that cannot be opened are skipped; classified failures are
  appended without retaining the path.
- `binary_candidates(binary_name: &str) -> Vec<String>` returns candidate
  executable names in probe order. Unix returns the requested name unchanged.
  Windows preserves a name with an extension as its sole candidate; otherwise,
  it appends the `PATHEXT` suffixes in configured order, skipping suffixes
  already present at the end of the name, case-insensitively.
- `is_executable_file` has this signature:

  ```rust
  fn is_executable_file(
      directory: &Dir,
      candidate: &Utf8Path,
      failures: &mut Vec<PathScanFailureCategory>,
  ) -> bool
  ```

  It obtains metadata with `Dir::metadata`, requires a regular file and, on
  Unix, at least one executable permission bit. Ordinary `NotFound` misses add
  no failure category, while other metadata errors add the bounded `metadata`
  category to the caller-provided list.
- `windows_path_extensions()` normalizes `PATHEXT` on Windows so
  `binary_candidates()` can expand extensionless names the same way the shell
  does.

`PathScanResult` is a narrowly scoped report for this PATH scan: it carries the
first matching path and the bounded categories encountered while checking
entries. It is not a reusable filesystem abstraction. The scan helpers return
these classifications without logging. At verbose level, the installer CLI
emits structured debug events with `binary_name` and `failure_category`; it
does not record PATH values or candidate paths.

`check_dylint_tools()` returns `Result<DylintToolStatus>`. A successful status
with a `false` field means the query established that a tool is absent or does
not match the pinned version. Command-spawn and Cargo-registry errors propagate
as errors; if PATH scanning finds no binary after a non-missing lookup failure,
it returns `InstallerError::DependencyCheck`. The install flow only starts
installation after a successful query reports a missing tool. The query uses the
`CommandExecutor` and `BinaryLocator` interfaces, and returns PATH diagnostics
without emitting tracing events. The CLI logs those diagnostics at the command
boundary. Cargo's explicit `no such command: dylint` response is treated as an
absent tool; other nonzero command results and successful version probes that
report no semantic version are query errors.

These key helpers are covered by direct unit tests in
`installer/src/deps/path_tests.rs` for missing PATH values, empty PATH values,
multiple PATH directories, non-executable Unix files, executable Unix files,
broken PATH shims, and Windows `PATHEXT` resolution via both direct helper
tests and `check_dylint_tools()`. Availability tests also verify that query
failures remain errors, do not emit tracing events, and stop before the install
callback.

Installer PATH-fixture helpers now live in
`installer/src/test_utils/dependency_binary_helpers.rs` instead of being
duplicated across multiple test modules. The key helpers are:

- `with_fake_binary_on_path(binary_name, run)`, which creates a temporary PATH
  entry containing one executable and passes the resulting `PATH` value to the
  closure. The process environment is not touched: give the value to a
  `StubExecutor` with `with_env_var("PATH", path)`.
- `with_fake_path(setup, run)`, which provides two temporary PATH directories
  for tests that need to control PATH ordering or place binaries in later
  entries, and passes the `PATH` value to the closure in the same way.
- `FakePath`, the guard behind both, for tests that build the executor before
  the closure would run: `FakePath::with_binary(name)` stages the fake, and
  `as_os_str()` supplies the `PATH` value.
- `write_fake_binary(path, is_executable)`, which writes a fake binary and, on
  Unix, sets executable permissions explicitly for positive and negative tests.
- `AlwaysNotFoundRepositoryInstaller`, a repository-installer test double used
  by `installer/src/tests.rs` to force the direct Cargo fallback path without
  network access.

The end-to-end tracing test in `installer/tests/tracing_cli.rs` keeps its
workspace, fake executables, and child environment private to that test module.
Those helpers model the test's controlled CLI failure and tracing contract;
they are not shared PATH utilities. Its `CliMode`, `DependencyPackage`, and
`FixtureExecutable` types represent only the finite choices used by this test.

### CLI tool usage

Release automation uses the `whitaker-package-dependency-binary` helper in
`installer/src/bin/package_dependency_binary.rs`.

Package one executable:

```sh
cargo run -p whitaker-installer --features release-tools \
  --bin whitaker-package-dependency-binary -- \
  package \
  --package cargo-dylint \
  --target x86_64-unknown-linux-gnu \
  --binary-path /tmp/cargo-dylint \
  --output-dir /tmp/dist
```

Generate the shared provenance document:

```sh
cargo run -p whitaker-installer --features release-tools \
  --bin whitaker-package-dependency-binary -- \
  provenance \
  --output-dir /tmp/dist
```

The release workflows consume both artefact types:

- deterministic dependency archives named from the manifest and target triple
- `dependency-binaries-licences.md` for provenance and third-party licence
  disclosure

### Rolling-release manual recovery

`.github/workflows/rolling-release.yml` rebuilds dependency binaries
automatically on pushes to `main` when `installer/dependency-binaries.toml`
changes.

Manual runs now expose an explicit `force_dependency_binary_rebuild` boolean
input instead of rebuilding dependency binaries on every `workflow_dispatch`.

Use that input when the rolling release needs to recover from an earlier
dependency-binary build or publish failure, or when the current rolling release
is missing the expected `.tgz` or `.zip` dependency archives. Leave it set to
`false` for a manual republish that should leave the existing dependency
archives exactly where they are.

A forced manual rebuild now has a prepublication gate. Both five-target build
matrices must finish successfully. The gate then requires each target's lint
archive and manifest, and every dependency archive and matching SHA-256 sidecar
declared by `installer/dependency-binaries.toml`. If a build, download, or
checksum fails, the run fails before changing the `rolling` release. This
strict rule applies only to a manual run with the force input enabled; ordinary
pushes and unforced manual runs retain the rolling release's documented
partial-publication policy. `scripts/check-forced-rolling-assets.sh` owns this
local preflight for the rolling workflow's publish job. It is not a
tagged-release or consumer asset validator; those paths keep their own checks.

Each sidecar has one GNU checksum record: a digest, a text marker of two spaces
or a binary marker of a space followed by `*`, and the exact path
`dist/<archive>`. The gate hashes the expected archive and does not follow a
different path supplied by a sidecar.

Leaving them alone is the whole point, and it is why the publish no longer
downloads them. The release is updated in place rather than deleted, so an
archive that was not rebuilt is already published and needs no round trip.
Fetching it in order to upload it again would replace an asset that never
changed, and `gh release upload --clobber` deletes before it uploads, so that
round trip was itself a window on precisely the assets a consumer needs.

Figure: Rolling-release dependency-binary decision flow. The workflow checks
whether the event is a manual dispatch or a push to `main`, then decides
whether to set `should_build` and either rebuild the dependency binaries or
leave the published archives untouched.

```mermaid
flowchart TD
    A[Start workflow] --> B{Event type}

    B -->|workflow_dispatch| C{force_dependency_binary_rebuild input}
    B -->|push on main| D[Compare installer/dependency-binaries.toml between before and sha]
    B -->|other events| G[Preserve existing behaviour]

    C -->|true| E[Set should_build=true]
    C -->|false or unset| F[Set should_build=false]

    D -->|manifest changed| E
    D -->|manifest unchanged| F

    E --> H[Run build_dependency_binaries job]
    F --> I[Skip build_dependency_binaries job]

    H --> J[Publish job replaces the dependency archives it rebuilt]
    I --> K[Publish job leaves the published dependency archives untouched]

    J --> L[End]
    K --> L[End]
    G --> L
```

### Continuous Integration (CI) manifest script

`installer/scripts/dependency_binaries_manifest.py` is a thin CI helper that
reads `installer/dependency-binaries.toml` and emits tab-separated rows for
shell consumption. Each output line contains three columns: package name,
binary name, and version.

Usage:

```sh
installer/scripts/dependency_binaries_manifest.py
installer/scripts/dependency_binaries_manifest.py custom.toml
installer/scripts/dependency_binaries_manifest.py -o matrix.tsv
```

The script validates manifest uniqueness (rejecting duplicate `package`
entries) and exits with code 1 on duplicates. It is invoked by the release and
rolling-release workflows to build the per-target build matrix.

Unit tests for this script live at
`tests/workflows/test_dependency_binaries_manifest.py` and cover argument
parsing, TOML loading, duplicate detection, TSV encoding, file output, and
error paths. Run them with:

```sh
python3 -m pytest tests/workflows/test_dependency_binaries_manifest.py -v
```

### Dependency binary Behaviour-Driven Development (BDD) tests

Dependency binary installation behaviour is specified in Gherkin feature files
and driven by rstest-bdd. The test architecture follows the same pattern used
across the project's behavioural tests.

#### File layout

- Feature file:
  `installer/tests/features/dependency_binaries.feature`
- Step definitions:
  `installer/tests/behaviour_dependency_binaries.rs`
- Scenario bindings:
  `installer/tests/behaviour_dependency_binaries/scenarios.rs`
- Test helpers:
  `installer/src/test_utils/dependency_binary_helpers.rs`
- Shared test utilities:
  `installer/src/test_utils.rs`

#### Extending the BDD suite

To add a new scenario:

1. Append the scenario to the `.feature` file using existing Given/When/Then
   step vocabulary.
2. If the scenario requires new steps, add step functions annotated with
   `#[given(...)]`, `#[when(...)]`, or `#[then(...)]` in
   `behaviour_dependency_binaries.rs`.
3. Add a `#[scenario(path = "...", index = N)]` binding in
   `behaviour_dependency_binaries/scenarios.rs`, where `N` is the zero-based
   scenario index.
4. Update `dependency_binary_helpers.rs` if the scenario introduces new
   expected command sequences.

#### Test infrastructure helpers

- **`StubExecutor`** records expected command invocations in sequence and
  returns predefined `Output` values. Call `assert_finished()` after the test
  body to verify all expected commands were consumed.
- **`RepositoryVerification`** selects whether repository-install verification
  is skipped, succeeds, or fails. `ExpectedCallConfig` combines that outcome
  with the fallback configuration.
- **`expected_calls()`** returns a `Result` because expected-command generation
  can fail, for example when a tool is unknown or absent from the dependency
  manifest. Propagate that error from the scenario setup rather than silently
  accepting an incomplete command sequence.
- **`StubDirs`** provides a minimal `BaseDirs` implementation that returns
  a configurable bin directory.
- **`StubRepositoryInstaller`** (in the behaviour test) implements
  `DependencyBinaryInstaller` with configurable success or failure behaviour
  for scenario isolation.
- **Fake-binary helpers** write successful or chosen-exit-status executables
  and can temporarily put fake directories on `PATH`. Their platform-aware
  paths and guarded environment update let scenarios exercise executable
  discovery without relying on installed tools.

### Shared SARIF test JSON helpers

Unit and integration tests share JSON assertions from
`crates/whitaker_sarif/src/test_support.rs`. Use `assert_json_round_trip()` to
check that a value survives JSON serialization and deserialization unchanged;
it fails if deserialization changes the value. Use `assert_serialized_json()`
when a test needs to inspect the serialized JSON string directly. These helpers
are test support, not part of the public API.

## Shared span recovery helpers

Whitaker provides reusable, macro-aware span recovery utilities split across
two layers.

### Policy layer — `whitaker-common`

`whitaker_common::rstest` exports a pure, `rustc`-independent policy:

The following table lists the reusable policy symbols exported from
`whitaker_common::rstest`.

| Symbol                                                        | Description                                                                                                                                           |
| ------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `SpanRecoveryFrame<T>`                                        | A single frame in an ordered span chain, carrying the frame value and a `from_expansion: bool` flag.                                                  |
| `UserEditableSpan<T>`                                         | Enum result: `Direct(T)` — first frame is user-editable; `Recovered(T)` — a later frame is user-editable; `MacroOnly` — no user-editable frame found. |
| `recover_user_editable_span(frames: &[SpanRecoveryFrame<T>])` | Scans the ordered frame chain and returns the first non-expansion frame as `Direct` or `Recovered`.                                                   |

The policy layer has no dependency on `rustc_span` and can be unit-tested with
any `Clone + PartialEq` span type (e.g., `miette::SourceSpan`).

### Adapter layer — `whitaker_lint_core` (feature `dylint-driver`)

`whitaker_lint_core::hir` provides a thin adapter over `rustc_span::Span`:

The following table lists the `whitaker_lint_core::hir` adapter functions that
bridge from `rustc_span::Span` into the shared recovery policy.

| Symbol                                                             | Description                                                                                                                                                   |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `span_recovery_frames(span: Span) -> Vec<SpanRecoveryFrame<Span>>` | Walks `source_callsite()` from `span`, building an ordered frame list. Stops on dummy spans, non-expansion frames, or when the walk makes no progress.        |
| `recover_user_editable_hir_span(span: Span) -> Option<Span>`       | Calls `span_recovery_frames` then delegates to `recover_user_editable_span`, returning the inner value of `Direct` or `Recovered`, or `None` for `MacroOnly`. |

Both functions are re-exported from `whitaker_lint_core` under
`#[cfg(feature = "dylint-driver")]`.

### Consuming the helpers in a lint

```rust
use whitaker_lint_core::recover_user_editable_hir_span;

// Recover a user-editable span for an attribute.
let user_span: Option<Span> = recover_user_editable_hir_span(attr.span);

// Discard macro-only glue — the user has no source location to edit.
if user_span.is_none() {
    return;
}
```

Use `recover_user_editable_hir_span` for both attribute spans and item spans.
When the item span itself is macro-only, treat any attribute comparison on that
item as vacuously in-bounds rather than emitting a spurious diagnostic.

### Extending the policy

To handle a new `T` (e.g., a custom span type in a test harness):

1. Implement `Clone` on `T`.
2. Construct `SpanRecoveryFrame<T>` values with
   `SpanRecoveryFrame::new(value, from_expansion)`.
3. Pass the ordered slice to `recover_user_editable_span`.

No adapter code is needed unless `T` is `rustc_span::Span`.

### Parsed attribute spans and item boundaries

`function_attrs_follow_docs` layers two further recovery rules on top of the
shared helpers, both in `crates/function_attrs_follow_docs/src/driver.rs`:

- **Parsed attribute spans.** rustc migrates built-in attributes from
  `Unparsed` to parsed `AttributeKind` variants nightly by nightly, and the
  parsed representation has no uniform span accessor. `parsed_attribute_span`
  therefore recovers the user-written span per kind through an explicit
  whitelist (`DocComment`, `Ignore`, `Inline`, `MustUse`, `Naked`, `NoMangle`,
  `Optimize`, `TargetFeature`, `TrackCaller`). Kinds outside the whitelist
  return `None` and drop out of the ordering check — some carry no span at all
  (`Cold`, `Used`), others carry one that is deliberately not recovered yet
  (`AllowInternalUnsafe`, `Deprecated`). When the pin advances and a variant
  changes shape, extend or adjust the whitelist rather than matching spanless
  kinds.
- **Item boundaries.** Modern nightlies exclude outer attributes from the
  item's HIR span, so `attribute_within_item` accepts an attribute span that is
  either contained within the item span (older behaviour, and inner attributes)
  or ends at or before the item's start (outer attributes on current
  nightlies). Dummy item spans are treated as vacuously in-bounds.

Unit coverage for both rules lives in
`crates/function_attrs_follow_docs/src/tests/order_detection.rs`
(`parsed_attribute_span_recovers_whitelisted_kinds` and
`attribute_within_item_span_boundaries`).

## Shared async-trait hygiene helpers

The async-trait architecture hygiene lints all query one shared analysis of
async interface families, split across the same two layers as the span-recovery
helpers. ADR 0025 records the representation decisions.

### Async-trait model layer — `whitaker_common::async_trait_hygiene`

The model is generic over its key type `K` and site type `S`, so unit tests use
plain integers while lint crates use compiler types. It reads no compiler
state: an extractor supplies facts and the model derives everything else.

The following table lists the model symbols that lint crates consume.

| Symbol                                                                                                                                                                                                                               | Description                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AsyncTraitFamilyFacts<K, S>`                                                                                                                                                                                                        | The fact set a caller fills in. Command methods are `add_trait`, `add_dyn_use`, `add_supertrait`, `add_boxed_future_alias`, `add_method_shape`, and `add_impl`.                                                                                                                                                                                                                                                                                                                                                         |
| `AsyncTraitFamilyIndex<K, S>`                                                                                                                                                                                                        | The sealed index. Key-ordered queries return borrowed data: `traits`, `dyn_uses`, `supertraits_of`, `dyn_required`, `boxed_future_aliases`, `boxed_future_alias`, `methods_of`, `supertrait_owners`, `impls`, `impl_info`, `impls_of`, `native_sibling_of`, `native_of`, and `adapters_of`. `dyn_use_sites` returns sites in ascending site order; `anomalies` orders by enum variant before fields; `policy` is the borrowed policy. `is_dyn_required` returns `bool` and `impl_counts` returns `ImplCounts` by value. |
| `FamilyNamingPolicy`                                                                                                                                                                                                                 | The suite-level naming policy: the native-sibling prefix and whether siblings may cross modules.                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `FamilyIndexError<K>`                                                                                                                                                                                                                | A caller defect: a duplicate key, a key recorded under two item kinds, or a reference to an unrecorded key.                                                                                                                                                                                                                                                                                                                                                                                                             |
| `TraitInfo`, `ImplInfo`, `AsyncMethodShape`, `BoxedFutureAliasInfo`, `MethodKey`, `MethodDispatch`, `ReturnShape`, `AliasRef`, `SelfTyKind`, `SendBound`, `LifetimeBound`, `ImplCounts`, `SiblingMatch`, `FamilyAnomaly`, `FactKind` | The fact and result value types. Structs have private fields, constructors, and accessors.                                                                                                                                                                                                                                                                                                                                                                                                                              |

### Async-trait adapter layer — `whitaker_lint_core` (feature `dylint-driver`)

`whitaker_lint_core::async_trait_hygiene` supplies the compiler-bound
instantiation and nothing else. It does not traverse HIR; item spans come from
`tcx.def_span`.

| Symbol                     | Description                                                                                                                          |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `LocalItemKey`             | A `#[derive(Ord)]` newtype over `rustc_span::def_id::DefIndex`, with `from_local_def_id`, `local_def_id`, `def_id`, and `def_index`. |
| `HirAsyncTraitFamilyFacts` | `AsyncTraitFamilyFacts<LocalItemKey, Span>`.                                                                                         |
| `HirAsyncTraitFamilyIndex` | `AsyncTraitFamilyIndex<LocalItemKey, Span>`.                                                                                         |

`DefId` and `LocalDefId` deliberately do not implement `Ord`, so keys wrap the
index rather than the id.

### Re-use policy

Build the index at most once per crate per lint pass, then query it. It is
never mutated after construction and never persists beyond the pass.

- New derived fields belong inside `AsyncTraitFamilyFacts::build_with`, so the
  representation invariants keep holding by construction.
- A new fact needs validation for its references, a defect case in
  `common/src/async_trait_hygiene/tests/build_cases.rs`, and a read-back check
  in `build_readback.rs`.
- A lint that receives `Err` must treat it as a Whitaker defect: log it at debug
  level, emit no diagnostics, and never panic.
- The naming policy is suite-level. A per-lint configuration table may filter
  results but must not change the policy.

### Consuming the index in a lint

```rust
use whitaker_lint_core::{HirAsyncTraitFamilyFacts, LocalItemKey};

let mut facts = HirAsyncTraitFamilyFacts::new();
// Populate from HIR in roadmap item 10.1.2.
let index = match facts.build() {
    Ok(index) => index,
    Err(error) => {
        log::debug!("family index build failed: {error}");
        return;
    }
};
if index.is_dyn_required(&key) {
    // Report the finding.
}
```

## Writing an early pass

`string_continuation_style` is the suite's only `EarlyLintPass`. It runs on
rustc's expanded AST, which is the only phase that can see both a literal's
source spelling and its parsed `FormatArgs`. A late (HIR) pass cannot see
`ExprKind::FormatArgs` at all, because format arguments are lowered away, and a
pre-expansion pass cannot see which format arguments are implicit captures. If
a future lint needs either, it needs an early pass, and these constraints come
with it.

### `EarlyContext` has no `TyCtxt`

An early pass receives `&EarlyContext<'_>`, which offers the lint store, the
session, span snippet recovery, and the AST. It has no type information, no
resolved paths, no name resolution, and no HIR. Design the check around the
syntax it can see, or accept that it belongs in a late pass instead. The
adapter in `crates/string_continuation_style/src/driver/` converts AST nodes
into a plain `LiteralFacts` value and hands everything else to
`whitaker_string_literals`, which is rustc-free; that split is what makes the
policy verifiable without a compiler.

### Definite shadowing and glob imports are separate facts

`crates/string_continuation_style/src/driver/shadow.rs` surveys the expanded
crate once and returns `MacroBindings`. Ask it the question rather than reading
a flag: `shadows_builtins` silences the crate, `concat_path` chooses how the
suggestion spells `concat!`, and `admits_format_strings` says whether a format
macro's name can still be trusted. A new source of ambiguity belongs in the
survey, behind one of those three queries. ADR 0019's amendment records the
compiler behaviour they rest on; re-check it on a toolchain bump.

The spelling is a `ConcatPath` passed to `ConcatRewrite::render_as` in
`whitaker_string_literals`. That crate renders the path it is given and does
not decide which one is sound.

### `is_source_literal` is the only trustworthy provenance test for format strings

`FormatArgs::is_source_literal` is true only when the format string was written
in source. A format string produced by `concat!()`, `include_str!()` or another
eager macro is false, and there is no source literal to rewrite. This is the
check that keeps the lint from suggesting a rewrite of `concat!("a", "b")` into
`concat!("a", "b")`.

### Wrapper depth, and why `is_root()` is not enough

`Span::ctxt().is_root()` looks like a provenance test and is not one. A literal
captured by a `$l:literal` matcher reaches a post-expansion pass with a root
syntax context, so a lint that trusted `is_root()` would offer a rewrite that
does not compile. `crates/string_continuation_style/src/driver/depth.rs`
therefore counts *wrapper depth*: the number of enclosing AST containers whose
span is `from_expansion()`. Depth zero means nothing that could have matched
the literal stands between it and the compiler.

A macro may also expand to the captured literal alone, leaving no container at
all. `whitaker_string_literals::macro_arguments` therefore reads the source and
withholds a plain literal written inside a `name!` invocation.

Some containers do not count when an attribute macro the user wrote produced
them: items, blocks and function signatures it wrote back, a statement that
only declares such an item (`#[rstest]` without cases), and an `async` block
with the `let` that binds it (`#[tokio::test]`). Other statements and
expressions a macro generates still count. An attribute macro that demanded a
literal inside a function body it re-emits would not be detected; none is
known, and an attribute that keeps the body's own braces never was.

The count is not maintained by balanced `check_*` hooks. `nightly-2026-05-28`
has no `check_stmt_post`, `check_local`, `check_block`, `check_arm` or
`check_ty` pairing, so the paired hooks alone miss containers. A
`rustc_ast::visit::Visitor` runs from `check_crate`, pushes and pops explicitly
for every container kind, and records the spans of literals that pass into an
`FxHashSet`; the emitting hooks consult membership. Adding a container kind
means adding its visit method to the visitor, not a hook pair.

The counterpart in the pure domain is the rewrite builder, which re-lexes its
own output: a generated `concat!()` must parse back as one expression with the
original fragments before any suggestion is offered.

### Source editability is resolved once, at the compiler boundary

`crates/string_continuation_style/src/driver/edit_policy.rs` decides whether a
literal's file may be rewritten, and it is the only module in the lint that
reads the environment. `SourceEditPolicy::from_env` runs once from
`check_crate`; every later query is `is_editable(&Utf8Path) -> bool`, a pure
function of a path and two fixed directory lists.

Keep it that way. The query used to call `env::current_dir()` and read
`CARGO_TARGET_DIR` for each candidate literal, which made it untestable without
the process environment and gave four different failures one indistinguishable
answer. Resolving the directories first collapses those failures into a single
`Option`, which fails closed: an unresolvable workspace root means no
diagnostic at all, because a missed hint costs the user less than an offered
edit to generated code.

`SourceEditPolicy::new` takes the workspace root and target directory
explicitly and is what the unit tests drive. A relative path is anchored at the
workspace root before the containment test, so `../` segments cannot walk out
of the tree; the default `target` directory stays excluded even when
`CARGO_TARGET_DIR` names somewhere else, so an override never re-admits it.

Adding a new host fact follows the same shape: resolve it in `check_crate` and
pass it down, rather than reading the environment from the per-literal path.

### One definition of "join", shared by the classifier and the gate

`whitaker_string_literals::continuation::joins_only` is the only place that
decides which scanned continuations are joins. Four call sites depend on that
rule agreeing with itself:

- `classification::classify`, which decides whether to offer a rewrite at all;
- `ConcatRewrite::build`, which re-derives the caller's joins from the source
  and rejects the rewrite when they differ;
- the `rewrite/props.rs` property test, which builds an expectation;
- `rewrite/tests.rs`, which builds unit-test expectations.

The gate re-deriving the joins is the reason the rule is shared rather than
repeated. If `build` and `classify` disagreed about what a join is, `build`
would reject the very joins `classify` had just supplied, and every affected
literal would silently fall back to `Ignore`. Tests call the same helper so
that an expectation cannot encode a stale copy of the rule.

The helper is `pub(crate)` and deliberately not part of the public API: it
encodes an internal agreement, not a service this crate offers. Two kinds of
call site are *not* covered and must not be folded in.
`rewrite::source_gate::is_selected_join` tests a single continuation for
join-ness as one clause of a longer predicate, and the Kani harness in
`continuation/kani.rs` counts kinds arithmetically so its loop-free model never
depends on `Iterator` machinery.

### One generator for the continuation property bodies

`whitaker_string_literals::props` (test-only) owns the assembly of the bodies
both property suites generate: `source_piece`, `append_continuation`, and
`body_with_continuations`. The continuation suite checks byte ranges on those
bodies and the rewrite suite decodes them and compares values, so they must
generate the same *shapes* while differing in alphabet. Each suite supplies its
own `ALPHABET` constant; the continuation suite omits the unicodescape and
emoji that only matter once a value is decoded.

Only the assembly is shared, because that is the part that can silently
diverge. A change to how continuations, blank lines, and tabs interleave would
otherwise land in one suite and leave the other green while generating
different bodies. The alphabets are deliberately duplicated rather than
parameterized: they encode which constructs each suite has to reach, and a
single merged alphabet would make both suites pay for the other's inputs.

### Localization and the label spans

The pass emits through the shared `whitaker_common::i18n` helpers so the
message, `.note`, `.help`, `.label` and `.suggestion` all resolve per locale.
Each `join_spans` entry becomes a labelled secondary span. Locale resources
live in `common/locales/<tag>/string_continuation_style.ftl`, and the
`common/tests/i18n_catalogue_parity` gate requires every en-GB attribute to be
present in each other locale. Missing a `.label` would otherwise render English
into a blessed `ui-cy` golden, which then enforces the bug.

### Early-pass maintenance

The crate depends on `rustc_ast` items that are not covered by the ordinary
test suite. Re-run the probe recorded as `EV-M0-transcript` in the 2.4.1
ExecPlan on every toolchain bump, and re-record the transcript. The
load-bearing items are:

- `FormatArgs::span`, which anchors the diagnostic;
- `FormatArgs::is_source_literal`, which decides whether a source literal
  exists at all;
- `FormatArgs::uncooked_fmt_str`, which supplies the literal to scan;
- `FormatArgumentKind::Captured`, which forces the "require continuation"
  decision for implicit captures.

A semantic change in `is_source_literal` is the dangerous one: it turns firing
cases into silence without failing any test, because silence is the lint's
normal output for most code. Only the probe distinguishes "the lint is
correctly quiet" from "the lint stopped seeing anything".

## Writing a pre-expansion pass

`missing_docs_in_test_functions` is the suite's only pre-expansion pass. It
runs over the parsed abstract syntax tree before any macro expands, which is
the only phase that can see a `#[given("...")]` or `#[rstest]` function as the
developer wrote it. A post-expansion early pass sees the wrappers and
descriptors the attribute macro emitted instead. The decision is recorded in
[ADR 0024](adrs/adr-0024-pre-expansion-pass-for-missing-docs-in-test-functions.md).

Declare the pass with `dylint_linting::impl_pre_expansion_lint!`. On the pinned
toolchain that macro expands to `register_pre_expansion_pass`, and Dylint
selects the right registration method for newer compilers itself, so never call
`register_pre_expansion_pass` from suite code by hand.

### The pass is instantiated per module-file run

Rustc runs a pre-expansion pass once for the crate root and once more for every
out-of-line module file as expansion loads it. Dylint's registration closure
builds a fresh pass value for each run. Module-file runs walk only that
module's attributes and items and never call `check_crate` or
`check_crate_post`.

Two consequences follow, and both have bitten code that assumed otherwise:

- Never initialize per-crate state in `check_crate`. A module-file run will not
  have done it. Cache process-wide values in a `OnceLock` instead —
  `missing_docs_in_test_functions` loads its localizer that way.
- Each module file starts with an empty container stack. A `#[path] mod m;`
  declared inside a function body therefore classifies its functions as
  module-level, because the run that loads `m` never walked the enclosing
  function. The limitation is recorded in the users' guide.

### Lint-level scope is narrower than a post-expansion pass

Each run builds its lint-level stack from the command line plus the attributes
it walks. A crate-root `#![allow(missing_docs_in_test_functions)]`, or an allow
on an enclosing inline module, therefore does not reach items in an out-of-line
module file, whereas `-A`/`-D`, `--cap-lints`, and Cargo `[lints]` apply to
every run. Item-level `#[allow]` — including `#![allow]` inside a function body
— is honoured, because rustc pushes the item's attributes before the hook.

`cfg_attr(dylint_lib = ..., allow(...))` is unavailable before expansion, so
the supported suppression is the documented two-attribute workaround. The
fixture `ui/out_of_line_module.rs` records the scoping behaviour and
`ui/item_level_allow.rs` records the workaround.

### Node identifiers are dummy and `cfg` has not run

Before expansion, node identifiers are dummies, `cfg` is unevaluated, and macro
invocations are `MacCall` nodes. A function written inside a `macro_rules!`
body or a `proptest! { ... }` invocation is a token tree, never an item, so it
is never seen. A `#[cfg]`-disabled inline function *is* walked, because the
attribute has not been evaluated, while a `#[cfg]`-disabled `mod x;` file is
never loaded. Both behaviours are recorded by `ui/cfg_gated_functions.rs`.

### The balanced container stack

`missing_docs_in_test_functions` classifies a function by the items enclosing
it. Rustc calls `check_item` before and `check_item_post` after walking every
item, and likewise for impl and trait associated items, with no early exit
between the pair, so a stack that pushes exactly one frame in every pre-hook
and pops exactly one in every post-hook is balanced by construction.

Map *every* item kind to a frame — that is what makes the push unconditional.
Only modules, `impl` blocks, and traits carry a distinguished kind; everything
else, a function included, is `Other`, which is what makes an item nested
inside a body classify as nested.

Never assert on a stack mismatch, because a lint must not abort the user's
build. There is no way to report one either: a Dylint lint is a `cdylib` loaded
under `RTLD_LOCAL`, so its `log` and `tracing` statics are private and any
event it emits is discarded (D-18, ADR 0024). The post-hook therefore pops
without comparing, and its signature carries no expected kind, so it does not
promise a check it cannot perform. The invariant is held by the stack's unit
tests, the tree-oracle property test, and the fixtures whose blessed
diagnostics differ per enclosing container kind.

`ContainerStack::classify` is a pure function of the frames and the function's
syntactic shape. Its property test drives the production stack over the event
sequence rustc would produce for a generated item tree and compares it with a
recursive tree oracle; a unit test that reproduces the stack's own arithmetic
would prove nothing.

### Documentation is classified by attribute shape

Before expansion `#[doc = include_str!("...")]` carries an unexpanded macro
call as its value, so a mapper that asks for the attribute's string value
reports the function as undocumented. Classify by shape: a sugared doc comment,
a `doc` attribute with an `=` value of any expression form, or a `cfg_attr`
whose list contains such an entry. List-form `#[doc(hidden)]` is not
documentation.

Note also that the parser merges a function body's inner attributes into the
function item's own attribute list, so `//!` and `/*! */` written inside a body
arrive as ordinary inner-style attributes on the item and need no special case.

A `cfg_attr` can nest, so the scan recurses through its payload; and both `doc`
and `cfg_attr` must be matched on the whole path, because `clippy::doc` and
`clippy::cfg_attr` are inert tool metadata rather than documentation. The
`doc_hidden_only` fixture carries a case for each, and the nested case is the
one that exercises the recursion: removing the path check makes that function
go silent.

### Doctests in the policy module need hidden `rustc_private` lines

`policy` carries rustc-free logic, but its doctests live inside this crate's
`dylint-driver` feature set, whose `crate-type` requires
`#![feature(rustc_private)]` before a doctest crate can link. Each example
therefore begins with two hidden lines:

```rust
# #![cfg_attr(feature = "dylint-driver", feature(rustc_private))]
# #[cfg(feature = "dylint-driver")] extern crate rustc_driver;
```

Without them `make test-doc` fails with `E0658` on a stable-only doctest crate,
and without the `cfg_attr` guard the same example fails when the feature is
off. Copy the pair verbatim into any new example in the module.

### `--test` UI harnesses

`Test::src_base` runs compiletest over a directory, which suits pre-expansion
fixtures for two reasons: `auxiliary/` is excluded from test collection, so an
out-of-line module file can live there, and a fixture may carry a sibling
support file. Fixtures are compiled with
`--test -Dmissing_docs_in_test_functions` so that silence proves the policy
skipped a function rather than that it warned quietly, with a `ui-no-harness/`
batch that compiles the same sources without `--test`. An example target covers
procedural-attribute macros, because `Test::example` supplies the
dev-dependencies that `Test::src_base` cannot.

### Toolchain-bump checklist

Rustc documents `register_pre_expansion_pass` as softly deprecated, and Dylint
6.3.0 already switches to a renamed registration method for compilers from
2026-06-22. Add `missing_docs_in_test_functions` to the toolchain-bump
checklist: a bump must re-run its UI fixtures and confirm that
`impl_pre_expansion_lint!` still registers a working pass. If the interface is
removed, the exit plan in ADR 0024 applies.

### Re-use policy for the policy module

`missing_docs_in_test_functions::policy` is owned by that crate. Other lints
must not import it: the fact enums name this lint's gates, and a second
consumer would either constrain them or silently share a rule that only looks
similar. Promoting any part of it to a shared crate needs a new decision and an
entry in this guide.

## Shared fingerprint helpers

`common::rstest` exposes two families of pure data model for deterministic
grouping of `rstest` call sites.

### Argument fingerprints

`ArgFingerprint` stores a positional sequence of `ArgAtom` values in call-site
order. Use it to group helper calls that have the same argument shape
regardless of which fixtures are bound at the call site.

```rust
use whitaker_common::{ArgAtom, ArgFingerprint};

let fp = ArgFingerprint::new([
    ArgAtom::fixture_local("db"),
    ArgAtom::const_lit("42"),
    ArgAtom::const_path("crate::defaults::TIMEOUT"),
    ArgAtom::unsupported(), // retained explicitly; never silently dropped
]);

assert_eq!(fp.atoms().len(), 4);
```

`ArgAtom` variants:

| Variant        | Constructor                     | Meaning                         |
| -------------- | ------------------------------- | ------------------------------- |
| `FixtureLocal` | `ArgAtom::fixture_local(name)`  | Fixture-local parameter         |
| `ConstLit`     | `ArgAtom::const_lit(text)`      | Stable literal value            |
| `ConstPath`    | `ArgAtom::const_path(def_path)` | Stable constant path            |
| `Unsupported`  | `ArgAtom::unsupported()`        | Explicit positional placeholder |

### Paragraph fingerprints

`ParagraphFingerprint` stores an ordered sequence of `StmtShape` values. Use
`ParagraphNormalizer` to assign deterministic `LocalSlot` indices (by
first-appearance order) before constructing the fingerprint, so paragraphs with
renamed locals compare equal when they are structurally equivalent.

```rust
use whitaker_common::{
    CalleeShape, ExprShape, LocalSlot, ParagraphFingerprint,
    ParagraphNormalizer, StmtShape,
};

let mut norm = ParagraphNormalizer::new();
let fp = ParagraphFingerprint::new([
    StmtShape::let_binding(ExprShape::call(
        CalleeShape::def_path("crate::load"),
        0,
    )),
    StmtShape::mutable_call(
        Some(norm.local_slot("result")),
        CalleeShape::def_path("crate::prepare"),
    ),
]);
```

`LocalSlot` indices are assigned in first-appearance order and are
deterministic across repeated normalization runs over the same name sequence.

### Test coverage

- **Unit tests** for the pure policy live in `common/src/rstest/tests.rs`.
- **BDD scenarios** live in
  `common/tests/rstest_span_recovery_behaviour.rs` and are driven by
  `common/tests/features/rstest_span_recovery.feature`.
- **Adapter tests** for `span_recovery_frames` and
  `recover_user_editable_hir_span` live in `src/hir/tests.rs`, loaded by
  `src/hir/mod.rs` under `#[cfg(test)]`.
- **Integration tests** for the first consumer are in
  `crates/function_attrs_follow_docs/src/tests/order_detection.rs`.

## Brain trust lint driver boundary

The brain trust lints pass their findings across a two-plane seam: the
compiler-coupled plane that can name `rustc` types, and the pure-SARIF plane
that cannot. [ADR 0015](adrs/adr-0015-brain-trust-lint-driver-interfaces.md)
records the decisions; this section explains how the boundary is enforced in
code and what a contributor must do when touching either side.

### The rule ADR 0015 states

Three crates sit around the seam, and the dependency direction between them is
fixed:

- `whitaker_sarif` is a pure SARIF 2.1.0 model. It must not acquire
  `whitaker-common`, because that crate's `i18n` module cannot be feature-gated
  out and would drag the localization stack into a crate that only needs to
  serialize JSON.
- `whitaker-common` must not acquire `whitaker_sarif`. The rule is symmetric: a
  crate that declines to depend on its sibling says nothing about whether the
  sibling depends on it, so both directions are asserted separately.
- `whitaker_brain_trust_sarif` — the mapping crate — must not name the
  localization stack (`fluent-templates`, `unic-langid`). It legitimately
  depends on `whitaker-common`, whose `whitaker_common::path::FindingLocation`
  is what crosses the seam, but the value it carries is a path and a span, not
  a localized string. `FindingLocation` pairs a `RepoRelativePath` with a
  `SourceSpan`; the span type exists today, and the other two are specified in
  ADR 0015 but not yet implemented. Refer to them by their full module path so
  the reference stays unambiguous once they land.

The mapping crate does not exist yet. ADR 0015 records the interface before any
consumer is implemented, so the guard for it is **dormant rather than absent**:
it activates the moment the crate's manifest appears.

### How the guard is built

The guard lives in `crates/whitaker_sarif/tests/architecture_boundary.rs` and
its toolkit in that directory's `manifest_scan/`. It parses a real `Cargo.toml`
and decides whether one dependency entry names a given package.

A dependency's effective name is not always written in the manifest that
declares it, so resolving it takes three shapes, tried in Cargo's own order:

1. **Inheritance** — `loc = { workspace = true }` takes its identity from the
   root `[workspace.dependencies]` entry for `loc`, including any `package`
   rename. A local `package` written beside `workspace = true` is discarded by
   Cargo and must be discarded by the scan too.
2. **A local rename** — `loc = { package = "serde" }` depends on `serde`.
3. **The key** — a plain entry depends on the package its key names.

The scan visits exactly the three places Cargo reads a dependency: the
manifest's own dependency tables, a root `[workspace.dependencies]` table, and
the body of a `[target.<selector>]` table. It does not match on a table named
`dependencies` anywhere else, because Cargo silently ignores those and
reporting them would fail a manifest that declares no forbidden edge at all.

### Two fail-closed rules

Both exist because the opposite behaviour is silent:

- **An unreadable entry is `Unresolved`, never `Absent`.** An entry inheriting a
  workspace declaration the scan cannot reach might be the forbidden package
  under an innocuous key. The guards treat only `Absent` as a pass, so
  `Unresolved` fails the guard. `is_found()` at an assertion site would be a
  bug: it reports `Unresolved` as clean.
- **A discovery that cannot look is an error, never an absence.**
  `manifest_if_present` returns a `Result`, and `Ok(None)` means every
  candidate was *confirmed* absent. `is_file()` returns `false` for a
  permission denial exactly as it does for a missing file, so an `Option`-only
  answer would let a guard that was refused permission report the same clean
  result as one that looked and found nothing.

Both rules are exercised by mutation as well as by example: deleting the
non-vacuity call from the composed funnel, or folding a refused lookup into
`Ok(false)`, fails a test in this target. When adding a case, check that it
still fails under that edit — a test that passes either way documents nothing.

### Adding a crate to the guard

To bring a new crate under the rule, add it to `architecture_boundary.rs` as a
constant and assert with `assert_no_edge`, which composes the whole path
(non-vacuity, workspace resolution, scan, absence requirement). Do not call
`scan_for` directly at a guard site: the individual steps can be deleted one at
a time, and a guard that skips the floor certifies nothing.

The guard is a test target, so it runs in `make test` and needs no separate
workflow. The crate is not in `dylint.toml`'s `excluded_crates`, so its test
code uses `cap_std` rather than `std::fs`, per the `no_std_fs_operations` lint.

### The `brain_type` driver and its shared core

Roadmap item 6.2.4 implements the first consumer of that boundary. Its two
runnable halves live in different crates on purpose, and both are reused.

**`crates/brain_type`** holds the lint. `src/policy/` is compiler-free and is
what `make test` exercises; `src/driver/` sits behind the `dylint-driver`
feature and is only reached through the Dylint build.

| Module                | Owns                                                         |
| --------------------- | ------------------------------------------------------------ |
| `policy::config`      | the `[brain_type]` table and the resolved settings           |
| `policy::gate`        | the phase-one gate, proved in `verus/brain_type_gate/mod.rs` |
| `policy::report`      | reportability under Decision 3 and escalation selection      |
| `policy::accumulator` | phase-one records and deterministic finalization             |
| `policy::port`        | the `DeepCapture` port phase two implements                  |
| `policy::advice`      | the method cap and the clustering seam                       |
| `policy::render`      | the diagnostic text, Fluent first and shipped prose second   |
| `driver::phase_one`   | subject registration and per-method scalars                  |
| `driver::walker`      | the HIR `DeepCapture` adapter                                |
| `driver::emit`        | `emit_node_span_lint` at the subject's declaration           |

**`whitaker_lint_core`** holds the two shared pieces the next consumers build
on: the compiler-free capture core and the compiler-facing HIR classifier.
Their scope and reuse policy:

- `brain_trust::{events, sinks, nesting}` is the four-sink capture core. It is
  owned by ADR 0015 capture rule 4 and is the only place that applies a
  `CcEvent` to the four builders. `brain_trait` (roadmap 6.3.3) and the Sonar
  model (15.6.1) must consume it rather than writing a second dispatch, because
  item 16.4.1 requires a brain method's complexity to equal the function-level
  score. Permitted call-sites: any brain trust lint, and the Sonar model. It
  must not acquire a `rustc` dependency.
- `hir::sonar` is the HIR-to-`CcEvent` classifier, behind `dylint-driver`. It
  implements the mapping table in
  [the brain trust design](brain-trust-lints-design.md#implementation-decisions-624).
  It is the only place a HIR construct is mapped to a Sonar increment; a
  second mapping would drift from the first, which item 16.4.1 forbids.

Four helpers were lifted into `whitaker_lint_core` so 6.2.4 would not copy them:
`path_exclusion::PathExclusions`, `hir::item_path::crate_anchored_path`,
`hir::cfg_test::is_cfg_test_attribute`, and `hir::async_body::async_fn_body`.
Their former private copies are deleted; a new lint that needs any of them
should call the shared one.

The compiler-facing and compiler-free pieces the two brain-trust drivers share
moved into `whitaker_lint_core` when `brain_trait` (roadmap 6.3.3) needed them;
`brain_type` now consumes them instead of holding its own copies:

- `decomposition::type_shape` and `decomposition::domain` hold the compiler-free
  `TypeShape`, `flatten` and `domain_of`. `brain_type::policy` re-exports them
  so its public API is unchanged. Permitted consumers are the brain-trust lints
  and the Sonar model.
- `hir::written_type` lowers a written `hir::Ty` into `TypeShape`, flattens a
  signature's parameter and written return types, and renders a foreign key
  through `crate_anchored_path`. Permitted call-sites are the brain-trust
  drivers.
- `hir::method_body` owns the shared body walk: one `MethodVisitor` feeding the
  four `brain_trust::MethodSinks` builders through `capture_body`. The caller
  keeps the decision whether to capture; the walk owns only how a node is
  charged, including desugaring scaffolding, boolean-run attribution,
  `let … else` nesting and `async fn` body unwrapping. Permitted call-sites are
  the brain-trust drivers.

Two verification obligations attach to this area, and neither is discharged by
running `make test`:

- **The gate.** `verus/brain_type_gate/mod.rs` proves that an excluded subject
  is never reportable and that no sound gate over phase-one scalars excludes
  more. `make verus-brain-type` runs it and fails unless the verified count
  matches the pinned `BRAIN_TYPE_VERIFIED_COUNT`; `make verus` repeats that
  pinned invocation after its combined run. The proof says nothing about the
  HIR adapter, the sinks, or the advice; those are covered by the policy and UI
  tests.
- **The `brain_trait` gate.** `verus/brain_trait_gate/mod.rs` proves, over an
  independent model of the shipped rules, that a trait the count-only gate
  skips evaluates to `Pass` for every default-method CC sum and that gated
  evaluation equals unconditional evaluation, with boundary lemmas for zero,
  equal and reversed thresholds, an admitted `Pass`, an admitted `Warn`, and
  seeded fault gates. `make verus-brain-trait` runs it with `--no-cheating` and
  fails unless the verified count matches the pinned
  `BRAIN_TRAIT_VERIFIED_COUNT` (14); `make verus` repeats that pinned
  invocation. The proof's scope is the gate predicate over plain values; the
  mirror in `crates/brain_trait/src/policy/gate.rs` is bridged by the `rstest`
  truth table, the boundary table and the property tests. The HIR adapter,
  provenance, CC events, the shipped evaluator and rendering remain executable
  test obligations.
- **The UI lanes.** `crates/brain_type/tests/ui.rs` runs the default lane and
  the `--test` lane inside one top-level `fn ui()`, so both inherit the
  serialized UI group. Adding a second harness would put it back on the base
  timeout, which is why the nextest filter test pins this shape.

### The `brain_trait` driver

Roadmap item 6.3.3 mirrors the `brain_type` layout and reuses the same shared
core. `crates/brain_trait/src/policy/` is compiler-free; `src/driver/` sits
behind `dylint-driver` and is reached only through the Dylint build.

| Module                | Owns                                                                     |
| --------------------- | ------------------------------------------------------------------------ |
| `policy::config`      | the `[brain_trait]` table and resolved settings                          |
| `policy::gate`        | the count-only phase-one gate, proved in `verus/brain_trait_gate/mod.rs` |
| `policy::report`      | reportability, escalation selection and the escalation note data         |
| `policy::port`        | the `DeepCapture` port and the phase-one item record                     |
| `policy::accumulator` | phase-one records and deterministic finalization                         |
| `policy::advice`      | the method cap and the clustering seam                                   |
| `policy::render`      | the primary, notes and help, Fluent first and shipped prose second       |
| `policy::order`       | the deterministic emission key                                           |
| `driver::phase_one`   | trait registration and per-item scalars                                  |
| `driver::walker`      | the HIR `DeepCapture` adapter over trait items                           |
| `driver::emit`        | `emit_node_span_lint` at the trait's declaration                         |

The shared `whitaker_lint_core` helpers listed above are consumed rather than
copied, and the policy-to-adapter seam is the same `DeepCapture` port pattern
the sibling uses. Trait metrics have no cohesion sink, so the port carries only
complexity and the method profile; the shared `MethodSinks` dispatch still
feeds all four builders from one declaration entry point.

**Ownership and reuse.** `whitaker_lint_core::brain_trust`, `hir::sonar`,
`path_exclusion`, `crate_anchored_path`, `is_cfg_test_attribute` and
`async_fn_body` are owned by the shared core and permitted call-sites include
`brain_type`, `brain_trait` and the Sonar model. The `brain_trait` policy
modules are owned by `brain_trait`; their public API is the compiler-free
`policy` module tested by `make test`.

**Warm-up.** The nested UI builds are enrolled in the existing warm-up with the
crate's own features, flags, target and profile, so no UI test pays for a cold
dependency build.

## Paragraph statement I/O model

`whitaker_common::paragraph` is a compiler-free model of the facts a paragraph
lint needs about one statement. It is generic over the local-identifier type so
unit and property tests can instantiate it with `u8`, the Verus sidecar can
mirror it with `Set<int>`, and the HIR adapter can instantiate it with
`rustc_hir::ItemLocalId`.

Use it as follows:

- `StmtIoBuilder` records `define`, `bind_internal`, `read`, `kill`, `modify`,
  and `guard` events for one statement, then `build` either returns a `StmtIo`
  or reports one of `StmtIoError`'s variants. `modify` also records a read, so
  `muts ⊆ uses` holds by construction; `build` reports `DefinedAndUsed`,
  `DefinedAndInternal`, or `ExtraDefinition` in that precedence order, each
  naming the smallest offending local so the verdict does not depend on event
  order.
- `StmtIo` exposes `form`, `defs`, `kills`, `uses`, `muts`, and `guards`.
  A *kill* replaces a local's whole value; it may also read that local, as
  `x = x + 1;` does. A *mutation* keeps part of the old value or exposes it
  mutably, and is tagged with `MutationKind`. A `SimpleLet` fact always has
  exactly its binding in `defs`, because `ExtraDefinition` rejects anything
  else.
- `ParagraphIo::from(&stmt)` lifts one fact; `followed_by` composes two
  paragraphs; `preceded_by` prepends one statement; `summarize` folds a
  sequence from the left. `external_overwrites` reports kills that the
  paragraph does not define, which the single-output check rejects.
- A paragraph's mutation set is complete only for the statements it was built
  from. A mutable capture by an `async` block is recorded in the coroutine
  body's own statements; the enclosing `let` records the capture as a read,
  because rustc reports the capture at the declared local with no use-site
  identifier. A plain closure's capture is also recorded on its enclosing
  statement. A consumer that permits async blocks must therefore not treat the
  enclosing paragraph's mutation set as covering the block's effects; they are
  visible in the block's own paragraph. This is the same rule as the guard
  rule: a nested body is its own paragraph.

Reuse policy:

- Permitted call sites are the `single_binding_paragraph` driver (Lint B), the
  `rstest_paragraph_should_be_fixture` driver (Lint C), and their tests.
- The types are not re-exported at the crate root, so `paragraph::StmtForm`
  cannot be confused with `rstest::StmtShape`.
- Changing `ParagraphIo::followed_by` requires changing the Verus sidecar in
  `verus/paragraph_io_summary.rs` and the executable specification in
  `common/src/paragraph/tests/summary_properties.rs`.

The HIR adapter lives in `crates/single_binding_paragraph/src/stmt_io`. It uses
`rustc_hir_typeck::expr_use_visitor::ExprUseVisitor` through the
`rustc_hir_typeck` workspace proxy. That proxy is the only place the crate
depends on the toolchain's `Delegate` trait and event semantics, so a toolchain
bump must re-check both: the `Delegate` method set (`consume`, `use_cloned`,
`borrow`, `copy`, `mutate`, `bind`, `fake_read`) and the `PlaceBase` /
`BorrowKind` classification.

## Shared environment-gated summary writer

Lint drivers stay diagnostic-silent while their UI harnesses still need to
observe what the pass computed. Use
`append_summary_if_requested(env_key, text)` from
`whitaker_lint_core::testing::summary`: it appends `text` as one line to the
UTF-8 path named by `env_key`, and does nothing when the variable is unset. It
opens the parent directory through a `cap_std` capability.

The file-writing core is `append_summary_to(path, text)`, which takes the path
directly. Tests exercise it without touching the process environment, and the
environment wrapper is covered in a child process whose variable is set at
spawn time, following the repository rule that tests do not mutate the process
environment.

Reuse policy: permitted callers are a lint driver's `check_crate_post` and the
UI harness that sets the variable. Do not copy the writer into a second driver;
add a shared helper instead. The writer rejects a non-UTF-8 path, a path with
no file name, and a path directly inside a filesystem root, because the harness
always supplies a file inside a directory it created.

## Nested-Cargo UI harness overrides

Every lint crate whose UI harness builds its lint library or fixture through
nested Cargo needs its own nextest override in both `[profile.default]` and
`[profile.ci]`, plus an entry in the per-profile tables of
`tests/workflow_contracts/nextest_overrides.py`. The broad `serial-dylint-ui`
filter selects module-prefixed test names and integration binaries named `ui`;
a top-level test in `tests/ui.rs` is reported by its plain name and is not
selected. Without its own override it falls to the base 300-second bound and is
killed mid-build. Give the example harness an example-sized allowance with the
Windows retry policy, and the trybuild contract a compile-contract-sized
allowance with no retries.

`crates/whitaker_lint_core/tests/nextest_ui_filter.rs` pins the effective
allowance and group, so an override that exists but is shadowed by an earlier
clause fails the contract.

## Regression infrastructure

Two recent regression families rely on infrastructure that is easy to miss when
adding coverage or refactoring helpers.

### Async test harness detection

`no_expect_outside_tests` prefers source-level test attributes such as
`#[test]`, `#[rstest]`, and `#[tokio::test]`. In real `rustc --test`
compilations, async wrappers can lose that source-level marker and instead be
represented by a sibling `#[rustc_test_marker = "..."] const ...` descriptor.
The driver therefore falls back to matching that harness descriptor by symbol
name plus source range when direct attribute detection fails.

Keep the regression split aligned with that compiler boundary:

- Source-level attribute-shape coverage belongs in `ui/` fixtures.
- Regressions that need `--test`, example targets, or extra compiler flags
  belong in `crates/no_expect_outside_tests/src/lib_ui_tests.rs`.
- Real async framework regressions should use `examples/` targets when the bug
  depends on the same lowering path external consumers hit.

This separation exists so a proc-macro stub test cannot accidentally mask a
failure in the real harness-descriptor path.

### Test-context ancestry detection

`no_expect_outside_tests` decides whether an `.expect(..)` call sits in test
context by combining a HIR ancestry walk with attribute-shape matching.
`collect_context` traverses the ancestors of the call site, accumulates
`ContextEntry` items for modules, functions, impls, and blocks, and carries a
boolean `has_test_context_ancestry` alongside that list. On each step,
`has_test_ancestry` updates that boolean so the test-only decision can
propagate from outer ancestors into nested helper code. `summarize_context`
then combines the accumulated entries, the propagated boolean, and
`in_test_like_context_with(additional_test_attributes)` to produce the final
`ContextSummary.is_test` result. This pattern matters because user-configured
test markers such as `my_framework::test` must affect the whole ancestry chain,
not just the immediately enclosing function.

- `collect_context` starts at the `.expect(..)` call site and walks outward.
- `has_test_ancestry` returns `true` when any of these hold:
  - a prior ancestor already set `has_test_context_ancestry`
  - the current ancestor carries a `cfg(test)`-style attribute detected by
    `is_cfg_test_attribute`
  - the current ancestor is a function item whose attributes match Whitaker's
    built-in test list or `additional_test_attributes`
- `summarize_context` merges that ancestry flag with the collected
  `ContextEntry` values to derive the final `ContextSummary.is_test` decision.

rustc removes an evaluated `#[cfg(test)]` from the item and leaves a parsed
`cfg_trace` marker (`HirAttributeKind::CfgTrace`, a list of the predicates that
held), so a `#[cfg(test)] mod tests;` declared in another file reaches HIR with
that marker and no unparsed `cfg` attribute. `is_cfg_test_attribute` therefore
reads both forms. `cfg_entry_requires_test` treats a `CfgEntry` as test-only
when it can hold only under `cfg(test)`: the name `test` or `doctest`; an `all`
with such an operand; an `any` whose alternatives all are. `not`, booleans and
other names are not. `is_in_cfg_test_module` in `driver/mod.rs` applies that
check to each module ancestor, which is how helpers and rstest fixtures in a
companion module are recognized without any path-based exemption.
`pass_expect_in_cfg_test_items` keeps `cfg(test)` functions, impls and trait
items recognized as well. The UI fixtures
`pass_expect_in_file_backed_test_helper` and `pass_expect_in_cfg_test_items`
run under the `--test` harness for this reason: without it the `cfg(test)`
items are not compiled at all. The negative example
`fail_expect_in_non_test_module_named_tests` keeps a module merely named
`tests` linting.

Real `rstest` case expansion adds a second `--test` harness shape that the
attribute and direct sibling-descriptor paths do not see. For parameterized
cases, `rustc` lowers the user-written function into ordinary HIR and emits a
same-named sibling module that contains the synthesized harness functions plus
their `const` descriptors. `collect_rstest_companion_test_functions()` —
defined in `crates/whitaker_lint_core/src/hir/rstest_companion.rs` and
re-exported from `hir` — extends the existing
`collect_harness_test_functions()` pass to catch that shape before
`no_expect_outside_tests` evaluates call-site context.

For example, this user-written test:

```rust
#[rstest]
#[case(Some("value"))]
fn accepts_rstest_case(#[case] input: Option<&str>) {
    input.expect("rstest case setup may use expect");
}
```

is represented as a module group shaped like this in the test harness:

```text
parent module
|-- fn accepts_rstest_case(...)
`-- mod accepts_rstest_case
    |-- fn case_1()
    `-- const case_1: test::TestDescAndFn
```

The important relationship is that the original function and the synthesized
module are siblings under the same parent module and share the same name. That
sibling module is the companion module; the parent module contents form the
module group that the helper scans.

This helper is architecturally significant for two reasons:

- It keeps compiler-lowering knowledge in the shared HIR module rather than in
  lint-specific ancestry logic, so other lints can reuse the same test-harness
  discovery rules if they need them later.
- It marks a function either directly, when it still carries a retained
  test-like HIR attribute after expansion, or when a same-named sibling module
  in the same module scope carries recognized rstest synthesis evidence. Empty
  modules, same-named modules containing only unrelated items (including
  unrelated `const` items), and hand-authored `#[test]` modules that lack both
  the marker and expansion provenance are not treated as companions.

Two independent kinds of evidence qualify a sibling module as an rstest
companion:

1. **Explicit marker.** The module declares a `RSTEST_HARNESS_DESCRIPTOR`
   const. The marker is treated as sufficient evidence regardless of the
   module's expansion provenance. A handwritten module can declare it, and
   manual regression fixtures that cannot run the real proc-macro do; the rule
   recognizes the marker rather than proving who emitted it.
2. **Harness pair with expansion provenance.** The module contains the in-module
   `fn` / `const` descriptor pair that `rustc --test` synthesizes, **and** the
   module item itself originates from macro expansion
   (`module_item.span.from_expansion()`). The pair matches when the const has
   the same name and a source-equal span, or when the const is adjacent in the
   item list and the module imports the `test` crate (`extern crate test`,
   including an alias such as `extern crate test as t`).

The provenance guard in the second case is load-bearing. The `--test` harness
emits the same-named, same-span `const` descriptor for **every** `#[test]`
function, so the `fn`/`const` pair on its own is not rstest-specific: a
hand-authored `mod foo { extern crate test as t; #[test] fn bar() {} }` sitting
next to an ordinary `fn foo` has the identical HIR shape and would otherwise
wrongly exempt `fn foo`. The guard is evidence of macro expansion, not proof
that rstest is the macro: `from_expansion()` does not identify which proc-macro
produced the module, so another macro emitting the same layout would also
qualify. The harness-pair heuristic is therefore only trusted for modules that
come from expansion.

The implementation follows these steps:

1. Scan a module item group, starting at the crate root and recursing into
   every child module's own item list.
2. Mark each function that still carries a retained test-like HIR attribute
   after expansion. That direct path does not need a sibling module.
3. For every other function item, look for a differently identified,
   same-named sibling module in the same group.
4. Inspect that sibling module for rstest synthesis evidence before marking the
   original function as test context, applying the two-tier evidence rule above.

That split lets the lint treat rstest companion modules as an extension of the
existing `--test` harness model instead of a separate policy path.

Sibling scoping is structural. The collector compares only items already
collected for one group; it never walks to an enclosing module, the crate root,
or an expansion parent. Consumer lints perform their own upward ancestry walks
when they need call-site context — `no_expect_outside_tests` and
`no_unwrap_or_else_panic` both do — but the companion collector neither needs
nor performs one. The helper previously computed each item's parent with
`hir_get_parent_item` and discarded the result at both call sites; that dead
lookup has been removed.

The shared `collect_harness_test_functions` helper in
`crates/whitaker_lint_core/src/hir/mod.rs` is a separate, flat scan. It matches
functions against consts by distinct HIR ID, equal name, and a `source_equal`
span across all non-associated items in every module. It deliberately checks
neither parent module equality, nor the const item's type, nor module grouping.
That scan visits every free item once to collect candidates, costing `O(I)` for
`I` free items, then matches functions against consts in `O(F × D)` for `F`
candidate functions and `D` candidate consts, with the inner search stopping at
the first match. The total is `O(I + F × D)`.

#### Companion-detection cost and deferred optimization

The companion collector lives in
`crates/whitaker_lint_core/src/hir/rstest_companion.rs`; the shared harness
scanner stays in `mod.rs`. The collector's cost is parameterized per item group
rather than stated as a single per-scope figure. For a group of `n` items
containing `f` functions that reach sibling matching, the attribute scan and
the sibling scan together cost `O(n + f·n)`. Each sibling candidate that
reaches the qualifier pays its own marker scan of `O(m)` and, when the
expansion guard passes, a pair scan of `O(m + p·m)` for `m` candidate items and
`p` functions. Attribute-path processing contributes `A` across the crate and
is analysed separately.

Qualification results are not cached, so one candidate can be qualified
repeatedly when several same-named functions reach it. Recursion repeats both
scans per group. Under a unit-cost model and without a nesting assumption, the
coarse crate-wide bound is `O(N³ + A)` for `N` items. That bound is
deliberately pessimistic and is not a claim about real crates: no hard
module-size cap and no benchmark exist, and the cost is paid once per lint
analysis of a crate, not at program run time.

A lookup map or a per-candidate cache could replace the repeated scans. The
optimization is deferred until a measurement shows it matters. Any future index
must preserve the existential sibling match, the `RSTEST_HARNESS_DESCRIPTOR`
marker rule, the expansion-provenance guard, and the span/adjacency
alternatives that the pair scan accepts. An index that silently narrowed
matching would change which functions are exempt from linting, so behaviour
preservation matters more than the asymptotic improvement.

Issue [#225](https://github.com/leynos/whitaker/issues/225) tracks the
documentation and the dead parent-lookup removal described here; the lookup-map
optimization remains deferred.

### UI test harness helpers (`lib_ui_tests.rs`)

`crates/no_expect_outside_tests/src/lib_ui_tests.rs` provides the
infrastructure for regressions that require compiler flags, example targets, or
external crate dependencies that cannot be expressed with plain `ui/` source
fixtures.

#### Parameter structs

Two structs group the string parameters that describe a single regression run:

- **`ExampleHarnessRun`** — carries `name` (example binary name), `label`
  (used in panic messages), and `rustc_flags`. Use `ExampleHarnessRun::new` for
  the default `--test` flag, or `ExampleHarnessRun::with_flags` to supply a
  custom flag list.
- **`FixtureHarnessRun`** — carries `crate_name`, `directory` (top-level
  directory such as `"examples"` or `"ui"`), `fixture_name`, `label`,
  `rustc_flags`, and `extern_crates` (a list of additional crate names to wire
  as `--extern` dependencies).

#### Harness driver functions

Table: Harness driver functions and responsibilities.

| Function                         | Purpose                                                                                                                                 |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `run_example_under_test_harness` | Runs one example target under the dylint UI test harness using the flags in the `ExampleHarnessRun` spec.                               |
| `run_fixture_under_test_harness` | Prepares a fixture directory, assembles rustc flags (including extern-crate links), and delegates to `run_test_runner`.                 |
| `run_fixture_harness_test`       | End-to-end driver: calls `run_with_runner` and panics with a labelled message on failure. Used by parameterized `#[rstest]` test cases. |

#### Dependency Rust library (`rlib`) resolution

When a regression requires a real external crate (e.g. `tokio`), the harness
must locate the built rlib so it can pass `--extern tokio=…` to the compiler.
`dependency_directory()` finds the parent of the running test binary, and
`dependency_rlib()` scans that directory for `lib<crate>-*.rlib` files,
selecting the most recently built artefact. Ties in modification time are
broken by lexicographic path order for a stable, deterministic result.

Unit tests for this selection logic live in
`crates/no_expect_outside_tests/src/dependency_rlib_tests.rs`, loaded via a
`#[path]` module declaration in `lib_ui_tests.rs`.

#### `camino` dev-dependency

`lib_ui_tests.rs` uses [`camino`](https://docs.rs/camino)'s `Utf8Path` to pass
fixture directory paths to helper functions as UTF-8-guaranteed paths. This
avoids repeated `.to_str().unwrap()` calls on `std::path::Path` throughout the
harness. `camino` is a dev-dependency only; it is not present in the production
library.

### Staged-suite installer shortcut

Installer behavioural tests occasionally need the suite staging path without
recursively rebuilding the workspace from inside `nextest`. The debug-only
helper in `installer/src/staged_suite.rs` provides that shortcut.

- Behavioural tests opt in with `WHITAKER_INSTALLER_TEST_STAGE_SUITE=1`.
- The helper only activates for an exact suite-only request
  (`whitaker_suite` and nothing else).
- The helper returns `Ok(None)` in release binaries before reading the
  environment variable, so production installers never stage the placeholder
  artefact.

Use this hook only for installer orchestration tests. Release validation,
prebuilt-download coverage, and user-facing installation flows must continue to
exercise the real build or download paths.

### Fixture Clippy snapshots for installer tests

An installation now provisions the Clippy snapshot before any workspace or
library work, and the published snapshot is the full Clippy history.
Integration tests therefore install a small, real snapshot instead:

- `whitaker_installer::test_utils::SnapshotFixture` (behind `test-support`)
  commits two rustups to a local repository, bundles it with a `.sha256`
  sidecar, and writes a manifest pinning it. `configure(&mut Command)` points
  an installer child process at it; `install(root)` installs it in process.
- Debug installer binaries read that manifest from
  `WHITAKER_INSTALLER_TEST_CLIPPY_SNAPSHOT_MANIFEST`
  (`test_support::TEST_CLIPPY_SNAPSHOT_MANIFEST_ENV`) in place of the embedded
  one. Release binaries ignore the variable.

The fixture replaces only the manifest and the bundle: download-free
installation, every integrity check, and Dylint's selection all run for real. A
test that runs the installer with the real data directory must also redirect
that directory, because the installation records `bootstrap.json` and
`installed_lint_paths.json` there. On Linux, setting `XDG_DATA_HOME` to a
temporary directory does that. Windows and macOS resolve the data directory
from a platform API that ignores `XDG_DATA_HOME`, so a test that drives the
binary cannot rely on it. `SystemBaseDirs` honours an absolute
`WHITAKER_INSTALLER_TEST_DATA_HOME` (`test_support::TEST_DATA_HOME_ENV`) in
debug builds instead, which keeps the record inside the test's temporary tree
on every platform; release builds ignore the variable. A test that needs the
directories in process can inject its own `BaseDirs` implementation rather than
setting the variable. `installer/tests/bootstrap_run.rs` exercises
`whitaker-installer run` the same way against a stub `cargo`, covering cold and
warm runs, concurrent cold runs, relocation, overwritten variables, exit-status
preservation, and each refusal.

The executable directory has the same limit: Windows derives it from the home
directory in the profile known folder, so `HOME` and `XDG_BIN_HOME` do not move
it. `SystemBaseDirs` honours an absolute
`WHITAKER_INSTALLER_TEST_EXECUTABLE_HOME`
(`test_support::TEST_EXECUTABLE_HOME_ENV`) in debug builds, taking precedence
over `XDG_BIN_HOME`, so a test that asserts on the bin root inspects the
directory the child resolved rather than a temporary directory the child never
used. Release builds ignore it. Both overrides are compiled out of release
builds, so a release-profile test binary cannot isolate a child and must refuse
to spawn one; `tests/root_install_fixture` exposes
`child_isolation_is_available()` for that decision.

A redirected `HOME` also hides the host's toolchains, because Cargo and rustup
find their own homes through it. A child that reaches either then installs the
pinned toolchain, about 1 GB, into the temporary home. With `sccache` as the
compiler wrapper it installs `stable` as well, because `sccache` runs
`rustc +stable` to find out whether `rustc` is a rustup proxy. A fixture whose
child can reach rustup calls `pass_host_homes` in `tests/host_home` and names
only the homes the child needs. The function also points rustup's downloads at
a closed local port, because the child now shares the user's own toolchains: no
test can download a toolchain or a component into them. Removing one is not
blocked, so a test must never do it. The root install test needs `rust-src`,
`rustc-dev` and `llvm-tools-preview`; when one is missing, it fails and names
the `rustup` command that adds it.

### Test environment injection

Installer tests do not change the process environment. They inject it:

- `SystemBaseDirs` reads its directory overrides once through a lookup, and
  tests build it with a map instead of setting `XDG_*` variables.
- `CommandExecutor::env_var` is the environment an executor resolves commands
  in. Dependency discovery reads `PATH` (and `PATHEXT` on Windows) through it.
  `StubExecutor::with_env_var` fixes a value, and `FakePath` or
  `with_fake_path` stage the fake directories to name in it.
- Policy readers split into a reader and a pure decision (for example
  `InstallArgs::forbids_source_fallback_given` and `stage_suite_when`), and
  tests call the decision with the value they want.
- A variable that only a whole process can carry, such as an inherited
  `GIT_DIR`, is tested with `test_utils::run_in_child`. The test re-runs itself
  in a child process whose environment the parent sets with `Command::env`.
  Pass the test's own libtest name; the child must print its completion line,
  so a wrong name fails instead of passing vacuously. The child re-runs the
  whole test, so it rebuilds any fixture the parent built: when the child must
  use the parent's fixture, pass its path (and any expected value) through the
  child's environment, as the Dylint-selection tests do with
  `DYLINT_CLIPPY_REPO`. `run_in_child` also re-enters `#[ignore]`d tests.

### Retired environment helpers

The `temp_env`-based helpers that `whitaker_common::test_support` once offered
(`env_test_guard`, `with_env_var`, `with_env_var_removed`, `with_env_vars`,
`with_env_vars_selected`, and `with_locale`) are deleted, together with the
workspace's `temp-env` and `parking_lot` dependencies. They serialized tests
that mutated the process environment; no test does that now, and the Clippy
`disallowed-methods` list rejects `std::env::set_var`, `remove_var`, and
`set_current_dir`. Use the injection patterns above, `Command::env` for a
process the test spawns, and `run_in_child` (also for UI runs) for a variable a
whole process must carry. The installer's `staged_suite` tests pass the switch
value to `stage_suite_when`, and `tempfile` provides isolated target
directories.

The one accepted exception is the vendored upstream `dylint_testing`: its
initializer sets `DYLINT_LIBS` and `CLIPPY_DISABLE_DOCS_LINKS`, and its runner
sets and restores `DYLINT_TOML` around a UI run that calls `Test::dylint_toml`.
Compiletest reads these in-process, the runner mutex serializes only harness
runs, and the writes are not thread-safe against unrelated readers, so no other
test may rely on or add such writes.

#### Shared UI harness environment overrides

UI harness tests do not change their own process environment. The compiler and
the lint driver read variables such as `DYLINT_LOCALE` from the process, and
`compiletest` has no way to pass them, so a test that needs one re-runs itself
in a child process whose environment is set at spawn time:
`whitaker_common::test_support::run_in_child(test_path, &[(name, Some(value))],
body)`
(`None` removes the variable), with
`child_test_path(module_path!(), "fn_name")` building the libtest name of the
calling test. The child runs `body` and returns `ChildRole::Child`, so the test
returns normally and drops what it built; the parent checks that the child
passed and returns `ChildRole::Parent`, which is where it reads anything the
child produced (the rstest-helper summary file is read this way, and its child
returns early). Call it at the start of the test, before taking any lock the
child needs. For the locale case,
`whitaker_lint_core::run_ui_tests!(dir, test = "fn_name", locale = Some("cy"))`
is the shorthand and `run_in_locale_child` serves harnesses that build their own
`Test`. A test that needs a variable for a process it spawns itself passes it
with `Command::env`.

`whitaker_lint_core::testing::ui::run_with_runner` does not touch the
environment: it preserves `RUSTC_WRAPPER` so nested Cargo builds retain
compiler admission, and the workspace's patched `dylint_testing` recognizes
wrapped `rustc` commands when recovering example flags. The vendored crate is a
workspace member so Clippy checks its parser, but its `deny_warnings` feature
changes UI fixture diagnostics and must not be enabled for the ordinary
all-features test run. `make test` therefore excludes it from Nextest and runs
its command-decoding unit tests separately with default features disabled. The
decoder parses Cargo's quoted command line and selects the compiler arguments
after any wrapper chain; do not clear the configured wrappers. The helper
`rustc_invocation` applies the `Running` regex itself, so its call site must
pass Cargo's whole line, never the regex's capture; the 6.3.0 rebase broke
every example UI test exactly that way, and a regression case now pins the
contract. The harness's own library build gets
`DYLINT_LINK_ENABLE_COPY_LIBRARY=1` through `Command::envs` when the process
does not set it, and the vendored `initialize` (`build_env`) treats the
toolchain-qualified library as prepared without touching the environment: since
Dylint 6.3.0, `dylint_libs` otherwise copies the default-feature rebuild of
`lib<crate>.so`, an empty `cdylib` for every Whitaker lint crate, over the
library the harness built with `dylint-driver`, and the UI test fails with
``could not find `dylint_version` ``. `initialize` computes the qualified
library's path itself unless the caller set the flag to `0`. On Windows both
builds also receive `VCPKG_ROOT` as `C:\vcpkg` when that directory exists and
the variable is otherwise absent. A value the caller or CI already supplied is
never replaced.

Example targets are run with `dylint_testing::ui::Test::example`. The workspace
patches `dylint_testing`, and the patched decoder tolerates a wrapper chain (see
[Example-target staging](#example-target-staging)).

#### Example-target staging

Use `dylint_testing::ui::Test::example(crate_name, example)` for example-based
UI tests. It rebuilds the example with `cargo rustc` under a process-unique
`-C metadata` value, recovers the `--extern`, `-L`, and `--edition` flags from
the resulting compiler invocation, and stages the source with its `.stderr`,
`.stdout`, and `.fixed` expectation files:

```rust
let mut test = Test::example(crate_name, "pass_in_test_harness");
test.rustc_flags(["--test"]);
test.run();
```

`dylint_testing` is vendored and patched, so do not assume upstream's decoder.
Two properties matter here.

First, the rebuild uses compiler metadata rather than deleting
`target/debug/examples` first. Deletion forced a recompile under Cargo's legacy
layout, but Cargo can now restore a removed example from its cached build
artefact without invoking `rustc`, leaving the decoder with nothing to parse. A
stale-deletion approach therefore fails intermittently rather than loudly.

Second, `rustc_invocation` parses Cargo's quoted command line with `shlex` and
takes the arguments after the *last* `rustc` before `--crate-name`, so a
configured wrapper — `sccache` in CI, or a compile-admission wrapper on a
shared development host — is skipped rather than mistaken for the compiler.
Never clear `RUSTC_WRAPPER` to work around a parsing failure: a wrapper set
through `build.rustc-wrapper` in Cargo configuration survives environment
clearing, and removing it would bypass the caching or admission control it
exists to provide. Never parse Cargo output in a lint crate's harness either;
`Test::example` is the single owner of example-flag recovery.

Spaced dependency paths cross `compiletest` as response files. `compiletest`
0.11.2 accepts the extra flags only as one `target_rustcflags` string and
splits it on literal spaces in `runtest.rs::split_maybe_args`; quoting is not
interpreted because no shell is involved. During `run_tests`,
`vendor/dylint_testing/src/argfile.rs` therefore rewrites only arguments that
contain a literal space as `@<space-free-directory>/<n>.rsp` tokens, each file
holding one argument plus a trailing line feed. The regression
`example::spaced_paths::compiles_example_from_spaced_dependency_paths` builds a
disposable workspace under a spaced `tempfile` directory (`spaced dep`,
`spaced transitive`, `target dir`) and drives it through wrapper decoding, flag
selection, and the real `compiletest` subprocess. The test installs a small
recorder as the `compiletest` driver; the recorder logs the argv it will run,
expanding `@` response files exactly as rustc does, and then invokes the real
rustc. `assert_reaches_compiler` therefore checks the recorded `--extern` and
`-L` pairs against the exact recovered values. Successful compilation is
separate evidence that the fixture builds; on its own it does not show which
argument boundaries reached the compiler. The test also asserts that both
dependency artefacts exist. Run the vendored tests, including that regression,
with:

```sh
RUSTFLAGS="-C prefer-dynamic -Z force-unstable-if-unmarked -D warnings" \
  cargo test -p dylint_testing --lib --no-default-features
```

The fixture build clears inherited `RUSTFLAGS`. `make test` compiles this crate
with `-Z force-unstable-if-unmarked`, which a fixture's nested `cargo rustc`
would inherit; its dependencies would then be marked unstable, and the example,
compiled by `compiletest` as a separate crate, would fail to load them at
`E0658`. This is the interaction `test-doc` already documents for doctests.

A transported argument that contains a line feed, ends with a carriage return,
or starts with `@` is rejected rather than rewritten, because rustc would give
it a different meaning inside a response file. A writable working directory is
required only when at least one argument contains a space.

A UI test that must contain a runner panic uses `run_test_runner()`, which
catches it and labels it with the fixture name.

Example-based UI tests in `rstest_helper_should_be_fixture` use a cross-process
lock under the canonical effective Cargo target directory. Resolution prefers
Cargo's `.rustc_info.json` marker, then an absolute `CARGO_TARGET_DIR`, then
the executable's profile directory; relative overrides are ignored. The lock
lives inside the resolved target, so different `TMPDIR` values cannot split
locks for a shared target. Worktrees sharing a target directory share one lock
and serialize; independent target directories use separate locks. A sidecar
advisory lock serializes ownership changes, and an owner-liveness lock prevents
reclaiming a live owner. Missing lock paths count as released during cleanup;
owner tokens prevent an old holder from deleting a successor. A lock directory
becomes eligible for stale recovery once it is older than five minutes, and
acquisition waits up to 25 minutes before returning a timeout — longer than the
stale window, so an abandoned lock is reclaimed rather than timing out a
waiter. The 25 minutes are the expected hold time, not a second stale window:
an owner compiles an example through nested Cargo while holding the lock, and
what a healthy owner can spend on that build is set by the nextest override
covering it — 75 minutes for the two harnesses that take the lock, 120 for the
`trybuild` fixture, and 30 for the test that calls `acquire()` directly — so a
six-minute bound reported a healthy owner as a timeout. The wait bound has to
stay under each of those ceilings, or it could never fire. The tests supply
their own limits rather than inheriting this one. The
[timeout policy](#test-timeouts-four-tiers-outermost-last) explains the other
bounds.

### Configuration constant patterns

Lint crates that expose configurable thresholds or defaults should centralize
the default value as a public constant. This prevents drift between code,
tests, configuration files, and documentation.

**Pattern:** Define a public constant in the analysis module and reference it
from `Settings::default()`, configuration parsing tests, and documentation.

**Example** (`bumpy_road_function`):

```rust
// src/analysis.rs
pub const DEFAULT_THRESHOLD: f64 = 2.5;

impl Default for Settings {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            // ... other fields
        }
    }
}
```

Add a regression test that validates the UI test configuration matches the
constant:

```rust
// tests/analysis_behaviour.rs
#[test]
fn ui_dylint_toml_threshold_matches_default() {
    let toml_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("ui/dylint.toml");
    let contents = fs::read_to_string(&toml_path)
        .expect("ui/dylint.toml should exist");
    let parsed: toml::Value = toml::from_str(&contents)
        .expect("ui/dylint.toml should parse");

    let threshold = parsed
        .get("bumpy_road_function")
        .and_then(|t| t.get("threshold"))
        .and_then(toml::Value::as_float)
        .expect("bumpy_road_function.threshold should be a float");

    assert_eq!(
        threshold, DEFAULT_THRESHOLD,
        "ui/dylint.toml threshold must match DEFAULT_THRESHOLD constant"
    );
}
```

### Nextest filter validation

When adding nextest test-group filters (e.g., for serializing UI tests), add a
regression test that verifies the filter expression captures all intended test
binaries.

**Pattern:** Create a test that parses the nextest config and evaluates the
filter expression against concrete test identities. Do not search the filter
text for a package or binary name: a substring search cannot tell "this clause
matches the test" from "this clause matches a different test with the same name
in another package", and it passes for a negated clause too. The evaluator
lives in `crates/whitaker_lint_core/tests/nextest_ui_filter/filter_model.rs`,
beside the guards that use it. The config loading and override resolution —
`load_nextest_config`, `effective_overrides`, `governing_override`, and friends
— live alongside in
`crates/whitaker_lint_core/tests/nextest_ui_filter/config.rs`, so the guards
resolve a setting the way nextest does: from the *first* matching override that
configures it, walking the selected profile and then `default`. Guards that pin
a *build-sized* allowance or its serializing group, as opposed to the filter's
reach, live in
`crates/whitaker_lint_core/tests/nextest_ui_filter/build_allowances.rs`; keep a
guard there rather than in the root file once it needs more than four inputs,
since `rstest` expands every `#[case]` column into a function argument and
Clippy's argument threshold is four.

**Failure policy: the config helpers panic, and that is deliberate.** The
helpers in `config.rs` report a configuration defect by panicking at the
offending override. This is deliberately *not* uniform across the guard suite,
and the distinction is worth keeping: `filter_model.rs` models the filter
grammar and returns `Result<bool, FilterError>` from
`FilterExpression::selects`, because a caller there has something to decide —
an expression the model does not implement must be answered by extending the
model, and the error carries that judgement. `config.rs` has no equivalent
caller. Its helpers exist to resolve `.config/nextest.toml` and fail the guard,
and an unreadable or malformed file *is* the drift they exist to detect. So
`governing_override` converts the `FilterError` it receives into a panic: it
has no basis to decide what an unparsable clause means, and the natural mistake
on a `Result` path — a `?` in a test returning `()`, a guard that skips its
assertion on the error path — turns the guard's own failure into a silent pass,
which is the opposite of what it is for. The general workspace rule in
`AGENTS.md` prefers semantic error enums for callers that inspect, retry, or
map an error; that scope does not reach these resolvers. This is a recorded
exception, not an oversight: `load_nextest_config`, `filter_of` and
`governing_override` each carry a `# Panics` section naming the condition, and
the worked example below uses the same panic style.

**Example** (`crates/whitaker_lint_core/tests/nextest_ui_filter.rs`):

```rust
#[rstest]
#[case::default(ProfileName("default"))]
#[case::ci(ProfileName("ci"))]
fn serial_dylint_ui_filter_captures_integration_ui_binaries(
    nextest_config: Value,
    #[case] profile: ProfileName<'_>,
) {
    let filter = filter_of(broad_override(&nextest_config, profile))
        .unwrap_or_else(|| panic!("profile.{}: broad override should filter", profile.0));

    assert!(
        filter
            .selects(INTEGRATION_UI)
            .unwrap_or_else(|error| panic!("profile.{}: {error}", profile.0)),
        "profile.{}: the {SERIAL_UI_GROUP} filter must select an integration binary named `ui` \
         whose top-level test is also named `ui`; found filter: {}",
        profile.0,
        filter.0
    );
}
```

Three properties of that example are worth copying. Both profiles are covered
because `profile.ci` is what the Windows lane runs, and both profiles declare
the clause. The filter is *evaluated*, not searched: `selects` answers whether
a specific identity is captured, which is the question the configuration exists
to answer. And it returns a `Result`, so the `unwrap_or_else` is not
decoration: a clause the model cannot parse is reported with that clause in the
message, rather than being flattened into a bare `false` that reads exactly
like a correct negative.

This pattern prevents CI flakes where a new UI test is excluded from
serialization due to an incomplete filter expression.

`tests/workflow_contracts/nextest_overrides.py` holds those overrides and test
groups as data, so the Python contracts and the Rust guards read one source
instead of restating the values. It composes the shared 75-minute build-sized
allowances from `tests/workflow_contracts/nextest_lanes.py` into each profile,
and records the compile-contract identities a filter can only be pinned against
once the defining crate is known. Its values must agree with
`.config/nextest.toml` and with the guards in
`crates/whitaker_lint_core/tests/nextest_ui_filter/build_allowances.rs`;
changing one without the others fails `make test-workflow-contracts` or the
Rust guard.

## Using whitaker-installer

The `whitaker-installer` command-line interface (CLI) builds, links, and stages
Dylint lint libraries for local development. This avoids rebuilding from source
on each `cargo dylint` invocation.

### Basic usage

From the workspace root:

```sh
cargo run --release -p whitaker-installer
```

Or install it globally:

```sh
cargo install --path installer
whitaker-installer
```

By default, this builds the aggregated suite and stages it to a
platform-specific directory:

- Linux: `~/.local/share/dylint/lib/<toolchain>/release`
- macOS: `~/Library/Application Support/dylint/lib/<toolchain>/release`
- Windows: `%LOCALAPPDATA%\dylint\lib\<toolchain>\release`

When a prebuilt artefact is available, the installer extracts it to the
Whitaker data directory keyed by toolchain and target:

- Linux:
  `~/.local/share/whitaker/lints/<toolchain>/<target>/lib`
- macOS:
  `~/Library/Application Support/whitaker/lints/<toolchain>/<target>/lib`
- Windows:
  `%LOCALAPPDATA%\whitaker\lints\<toolchain>\<target>\lib`

The private `installer/src/tracing_config.rs` formatter belongs only to CLI
startup and its colocated tests; other modules must emit events rather than
reuse or initialize this subscriber. It sends diagnostics to stderr, enables
errors in quiet mode, warnings by default, and debug events when verbosity is
positive, with ANSI escapes disabled. Tests capture formatted events with a
thread-scoped subscriber and verify stderr routing in an isolated subprocess.

### Configuration options

- `-t, --target-dir DIR` — Staging directory for built libraries
- `-l, --lint NAME` — Build specific lint (repeatable)
- `--individual-lints` — Build individual crates instead of the suite
- `--experimental` — Build with every experimental lint enabled by default. In
  suite mode this builds `whitaker_suite` from source with the
  `experimental-enable-all` feature (or, for an older pinned suite, the
  per-lint features it declares); in `--individual-lints` mode it adds crates
  from `EXPERIMENTAL_LINT_CRATES`. Every suite already contains the
  experimental lints; a repository otherwise opts in per lint in `dylint.toml`.
- `--toolchain TOOLCHAIN` — Override the detected toolchain
- `--cranelift` — Install `rustc-codegen-cranelift` for the selected toolchain
- `-j, --jobs N` — Number of parallel build jobs
- `--dry-run` — Show what would be done without running
- `-v, --verbose` — Increase output verbosity (repeatable)
- `-q, --quiet` — Suppress output except errors
- `--skip-deps` — Skip `cargo-dylint`/`dylint-link` installation check
- `--skip-wrapper` — Skip wrapper script generation
- `--no-update` — Don't update existing repository clone
- `--suite-version REF` (alias `--suite-ref`) — Build the suite from a
  validated tag, branch or commit reference rather than the default branch tip

### Using installed lints

Run the lints through the installed bootstrap, which supplies all three Dylint
variables for each run and serializes the first driver build:

```sh
whitaker --all                      # or: whitaker-installer run -- --all
```

Plain `cargo dylint` with only `DYLINT_LIBRARY_PATH` set does not use the
bootstrap: Dylint would try to clone public Clippy to build its driver. To run
`cargo dylint` directly, install with `--skip-wrapper` and apply the
`DYLINT_LIBRARY_PATH`, `DYLINT_CLIPPY_REPO`, and `DYLINT_DRIVER_PATH` exports
it prints. Nothing serializes the first driver build in that case, so let one
`cargo dylint` run finish before starting others, and nothing re-verifies the
snapshot after a rebuild; prefer `whitaker-installer run` where possible.

Workspace metadata can still point at the pre-built libraries, but the run
still needs the bootstrap variables, so invoke it through `whitaker`:

```toml
[workspace.metadata.dylint]
libraries = [
  { path = "/home/user/.local/share/whitaker/lints/nightly-2025-01-15/x86_64-unknown-linux-gnu/lib" }
]
```

### Root `whitaker` CLI boundary

The root package owns the `whitaker` command. Its application policy is kept in
`src/cli/`, ports are declared in `src/ports/mod.rs` and `src/ports/check/`,
and system-backed adapters live in `src/adapters/`. The CLI decides which
operation to run and when; `whitaker-installer` owns how dependency
installation and lint staging work. Keep filesystem discovery and installer
orchestration behind those ports so the routing and exit policy can be tested
without invoking system tools.

`src/adapters/services.rs` holds `SystemServices`, the root CLI's composition
root. It snapshots `PATH`, `DYLINT_LIBRARY_PATH` and `CI` when it is built, and
every port method reads those values from the snapshot. Read the environment
per service call and one `whitaker check` invocation can see two different
environments: it may ask readiness, repair, and ask readiness again. Helpers
below the composition root take the values they need as parameters —
`active_library_path` receives the explicit `DYLINT_LIBRARY_PATH`, and the
`check` readiness helpers receive the caller's `PATH` — so a test can drive
each with a value it chose rather than by mutating the process environment.
Note that `Default` is handwritten to delegate to `new`; a derived one would
leave every snapshot `None` and silently drop the Windows `PATH` adjustment the
bootstrap performs.

The snapshot changed the type's shape, and `whitaker` is published on
crates.io: 0.3.0 exported a unit struct whose `new` was `const`, and 0.4.0
exports a struct with private fields and a run-time `new`. Treat
`SystemServices`' construction as public surface. A further change to how it is
built belongs in the release's migration guide beside the code change, not only
in this guide.

`installer/src/main.rs` remains the small composition root for
`whitaker-installer`. Shared installation behaviour lives in
`installer/src/orchestration/mod.rs`; the root CLI calls
`run_install_for_whitaker` so it does not create a `whitaker` wrapper that
would overwrite the executable. The legacy installer continues using `run`,
which retains its existing wrapper policy. Installed-lint scanning is shared
through `whitaker_installer::list::collect_installed`, while each executable
chooses its own presentation.

The root CLI tests are split by contract: unit tests cover pure routing and
exit policy, the BDD feature exercises process behaviour, and
`tests/property_arg_parity.rs` checks root/installer option parity. Keep
`#[gtest]` before `#[rstest]` when combining the macros; reversing them makes
the parameterized test register twice. The Kani harnesses in
`src/cli/dispatch.rs` cover bounded routing totality, disjointness, and class
reachability. The Verus sidecar is `verus/whitaker_cli_dispatch.rs`; its
unbounded routing claim and verifier outcome are recorded in the ExecPlan.

#### The `check` boundary

`CheckServices` in `src/ports/check/mod.rs` is the port `whitaker check`
consumes, re-exported through `whitaker::ports`. It declares four queries and
commands:

- `approve_readiness()` returns `CheckPrepared` or a typed
  `CheckPreflightError`. The prepared value is either the `LibraryRoute` that
  approved a bootstrap installation's library path, or the library path of a
  user-managed suite; the command never inspects which. The concrete
  `PreparedRun` is not part of the port: the adapter keeps it in
  `src/adapters/check/approval.rs` and `check_run` takes it back, so a port
  value that has already been run has no approval left to run with.

  Each answer also carries an `ApprovalId`, which is the rule that binds a
  value to its own preflight, on both routes. The adapter numbers every answer
  it gives — bootstrap or direct — and records the run under the newest number.
  `check_run` consumes the held run only when the number the value carries is
  the number held, so a value produced by an earlier preflight cannot run
  against a later one's installation. A run with no held approval, or with a
  stale number, is `CheckRunError::Unapproved`. One preflight per run is
  therefore an enforced precondition, not a convention: ask readiness again
  before every run.
- `library_path_is_user_managed()` reports whether the adapter's library mode
  came from the user. The command turns that answer and `--no-install` into a
  `Policy` with `policy_for` in `src/cli/check/policy.rs`, so the truth table
  is a pure function and the command reads no environment of its own.
- `repair(verbosity, stderr)` provisions a missing or incomplete installation
  under the installation lock and returns a `CheckRepairError` classified as
  install, lock, data-directory or host. `verbosity` is `RepairVerbosity`, a
  port value carrying only `quiet` and `verbosity`; the binary's own
  `DiagnosticSettings` stays in `src/diagnostics.rs`, so the port does not name
  the `tracing` installation it configures.
- `check_run(prepared, args, stderr)` runs Dylint and returns its status.

**Read, write or spawn.** Each method is one of the three, and the distinction
is what the signature promises:

- `approve_readiness` reads the installation and spawns
  `cargo dylint --version`, then writes the approval store. It is a query for
  the caller but a command for the adapter: the store it advances is what makes
  a value single-use, so the flow calls it immediately before each run rather
  than once per invocation.
- `library_path_is_user_managed` reads the snapshot only. It spawns nothing and
  writes nothing.
- `repair` writes: it installs under the lock, and it spawns the installer. It
  reads first, under that lock, so a concurrent repair cannot install twice.
- `check_run` reads the approval store, consumes the approval, and spawns the
  child. The approval is spent before the child is named, so a refused value
  cannot start Dylint even once.

**Boundary types.** These cross the port: `CheckPrepared`, `ApprovalId`,
`LibraryRoute`, `DirectLibraryPath`, `RepairVerbosity`, `CheckOutcome`,
`RepairableReason`, `HostFault`, `Preflight`, `PreflightFailure` and
`Decision`. These stay in the command layer: `DiagnosticSettings`, `CheckArgs`,
`Policy`, the reason keys and exit codes, and every localizable sentence in
`src/cli/check/messages.rs`. `BootstrapFault`'s `Display` text states the fact
only — no `whitaker install` advice — because the advice is a CLI message, not
a property of the fault.

**Dependency direction.** `src/ports/` is the boundary: it must not name
`crate::cli` or `crate::adapters`, and `src/adapters/` must not name
`crate::cli`. The shared vocabulary — `RepairableReason`, `HostFault`,
`Preflight`, `PreflightFailure`, `Decision` and the classification functions —
lives in `src/ports/classify.rs`, and both the command layer and the adapters
import it through `crate::ports`. Concrete telemetry (`Clock`,
`MonotonicClock`, the `observe_*` wrappers and the `record_*` functions) stays
in `src/adapters/check/telemetry.rs`, because it is an implementation rather
than a contract.

`src/library_path/` is a leaf of pure rules: it must not name `ports`, `cli` or
`adapters`, and the port layer must not name it. The value a direct run carries
is `DirectLibraryPath` in `src/ports/direct_path.rs`, and the adapter is the
only place that records a classification into one, because naming the port's
error vocabulary inside the rules would invert the arrow.

`tests/workflow_contracts/port_dependency_test.py` rejects an import that
points any of those arrows the wrong way, and pins the single
`DirectLibraryPath::from_approved` call site to
`src/adapters/check/preflight.rs`. It resolves `crate::` paths, grouped
branches, and relative paths alike: `use super::ports::CheckOutcome;` in
`src/library_path/mod.rs` reaches the port layer, while `super::super::ports` in
`src/adapters/check/preflight.rs` reaches `adapters::ports` and does not, so
each relative path is resolved against the file's own module. Rust permits
these cycles inside one crate, so the tree is what the guard reads.

**Re-use policy.** Only `check` consumes `CheckServices` today. A later
`doctor` may consume the preflight query, which is a readiness check rather
than a pure read: it inspects the installation and queries Cargo with
`cargo dylint --version`, without repairing anything or creating a driver slot.
An adapter composes installer queries and must not install, except through
`repair`, which the command reaches only when the policy allows it and which
the adapter runs under `with_install_lock`.

**Streams.** The port has no standard-output handle. `repair` receives a
standard-error writer, and the adapter hands `run_install_for_whitaker` a fresh
`std::io::stderr()` for the parameter the installer would otherwise treat as
its machine-readable output. Standard output therefore belongs to the Dylint
child by construction rather than by convention.

`CheckPorts` in `src/cli/check/flow/mod.rs` joins a `CheckServices` to the
command's streams. `run_check_flow` preflights, decides with the policy, and
only a `Ready` answer produces the `Step<P>` that `decide` turns into a run.
After a repair, a second preflight checks readiness again and reports
`provision.not-converged` if a repairable defect remains. A repair is attempted
at most once, and a run that reports a `Provisioning` fault while repair is
still permitted spends that one attempt. The run also re-checks the approved
library path through `suite_rule`, which applies the rule of the route that
approved it: a user-managed path that stopped naming one suite is refused under
`provision.user-path` rather than being reported as a repair that did not
converge, because no repair could change a directory the user chose.

**Proof artefacts.** The Kani harnesses for this boundary are in
`src/cli/check/flow/verification.rs` (`verify_check_flow_*`),
`src/cli/check/flow/witnesses.rs` (the reachability witnesses with their
expected counterexamples), `src/cli/check/exit.rs` and `src/cli/dispatch.rs`;
`src/cli/check/flow/samplers.rs` holds the reason and fault samplers the flow
and exit proofs share, so a new variant is covered by both or neither.
`scripts/run-kani.sh whitaker-cli` runs the harnesses with the expected witness
text. The Verus sidecars are `verus/whitaker_cli_dispatch.rs` for unbounded
routing and `verus/whitaker_check_argv.rs` for argument assembly;
`./scripts/run-verus.sh cli` and `make verus` run them.

The installation lock is
`installer/src/orchestration/lock.rs::with_install_lock`, which locks
`<bootstrap>/install.lock` and holds it for the closure's lifetime. Its tests
include a two-process case: a probe child, selected from the test binary with
`--exact`, reports whether it can take the lock, so exclusion is observed
across processes rather than between two handles in one.

#### Installation record

`installer/src/installation_record/mod.rs` persists one staging directory per
Rust toolchain in `installed_lint_paths.json` beneath `BaseDirs::whitaker_data`.
`record_installation(dirs, toolchain, staging_path)` canonicalizes the staging
path, takes an exclusive lock on the record, and stores the absolute path under
the toolchain name. A later install for the same toolchain replaces its entry
and leaves other toolchains intact. `installed_paths(dirs)` takes a shared lock
and returns only absolute paths that still exist, so stale entries and relative
paths are ignored. A missing record yields an empty list. A malformed record
makes `installed_paths` return `InstallationRecordError::Parse`, while a
successful `record_installation` discards the unreadable contents and starts a
fresh map. Both functions resolve the record from the platform data directory
alone, so callers pass a single `BaseDirs` view.

`read_installation_record(dirs)` exposes the same read without collapsing it.
It returns an `InstallationRecord`, whose `contents()` reports `Missing`,
`Empty`, `Stale`, `Current`, or `Uninspectable`, so a caller can tell "nothing
has been installed" from "the installation has gone away"; an empty path list
cannot express that difference on its own. A recorded path that exists but
cannot be inspected, such as one behind a permission error, makes the record
`Uninspectable` rather than `Stale`, so a broken data directory is not reported
as an absent installation. `installed_paths` is a thin wrapper that keeps only
`into_surviving_paths()`, and the forwarding boundary uses the classification
to label its read metric, with `uninspectable` as the label for that state.

The two installers treat a failed record write differently, and the difference
is policy rather than plumbing. `installer/src/orchestration/finish.rs` makes
the failure fatal for the root CLI, because the root binary forwards into the
recorded path from an arbitrary directory and a missing record would leave it
pointing nowhere. The legacy installer only warns, because it can still be
driven from inside the repository, where the default target is discoverable.
Both outcomes increment `whitaker.installation_record.total` with
`operation="write"`, `installer="root"` or `"legacy"`, and `outcome="ok"` or
`"failed"`, so a warn-and-continue failure is still countable.

#### Bootstrap boundary

`installer/src/bootstrap/` exposes `is_installed`, `RunOptions`, `PreparedRun`,
`preflight`, `preflight_with_cargo`, `run`, `run_with_options`,
`run_with_cargo`, `run_prepared`, `run_prepared_with_cargo` and `RunOutcome`.
`is_installed` reports only whether a bootstrap record exists; an unreadable
record still counts, so `run` can report the specific defect instead of
silently falling back. `RunOptions::library_path` replaces the recorded
`DYLINT_LIBRARY_PATH` for callers that resolved their own library path. `run`
is the options-free entry point and delegates to `run_with_options` with
`RunOptions::default()`.

The preflight-then-run pair splits an ordinary run in two. `preflight` checks
the recorded metadata, the resolved library directory, the Clippy snapshot and
the `cargo-dylint` release, and returns a `PreparedRun` only when all four
hold. It is not free of subprocesses: once the filesystem checks pass, the
version probe starts `cargo dylint --version`, so a caller that wants to know
whether this machine can lint asks here rather than starting Dylint and
interpreting an ambiguous exit status. `PreparedRun`'s fields stay private, so
the type is the evidence that the checks happened: `run_prepared` accepts
nothing else and runs `cargo dylint` against exactly what was approved.

`preflight_with_cargo` and `run_prepared_with_cargo` take an explicit `cargo`
program for tests and diagnostics; the unsuffixed forms use `cargo` from `PATH`.
`run_with_cargo` is the same seam for the combined path. Every
`BootstrapError` a caller can receive is actionable: the repairable variants
mean the installation is missing or stale, and the host variants mean the data
directory is unknown or the filesystem failed.

The driver slot (`bootstrap::driver::DriverSlot`) keeps two different records
of a driver, and they must not be swapped. `DriverDigest` (length and SHA-256)
is what the ready marker persists: it survives a cache restore or a copied
directory, which recreate every file. `DriverIdentity` (length, times, device
and inode) names one file and is never persisted; a run reads it before and
after its child to notice that Dylint persisted a new driver, even with the
same bytes. A run that hashes the driver describes the file again afterwards
(`is_marked_ready`), so a driver replaced during the hash is not taken as the
one compared.

`whitaker check` never names that type. `src/adapters/check/fault.rs`
translates each variant into the port's own `BootstrapFault`, one-to-one except
for the snapshot, whose unreadable case becomes `SnapshotIo` because a denied
read is the host's defect and a reinstall cannot repair it. The translation
matches exhaustively, so an installer variant added later fails to compile
there rather than reaching the classifier unhandled. `src/ports/classify.rs`
then classifies `BootstrapFault` — not `BootstrapError` — and is the boundary
that decides between provisioning and exit `5`.

#### Library-path precedence

`src/adapters/library_path/mod.rs::active_library_path` builds the value
forwarded as `DYLINT_LIBRARY_PATH` from these candidates, in order:

- an explicit, non-empty `DYLINT_LIBRARY_PATH`, which wins outright and skips
  the rest;
- the library directory the bootstrap record names, which is used alone;
- the per-toolchain staging directories recorded by the installer;
- the active toolchain's build directory;
- the prebuilt library directory for the host target and toolchain.

Dylint does not select among the directories it is given. It loads every
library in all of them, so with two suites `--lib whitaker_suite` exits `1` and
`--all` runs the suite once for each toolchain. Two copies for the same
toolchain make the driver panic, because each lint is registered twice. The
bootstrap directory comes from the latest installation, is the one
`whitaker check` uses, and matches the Clippy snapshot and driver the bootstrap
exports. The project's own toolchain does not change that choice.

The last three sources apply only when there is no bootstrap record, or it
cannot be read, or its directory cannot be used or does not hold the suite. A
usable directory is an absolute path to a directory that holds at least one
Dylint library: a regular file, or a link to one, with a library's name.
`CandidateSet` then keeps one usable directory for each toolchain: the first
that holds the suite or, if none does, the first that holds any library. An
install of individual lints, or an interrupted one, must not hide a complete
suite. The bootstrap directory comes first in that order, and is used alone if
no directory holds the suite. When several toolchains remain, it logs a warning
that names the directories and `whitaker install`, because `--lib` fails if two
hold the suite.

The result is a `LibraryPath` rather than an `Option`, so the caller can tell
the three outcomes apart: `Explicit` (the user's setting, passed through
untouched), `Resolved` (one or more existing directories, with the count kept
for diagnostics), and `NoCandidate` (nothing installed yet, which leaves Dylint
to find its own libraries). `LibraryPath::kind` returns the matching
`LibraryPathKind` label.

Each candidate is classified before it is joined. A path that names no
directory, or a directory with no library in it, is `Absent` and is dropped
silently, because an earlier install may have been removed or interrupted. A
path that exists but cannot be inspected or represented in a platform path list
is `Unusable`: it is logged, counted, and — when no candidate survives —
reported as `CliError::LibraryPathUnusable`. Inspecting the metadata rather
than calling `is_dir()` is what keeps a permission or I/O failure from being
mistaken for "nothing installed".

The two library-path questions are answered by separate modules.
`src/adapters/library_path/listing.rs` is the read-only filesystem seam: it is
the only code that stats or lists a library-path entry, and it classifies each
entry once through `classify_entry`. `src/library_path/` holds the pure Dylint
rules: `classify` judges the `EntryReport`s the seam returns and performs no
I/O, so the rules can be tested from stated listings without a temporary
directory. `prepare_direct_library_path` in `src/adapters/check/preflight.rs`
takes the classification, refuses anything other than exactly one suite, and
only then builds the port's `DirectLibraryPath` through its crate-visible
`from_approved`; neither it nor the type touches the filesystem.
`classify_candidate` above asks the same seam, so the readiness check and
forwarding cannot disagree about whether an entry is missing or unreadable. The
seam asks only suite-named entries for their type, because the rules filter by
name first and a directory on the path may hold thousands of unrelated files.

A missing record, a missing directory, and an unknown host target are normal
states, not failures. A record that exists but cannot be locked, read, or
parsed is reported as `CliError::InstallationRecord`; an unavailable data
directory while deriving the prebuilt path is `CliError::PrebuiltLibraryPath`;
a candidate set with no usable survivor is `CliError::LibraryPathUnusable`; and
a candidate list that cannot be joined is `CliError::LibraryPath`. Each carries
a typed source, so the command layer reports the failure without parsing text.

#### Check diagnostics

`src/adapters/check/telemetry.rs` records the `check` boundary. It has three
counters, each with one bounded label: `whitaker.check.refusals` by `reason`,
`whitaker.check.repairs` by `outcome` (`ok` or `failed`), and
`whitaker.check.outcomes` by the flow's `decision` label. The last counts only
outcomes that failed after readiness was settled — `configuration-failed`,
`repair-failed`, `not-converged`, `host-failed`, `run-failed` and
`output-failed` — because a refusal has its own counter and a completed lint
run is not a failure. Do not add an outcome to that counter without deciding
which of those two cases it belongs to.

The `whitaker.check` span carries `operation` and, once a repair has run,
`repair_ms`. `record_decision` emits `check decision` at `info` for `linted`
and at `warn` for every other branch, so a default subscriber surfaces the
invocations that produced no lint result; keep that split when adding a branch.
`record_repair` emits `repair completed` with `outcome` and `elapsed_ms` and
records the same duration on the span. A duration belongs on an event or a span
field, never a metric label, which would make the counter unbounded. The root
binary installs no recorder or subscriber, so a library caller sees these
signals only if it installs its own.

#### Forwarding diagnostics

`src/adapters/telemetry/mod.rs` records the forwarding boundary. Every label is
drawn from a closed set: toolchain names, directory paths, and error messages
are deliberately excluded, so metric cardinality cannot follow the user's
filesystem. `SystemServices::forward` opens a `whitaker.forward` span carrying
the operation, the route (`bootstrap` or `direct`), and the library-path kind,
then records `whitaker.forward.total` and `whitaker.forward.duration_seconds`
by source and bounded outcome (`succeeded`, `child_failed`, `signalled`,
`dispatch_failed`, `library_path_failed`). Library-path resolutions record
`whitaker.library_path.total`, `whitaker.library_path.candidates`, and
`whitaker.library_path.duration_seconds`; dropped candidates are counted by
reason (`absent` or `unusable`) as `whitaker.library_path.dropped`. Resolution
stats the filesystem once per candidate, so its duration is kept separate from
the forward it feeds.

Installation-record reads record `whitaker.installation_record.total` with
`operation="read"` and one outcome from `missing`, `empty`, `stale`, `current`,
or `failed`. CLI diagnostics record `whitaker.diagnostic.total` with the
`stream` (`stdout` or `stderr`) and whether the write succeeded, so a failed
diagnostic cannot disappear just because the command had already failed.
`ForwardOutcome::classify_exit` treats only codes 129 through 192 as signals,
the window a POSIX shell reports as `128 + signal`; an unrelated status such as
the Windows code 256 stays `child_failed`.

The root binary installs no metrics exporter, so these counters are inert
unless a host embeds the crate and installs a recorder. That matches the
installer library's policy: a library may describe and record metrics, but only
an application chooses where they go.

### Installer internal architecture

`installer/src/orchestration/mod.rs` coordinates the installation workflow
through a small set of focused private helpers. Understanding them is useful
when extending the installation pipeline. `installer/src/main.rs` only parses
the legacy CLI, constructs adapters, and maps the result to a process exit code.

#### Persisted record, staging and lock changes

Five installer internals changed with the `check` command. Each is an interface
another crate or an on-disk record depends on, so treat a change to any of them
as a compatibility decision rather than a local edit.

`BootstrapMetadata.suite_version` (`installer/src/bootstrap/metadata.rs`) is an
`Option<String>` written by the installer and read by the readiness probe. It
records the suite reference a pinned installation was built from, so a machine
that installed a tag does not silently follow the rolling tip. It is
`#[serde(default, skip_serializing_if = "Option::is_none")]`: a record written
before the field existed deserializes with it unset, and an unpinned
installation omits it rather than writing `null`. Nothing may treat a missing
field as an error.

`record_bootstrap` (`installer/src/install_flow/bootstrap_step.rs`) takes
`suite_version: Option<&SuiteRef>` as its fourth parameter. It is `pub(crate)`,
so the signature is internal, but every caller must now say whether the
installation was pinned. Passing `None` for a pinned installation would lose
the pin.

`InstallerError::InstallLock { path, reason }` (`installer/src/error.rs`) is a
new public variant. It is a host fault: the lock could not be taken, so the
installation was never inspected and nothing about it is known. It is
source-breaking for a consumer that matches `InstallerError` exhaustively;
[the 0.4.0 migration guide](migrations/0.4.0.md) records the fix.
`whitaker check` maps it to a host fault rather than a repairable defect, so a
locked installation never spends a repair.

`run_install_for_whitaker_under_lock` (`installer/src/orchestration/entry.rs`)
is the entry point for a caller that already holds `with_install_lock`. It does
not take the lock itself. The lock is exclusive and not re-entrant across file
handles, so taking it again inside this call would deadlock against the
caller's own handle; calling it without holding the lock instead admits two
concurrent installations. `check` takes the lock in `src/adapters/check/mod.rs`
and passes the closure that calls this entry point.

`Stager::stage` (`installer/src/stager.rs`) publishes through
`publish_atomically`: the library is written to a temporary sibling and renamed
into place, so a reader either sees the previous file or the complete new one,
never a partial write. A staging directory is therefore safe to read while an
installation runs, which is what lets `check` list the library path without
locking. Do not replace the rename with a direct write.

`BootstrapError::Spawn` (`installer/src/bootstrap/child.rs`) reports a `cargo`
that cannot be started at all, separately from a `cargo dylint` that ran and
failed. The distinction is what keeps the fault a host fault: a broken `cargo`
is not something installing Whitaker can mend, so reporting it as repairable
would send `check` into a repair that must fail.

The installer-facing APIs use `BaseDirs::home`, `BaseDirs::executables` and
`BaseDirs::whitaker_data`. `InstallArgs` keeps the related clap inputs in its
`lint_selection`, `execution` and `skip` fields; the nested flag structs remain
flattened on the command line. `InstallMetrics` exposes download and build
rates through `download_rate_permille()` and `build_rate_permille()`. The
[0.3.0 migration guide](v0-3-0-migration-guide.md#installer-rust-apis) lists
the source changes for consumers upgrading from 0.2.x.

#### Public Git operation APIs

`SuiteRef` is the validated reference type used by the installer. The canonical
CLI spelling is `--suite-version REF`; `--suite-ref` is its compatibility
alias. It accepts a tag, branch or commit reference and rejects empty,
option-looking, invalid or control-character values before they reach Git. Do
not introduce a new `--ref` spelling for this interface.

`CommitSha` validates Git commit provenance as a full 40-character lowercase
hexadecimal object ID. It is re-exported by the Git adapter for callers that
need a checked commit identity rather than an arbitrary commit-ish.

`checkout_ref(repo, reference)` resolves a suite reference locally first. It
checks the remote-tracking branch, tag and local commit candidates, preserving
offline use when the requested object is already present. If none resolves, it
fetches from `origin`, retries resolution, and then checks out the selected
commit detached. The detached checkout is intentional: it makes the chosen
commit an immutable build input rather than a branch that a later pull could
move.

`git::command::run_git`, which takes a `GitInvocation` (arguments, working
directory, operation name, timeout, and extra environment), is owned by the Git
adapter and is the only permitted path for Git subprocess invocation. Every Git
command is bounded by its timeout and has its output read concurrently.
`run_git_with_timeout` is the repository adapter's wrapper that supplies the
default five-minute timeout and the ambient environment; the public clone,
update, and checkout operations compose through it. The Clippy snapshot's
`clippy_snapshot::git::SnapshotGit` calls `run_git` directly, adding
`GIT_TERMINAL_PROMPT=0`, its own bounds, and, for local operations, a
`file`-only transport policy
(`-c protocol.allow=never -c protocol.file.allow=always`).

Workspace orchestration passes a `WorkspacePlan` to
`ensure_workspace(dirs, plan)`:

```rust
pub struct WorkspacePlan {
    pub should_update: bool,
    pub suite_ref: Option<SuiteRef>,
}

pub fn ensure_workspace(
    dirs: &dyn BaseDirs,
    plan: &WorkspacePlan,
) -> Result<Utf8PathBuf>;
```

When a plan reuses an existing managed clone, an unpinned update or reuse first
checks for a detached `HEAD`. If the previous pinned checkout left it detached,
`restore_default_branch` reattaches the branch named by `origin/HEAD` before an
update or unpinned reuse. A pinned plan leaves the managed clone detached after
checking out its requested reference. A pin is refused when the current
directory is itself a Whitaker workspace, because that would mutate the user's
working tree.

`update_repository` brings an unpinned managed clone level with the remote. It
runs `git fetch origin`, refreshes the cached `refs/remotes/origin/HEAD` with
`git remote set-head origin --auto` (a fetch never retargets it, so a clone
made before an upstream default-branch rename would otherwise keep resetting to
the old branch), and runs `git reset --hard refs/remotes/origin/HEAD`. It
replaced `git pull` because a clone restored from an older CI cache can carry
untracked files that the suite has since started to track, and `pull` aborts on
them with "untracked working tree files would be overwritten by merge". The
clone is a build input, not a workspace, so discarding tracked edits and
overwriting conflicting untracked files is the intended behaviour. Each step is
a separate `InstallerError::Git` with the operation named `fetch`, `set-head` or
`reset` and Git's trimmed diagnostic. `git_tests.rs` covers the stale
untracked file, a discarded local edit, a default branch containing a slash, a
renamed default branch, and a failure of each step.

#### `resolve_additional_components`

```rust
fn resolve_additional_components(args: &InstallArgs) -> &'static [&'static str]
```

Translates CLI flags into the extra rustup component slice passed to
`ensure_toolchain_installed`. At present, the only flag it handles is
`--cranelift`, which adds `rustc-codegen-cranelift` to the component set.
Adding a new optional component requires a new CLI flag on `InstallArgs` and a
new arm in this function; no other callers need to change.

#### `FastPathContext`

```rust
struct FastPathContext<'a> {
    args: &'a InstallArgs,
    dirs: &'a dyn BaseDirs,
    requested_crates: &'a [CrateName],
    toolchain: &'a Toolchain,
    target_dir: &'a Utf8PathBuf,
}
```

A parameter-object struct that bundles the five immutable inputs consumed by
`try_fast_path_installation`. This follows the same idiom used elsewhere in the
codebase (`FinishInstallContext`, `PrebuiltInstallationContext`,
`MetricsWriteContext`) to keep function argument counts within the project
threshold of four. Construct it in `run_install` before calling
`try_fast_path_installation`.

#### `try_fast_path_installation`

```rust
fn try_fast_path_installation(
    context: &FastPathContext<'_>,
    stderr: &mut dyn Write,
) -> Result<Option<(Utf8PathBuf, InstallMode)>>
```

Attempts both fast paths in order and returns `Some((staging_path, mode))` if
either succeeds, or `None` if `run_install` should proceed to a full build:

1. **Prebuilt download** (`InstallMode::Download`) — delegates to
   `try_prebuilt_installation` inside `install_flow`.
2. **Staged-suite shortcut** (`InstallMode::Build`) — delegates to
   `staged_suite::try_test_staged_suite_installation`, which is only active when
   `WHITAKER_INSTALLER_TEST_STAGE_SUITE=1` is set (debug builds only).

When `try_fast_path_installation` returns `Some`, `run_install` constructs a
`FinishInstallContext` from the returned values and delegates to
`finish_install_and_record_metrics`, skipping the full build pipeline.

#### Crate resolution

`installer/src/resolution.rs` is the boundary for deciding which lint crates
the installer may build. `run_install` constructs `CrateResolutionOptions` from
the CLI flags before validating or resolving crate names:

- `individual_lints` switches resolution from the aggregated suite to the
  individual lint crate list.
- `experimental` selects the local "everything on" build. In individual-lint
  mode it adds the crates from `EXPERIMENTAL_LINT_CRATES`; in suite mode the
  build configuration maps it to the suite's `experimental-enable-all` feature.
  It is not an opt-in gate: the experimental lints are in every suite, and a
  repository's `dylint.toml` selects them (see "Lint lifecycle").

Call `validate_crate_names` before `resolve_crates` whenever names come from
user input. Validation rejects unknown names with
`InstallerError::LintCrateNotFound`. It accepts an experimental crate name
without `--experimental`: naming the crate is the opt-in for that one lint.

#### Bootstrap probes and operational metrics

`whitaker-installer run` separates a query from a command. `prepare` reads
`bootstrap.json`, checks the lint directory, the installed snapshot, and the
`cargo-dylint` release, and resolves the driver slot without writing anything.
`execute` creates the slot, takes the driver lock, and runs the child. Keep new
filesystem writes on the `execute` side.

Query paths in the bootstrap must not use `Path::is_file`, `is_dir`, or
`exists`, which answer `false` for every I/O error and so turn a permission or
storage fault into "not installed" or "cold". Use `bootstrap::probe`
(`metadata_if_present`, and the public `is_present_dir`), which treats only
`NotFound` as absence. `DriverSlot::is_ready` and `DriverSlot::has_driver`
return `Result` for the same reason. `is_ready` reads the marker first and
hashes the driver only when a marker in the current format exists; a missing,
invalid or earlier-release marker, a missing driver, and a driver that
disappears while it is hashed all answer `false`. `mark_ready` records the
digest of the driver present when it is called, under the lock. The probe
module serves the `bootstrap` module and the installer's bootstrap step
(`report_bootstrap_plan`). `clippy_snapshot::probe` (`is_present`,
`is_present_dir`, `is_present_file`) applies the same rule inside
`clippy_snapshot`, returning `ClippySnapshotError::Io`: generation metadata,
bundle discovery, generation reuse, and the repository and alternates checks
all use it. Other installer code keeps its own error types rather than
borrowing either.

`bootstrap::telemetry` and `clippy_snapshot::telemetry` own the metric names
and their bounded labels. They follow the
[AST operational metrics](#ast-operational-metrics) rules: describe metrics
through the active recorder when recording, never install a recorder, and never
put paths, commits, toolchains, or error text in a label.

| Metric                                                              | Kind      | Labels                                                                                                          |
| ------------------------------------------------------------------- | --------- | --------------------------------------------------------------------------------------------------------------- |
| `whitaker_installer.bootstrap.run.total`                            | counter   | `driver`: `unresolved`, `warm`, `warm_after_wait`, `cold`; `outcome`: `ok`, `child_nonzero`, or a failure label |
| `whitaker_installer.bootstrap.run.duration_seconds`                 | histogram | `driver`                                                                                                        |
| `whitaker_installer.bootstrap.lock_wait.duration_seconds`           | histogram | `mode`: `shared`, `exclusive`                                                                                   |
| `whitaker_installer.bootstrap.lock_failure.total`                   | counter   | `mode`                                                                                                          |
| `whitaker_installer.bootstrap.driver_build.duration_seconds`        | histogram | `outcome`                                                                                                       |
| `whitaker_installer.bootstrap.driver_build.total`                   | counter   | `outcome`: `built`, `not_built`, `unrecorded`, `verify_failed`, `spawn_failed`                                  |
| `whitaker_installer.clippy_snapshot.provision.total`                | counter   | `source`: `existing`, `release`, `local`; `outcome`: `ok`, `failed`                                             |
| `whitaker_installer.clippy_snapshot.operation.total`                | counter   | `operation`: `reuse`, `download`, `install`; `outcome`: `ok` or a failure label                                 |
| `whitaker_installer.clippy_snapshot.operation.duration_seconds`     | histogram | `operation`, `outcome`                                                                                          |
| `whitaker_installer.clippy_snapshot.clone_attempt.total`            | counter   | `outcome`: `ok`, `retry`, `exhausted`                                                                           |
| `whitaker_installer.clippy_snapshot.clone_attempt.duration_seconds` | histogram | `outcome`                                                                                                       |

*Table: Installer bootstrap and snapshot metrics.*

`ok` and `child_nonzero` both mean the bootstrap worked; `child_nonzero`
records a `cargo dylint` that exited non-zero, usually because lints fired. A
failure label is one of a fixed set derived from the error variant
(`bootstrap::telemetry::failure_label` and
`clippy_snapshot::telemetry::failure_label`), such as `snapshot_invalid`,
`spawn_failed`, `checksum_mismatch`, or `io`. A run that fails before it can
tell whether the driver is ready is recorded with `driver="unresolved"`. A long
`exclusive` lock wait is the signature of contended cold construction, and
`warm_after_wait` counts runs that waited out another process's build.

Spans bound each boundary: `bootstrap.run`, `bootstrap.cargo_dylint_version`,
`bootstrap.child`, `clippy_snapshot.provision`, `clippy_snapshot.verify`, and
`clippy_snapshot.git` (with its `operation`). Their fields are commits,
expected versions, and operation names, never paths or arguments.

The installer CLI installs no metrics recorder. It runs on developer machines
and CI runners, where exporting telemetry nobody asked for would be unwelcome.
The counters are for embedders and tests through the `metrics` facade, as in
`whitaker_clones_core`, while the CLI's own diagnostics are the `tracing`
events and spans, shown with `--verbose`.

Structured `tracing` events mark the cold path, each finished or failed run and
snapshot operation, and each failed clone attempt, with the same bounded
`outcome` and an `elapsed_ms` field. Queries such as `verify_repository` record
nothing themselves; the commands that call them do. The logs never carry the
raw error, which reaches the user through the returned result, nor a path, URL,
or token.

#### Clippy snapshot policy and adapter boundaries

`installer/src/clippy_snapshot` separates what a snapshot must satisfy from how
the installer observes it. Extend it along the same split; the file-to-role
mapping is in the [repository layout](repository-layout.md) and the boundary
decision is in
[ADR 0022](adrs/adr-0022-policy-and-adapter-boundaries-for-the-clippy-snapshot.md).

- Acceptance rules are pure: they take evidence values and recorded output,
  perform no I/O, and record no metrics. `select_revision` stays the pure
  kernel, and policy evaluates its outcome.
- Ports describe what orchestration needs. Release downloads reuse the
  existing `DependencyArchiveDownloader` rather than adding a second downloader
  port.
- Adapters return the closest honest observation and translate infrastructure
  failures into `ClippySnapshotError`; they do not decide whether an
  observation is acceptable. The exceptions are the checks only an adapter can
  make: a failed `git bundle verify`, a failed staging clone, a bundle head
  listing with a line that names no head, and metadata that cannot be decoded
  or names an unknown schema are reported as `Invalid`.
- The Git adapter translates listings into values before policy sees them:
  refs and bundle heads become typed entries, and Git's `true`/`false` answers
  become booleans. An answer that is neither is reported as a Git failure, so
  unexpected output can never be read as "not shallow". The integrity
  diagnostic is worded there as well, so policy accepts or rejects the recorded
  result without naming Git's flags. The scratch repository `git bundle verify`
  needs is closed explicitly on every exit, including a failed initialization.
  A removal that fails after a successful command becomes an `Io` error naming
  the scratch directory; when the command also failed, its diagnosis is kept
  and the cleanup failure is appended. `git bundle list-heads` needs no
  repository, so the head listing runs without scratch state.
- Orchestration runs through `SnapshotSupport<'_>`, a struct of borrowed
  ports. `SnapshotSupport::production()` composes the process-wide adapters,
  and the public entry points use it. A test injects it through `verify_with`,
  `check_installed_with`, `install_with`, `reuse_with`, and `provision_support`;
  `from_sidecar_with` takes only `&dyn SnapshotStore`.

Keep the test split when adding coverage: value cases go in `policy_tests.rs`,
call ordering and "never called" assertions go in `orchestration_tests/`
through the scripted ports in `fakes.rs`, and adapter honesty stays against
real Git and a real directory: `git_tests.rs` covers Git failures, scratch
cleanup, and head listing, `git/listing_tests.rs` covers listing parsing, and
`verify_tests.rs` and `tests.rs` cover the repository and filesystem workflows.
A new acceptance rule needs a value test; a new observation needs a port method
and an adapter method, not a call from orchestration.

## Standard vs Experimental Lints

Whitaker categorizes lints into two tiers:

- **Standard lints** are stable, well-tested, and included in the default suite.
  They have predictable behaviour with minimal false positives.
- **Experimental lints** are newer or more aggressive checks that may produce
  false positives or undergo breaking changes. They are compiled into every
  suite and run only when a repository lists them under
  `[whitaker] experimental` in `dylint.toml`; `--experimental` builds a local
  suite with all of them enabled.

The current experimental set contains `brain_type`,
`macro_aware_cognitive_complexity`, `missing_docs_in_test_functions`,
`rstest_helper_should_be_fixture` and `string_continuation_style`. All five are
compiled into every suite through its `dylint-driver` feature. Each runs only
behind its own opt-in
([ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md)): a repository
lists the ones it wants under `[whitaker] experimental` in `dylint.toml`, and an
`--experimental` build enables all five without that list. The set is declared
in `whitaker_common::experimental::EXPERIMENTAL_LINTS`, which the suite reads
(`LintDescriptor::is_experimental`) and the installer's
`EXPERIMENTAL_LINT_CRATES` must equal; a test pins the equality. The suite's
`experimental-*` per-lint features are deprecated aliases of `dylint-driver`,
kept for one release.

### Lint lifecycle

Every lint follows the same path, so a rollout is incremental and reversible:

1. **Experimental.** The lint crate joins the suite as an optional dependency
   enabled by `dylint-driver`. Add its name to `EXPERIMENTAL_LINTS` and
   `EXPERIMENTAL_LINT_CRATES`, add its `LintDescriptor` and declaration to the
   suite tables, and register it in `register_suite_lints` behind
   `selection.contains(name)`. A late lint gets its own `register_late_pass`;
   an early lint its own `register_early_pass`. Do not add it to the fused
   `SuitePass`. Extend the suite registration scenarios and the nested smoke
   test so each opt-in state is asserted.
2. **Opt-in rollout.** Repositories list the lint in `[whitaker] experimental`
   one at a time, configure its table, and report findings. Document the
   threshold keys in the users' guide. Nothing about the installer or
   `install-whitaker` changes between repositories.
3. **Promoted.** Move the name from `EXPERIMENTAL_LINTS` to `PROMOTED_LINTS` and
   from the experimental registrations into the always-on set. Existing
   `experimental` entries stay valid and produce a "redundant" note. Remove the
   name from `EXPERIMENTAL_LINT_CRATES` and cite the promotion in the release
   notes. Issue #572 (`string_continuation_style`) is the first candidate.

`whitaker_common::experimental::resolve` is the single validator for the list.
Any other consumer of the list, including the forthcoming `whitaker` command,
calls it rather than parsing names itself. It must stay free of `rustc`, serde,
file and environment access.

#### Experimental opt-in APIs

- `whitaker_common::experimental::ExperimentalSelection` is the set of
  experimental lints a run enables. `none()` selects nothing and `all()`
  selects every lint in `EXPERIMENTAL_LINTS`. `contains(name)` tests one name,
  `enabled()` iterates the selected names in name order, and `redundant()`
  returns the promoted names a list still carried, in request order.
  `union(&other)` merges two selections and notes each redundant name once.
- `resolve(&names)` builds a selection from a requested list and returns
  `ExperimentalOptInError` listing every unknown name together with the valid
  ones. `resolve_against(&names, experimental, promoted)` does the same against
  stage tables the caller supplies; tests use it to exercise promotion before
  any real lint has been promoted.
- `whitaker_suite::opt_in` reads the driver's `[whitaker]` table of
  `dylint.toml`. `OPT_IN_TABLE` names the table and `OptInConfig` is its shape;
  an unknown key is rejected. `load(table, baseline)` returns a `LoadedOptIn`
  (the `selection` to register and the `redundant` promoted names to note) or an
  `OptInError`, which is `Config` when the table cannot be read or parsed and
  `Unknown` when a name is not a lint. An absent table selects nothing beyond
  the baseline. `load_with` takes the resolver as an argument for tests.
- `baseline_for(is_enable_all)` is the starting selection: every experimental
  lint when the suite is built with `experimental-enable-all` (the installer's
  `--experimental`), none otherwise. `load_for_build(table, is_enable_all)`
  applies it; `register_suite_entry` passes
  `cfg!(feature = "experimental-enable-all")`, and the nested smoke test builds
  the suite both ways to pin that read.

`rstest_helper_should_be_fixture` currently uses an in-crate collector rather
than a shared adapter. The collector stores passive call-site evidence in
deterministic `BTreeMap` order keyed by `tcx.def_path_str(callee_def_id)`,
deduplicates entries with a private `CallSiteLocation`, and preserves the raw
`DefId` in each record for later diagnostics. The late pass only records local
function or associated-function callees inside strict `#[rstest]` tests, drops
call sites whose spans cannot recover to user-editable source, and lowers
arguments conservatively to fixture-local, literal, constant path, or
unsupported atoms.

Future rstest lints should promote this adapter out of
`crates/rstest_helper_should_be_fixture/src/collector.rs` only when another
crate consumes the same HIR lowering policy. Until then, keep compiler-aware
HIR logic in the lint crate and keep the pure `ArgAtom`/`ArgFingerprint` model
in `whitaker_common::rstest`.

### Numeric and span bounds in complexity diagnostics

The Bumpy Road and conditional-branch lints convert counts at the boundary
between analysis and compiler diagnostics. Their `diagnostic_integer_argument`
and `saturating_diagnostic_integer` helpers clamp Fluent integer arguments to
`i64::MAX` rather than wrapping. Bumpy Road's `SegmentWeight::Fixed` keeps its
supplied value; `SegmentWeight::Predicate` uses `saturating_branch_count` and
`predicate_segment_weight` to cap branch counts at `u32::MAX` before scaling.

Rust compiler `BytePos` offsets are also `u32`. `span_byte_offset_range`
rejects a highlighted source range if either endpoint exceeds that limit;
`line_range_byte_offsets` also rejects a start line before the snippet's base
line, a reversed range, or a start line missing from the snippet's line table.
When the requested end line has no following line-start entry, the mapper uses
the snippet length as the end offset. If either resulting byte offset cannot be
represented as `u32`, the mapper omits the secondary span label while still
emitting the primary diagnostic. Tests cover the maximum accepted value and the
first value above each boundary in
`crates/bumpy_road_function/src/driver/numeric.rs` and
`crates/conditional_max_n_branches/src/driver/numeric.rs`.

Production tests that pass a value beyond a `usize` boundary are gated by
`#[cfg(target_pointer_width = "64")]`; 32-bit targets cannot represent those
inputs. The cases are `diagnostic_arguments_saturate_oversized_bump_counts` and
`span_mapping_omits_unrepresentable_offsets` in
`crates/bumpy_road_function/src/driver/diagnostic.rs`, plus
`production_diagnostic_arguments_saturate_at_the_signed_boundary`,
`production_predicate_weight_saturates_excess_branches`,
`production_span_offset_ranges_reject_an_unrepresentable_end`, and
`production_line_range_mapping_rejects_an_unrepresentable_offset` in its
`numeric.rs`. The conditional-branch boundary case is
`production_diagnostic_arguments_saturate_at_the_signed_boundary` in
`crates/conditional_max_n_branches/src/driver/numeric.rs`.

### Adding a new lint

New lints should typically start as experimental. To add a lint (the stages are
described under [Lint lifecycle](#lint-lifecycle)):

1. Create the lint crate under `crates/` (see
   [Creating a New Lint](#creating-a-new-lint))
2. Add the crate name to `EXPERIMENTAL_LINT_CRATES` in
   `installer/src/resolution.rs` and the lint name to
   `whitaker_common::experimental::EXPERIMENTAL_LINTS`
3. Add the lint as an optional dependency of `whitaker_suite` and list it in
   the suite's `dylint-driver` feature in `suite/Cargo.toml`. Do not add a
   per-lint feature flag: the lint is compiled in and gated at run time
4. Add its `LintDescriptor` and lint declaration to the suite tables, and an
   `ExperimentalPass` entry to `experimental_passes()` in
   `suite/src/driver.rs`. Build the entry with `late_pass::<P>`,
   `early_pass::<P>`, or `pre_expansion_pass::<P>`, and tag the
   `LintDescriptor` with the matching `PassKind` — `Late`, `Early`, or
   `PreExpansion`. The tag and the helper must agree: a `PreExpansion`
   descriptor with no table entry is a lint the suite promises to run and
   silently never does, and a test asserts the two sets are equal.

### Promoting to standard

Once an experimental lint has been:

- Tested across multiple real-world codebases
- Refined to minimize false positives
- Stabilized with no breaking changes planned

It can be promoted to standard by:

1. Moving the lint name from `EXPERIMENTAL_LINTS` to `PROMOTED_LINTS` in
   `whitaker_common::experimental`, and the crate name from
   `EXPERIMENTAL_LINT_CRATES` to `LINT_CRATES`
2. Moving its pass from `experimental_passes()` into the always-on
   registration (the fused `SuitePass` for a late lint)
3. Updating documentation and the release notes to reflect the change; existing
   `[whitaker] experimental` entries stay valid and are reported as redundant

### Suite entry point

Dylint resolves a library's lints through an exported `register_lints` symbol,
which requires `#[unsafe(no_mangle)]`. The workspace forbids in-crate `unsafe`
code, so the suite declares its entry point through
`whitaker_common::declare_dylint_register_entry!`, which expands the unsafe
attribute from an external macro, just as `dylint_linting::impl_late_lint!`
does for single-lint crates. Reserve this macro for Dylint driver crates; do
not use it for other symbol exports.

The entry point, `register_suite_entry`, initializes Dylint's configuration,
loads the repository's experimental opt-in, and calls
`register_suite_lints(store, &ExperimentalSelection)`. That function always
declares every suite lint, registers the fused pass of the always-on lints, and
registers one pass per experimental lint whose name the selection contains.
Each experimental lint is one `ExperimentalPass` entry of
`experimental_passes()` (name, phase, registration function, declared lints),
built from one pass type by `late_pass::<P>`, `early_pass::<P>`, or
`pre_expansion_pass::<P>`, so the name a repository lists and the pass it gets
are bound in one place and a test can check, without a `TyCtxt`, that an entry
declares the lint it is named for. See
[ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md) and
[Experimental opt-in APIs](#experimental-opt-in-apis).

## Creating a New Lint

### Generating from the template

The `whitaker::LintCrateTemplate` helper generates both a `Cargo.toml` manifest
and a baseline `src/lib.rs`:

1. Create a directory for the lint under `crates/`.
2. Use the template to generate files:

   ```rust
   use cap_std::{ambient_authority, fs::Dir};
   use whitaker::LintCrateTemplate;

   fn main() -> Result<(), Box<dyn std::error::Error>> {
       let template = LintCrateTemplate::new("my_new_lint")?;
       let files = template.render();

       let root = Dir::open_ambient_dir(".", ambient_authority())?;
       root.create_dir_all("crates/my_new_lint/src")?;
       root.write("crates/my_new_lint/Cargo.toml", files.manifest())?;
       root.write("crates/my_new_lint/src/lib.rs", files.lib_rs())?;
       Ok(())
   }
   ```

3. Populate `ui/` fixtures for the lint. The generated `lib.rs` already declares
   the canonical `whitaker::declare_ui_tests!("ui")` test.

### Template options

`LintCrateTemplate::with_ui_tests_directory` targets alternative directories.
The helper:

- Normalizes Windows-style separators to forward slashes
- Rejects traversal via `..`
- Fails fast on empty names, uppercase characters, trailing separators, or
  absolute paths

### UI test fixtures

Create test fixtures under `crates/my_new_lint/ui/`:

- `pass_*.rs` - Code that should pass the lint
- `fail_*.rs` - Code that should trigger the lint
- `fail_*.stderr` - Expected diagnostic output

## Testing Lints from Git

To test lints directly from a Git repository without installing:

```sh
cargo dylint list --git https://github.com/leynos/whitaker --rev v0.1.0 --all
```

Swap `v0.1.0` for the tag to test, or omit `--rev` to use the current branch
tip.

## Localized Diagnostics

Whitaker supports multiple locales for diagnostic messages. Fluent resources
are bundled under `common/locales/`.

This layout is an architectural boundary rather than a convenience. The
`whitaker-common` crate is published independently, so `cargo package` only
ships files that live under `common/`. Keeping the Fluent bundles crate-local
ensures the published tarball contains the translations required by
`common::i18n` during package verification and downstream consumption.

### Available locales

The [translator's guide](translators-guide.md#shipped-locales) owns the list of
shipped locales. `en-GB` is the source and the default. The translator's guide
also owns the catalogue contract: the variables each message receives, the
plural categories, and the validation gates. The
[localization style guide](localization-styleguide.md) and the
[localization glossary](localization-glossary.md) own wording and terminology.

### Using the Localizer API

```rust
use common::i18n::{
    available_locales, Arguments, Localizer, FALLBACK_LOCALE, branch_phrase,
};
use common::i18n::FluentValue;
use std::borrow::Cow;
use std::collections::HashMap;

let preferred = "gd";
assert!(available_locales().contains(&preferred.to_string()));

let localizer = Localizer::new(Some(preferred));

let mut args: Arguments<'static> = HashMap::new();
let branch_count = 3;
let branch_limit = 2;
args.insert(Cow::Borrowed("name"), FluentValue::from("match on Foo"));
args.insert(Cow::Borrowed("branches"), FluentValue::from(branch_count));
args.insert(Cow::Borrowed("limit"), FluentValue::from(branch_limit));
let branch_phrase_text = branch_phrase(localizer.locale(), branch_count as usize);
args.insert(
    Cow::Borrowed("branch_phrase"),
    FluentValue::String(Cow::Owned(branch_phrase_text)),
);
let limit_phrase_text = branch_phrase(localizer.locale(), branch_limit as usize);
args.insert(
    Cow::Borrowed("limit_phrase"),
    FluentValue::String(Cow::Owned(limit_phrase_text)),
);

let message = localizer
    .message_with_args("conditional_max_n_branches", &args)?;
let note = localizer
    .attribute_with_args("conditional_max_n_branches", "note", &args)?;

if localizer.used_fallback() {
    eprintln!("Fell back to {FALLBACK_LOCALE}");
}
```

### Locale resolution

Language selection uses `common::i18n::available_locales()` to enumerate
compiled locales. When an unsupported locale is requested, the loader falls
back to `en-GB` and surfaces a missing message error if a slug is not
translated.

Locale can be set via:

1. `DYLINT_LOCALE` environment variable
2. `locale` entry in `dylint.toml`

The `common::i18n::resolve_localizer` helper combines explicit overrides with
environment and configuration, trimming whitespace and warning about
unsupported locales.

### Adding translations

Lints source messages directly from Fluent bundles at emission time. Each
diagnostic assembles structured arguments, so translations never depend on
hand-built strings. If a lookup fails, the lint records a delayed span bug and
falls back to deterministic English text.

To add a new locale, follow
[adding or updating a locale](translators-guide.md#7-adding-or-updating-a-locale)
in the translator's guide. In outline: create `common/locales/<tag>/` with the
same file names as `en-GB`, translate each message, and add the tag to
`EXPECTED_TAGS` in `common/tests/i18n_catalogue_parity/rules.rs`.

When a lint gains a message, an attribute, or a variable, add it to every
locale directory in the same change, and update the variable table in the
translator's guide. The parity tests in `common/tests/i18n_catalogue_parity/`
fail when a locale lacks a key or uses a variable the source does not. A value
that agrees with a number must be passed as a number, so each catalogue can
select its own plural form; do not add another pre-rendered phrase in the style
of `branch_phrase`, which serves only English, Welsh, and Scottish Gaelic.

The parity tests parse each catalogue with `fluent-syntax`, a dev-dependency of
`whitaker-common` pinned to `0.12.0`, the parser version `fluent-templates`
0.15 embeds. The loader drops a malformed entry silently, so the tests must
accept exactly the syntax the loader accepts: raise the pin together with
`fluent-templates`, never on its own.

`common/build.rs` watches `common/locales/`, so adding the directory or any
resource file rebuilds the embedded bundle. `available_locales()` reads the
bundles themselves and needs no edit. Without the watcher, an already-built
crate would keep its previous file set, and a lookup for a new key would
resolve through the `en-GB` fallback with no error.

## Release tooling

Whitaker includes tooling for automating release-related tasks.

### `scripts/generate_checksums.py`

This script generates SHA-256 checksum files for release archives. It is
integrated into the rolling-release workflow to produce `.sha256` files for all
published archives.

#### Usage

Generate checksums for archives in the default `dist/` directory:

```sh
scripts/generate_checksums.py
```

Generate checksums for archives in a custom directory:

```sh
scripts/generate_checksums.py /path/to/archives
```

#### Public API

The script exposes the following functions for programmatic use:

- **`compute_sha256(path: Path) -> str`** — Computes the SHA-256 hex digest for
  a file using streaming reads to handle large files without memory pressure.

  ```python
  from pathlib import Path
  from scripts.generate_checksums import compute_sha256

  digest = compute_sha256(Path("archive.tgz"))
  print(f"SHA-256: {digest}")
  ```

- **`find_archives(directory: Path) -> list[Path]`** — Discovers archive files
  matching the configured patterns (`*.tgz`, `*.zip`). Returns a sorted list of
  paths. Raises `NoArchivesFoundError` if no matching archives are found.

  ```python
  from pathlib import Path
  from scripts.generate_checksums import find_archives

  archives = find_archives(Path("dist"))
  for archive in archives:
      print(f"Found: {archive.name}")
  ```

- **`generate_checksums(directory: Path) -> None`** — Generates `.sha256` files
  for all archives in the specified directory. Checksum files are written in
  the format `HASH  FILENAME\n` for compatibility with standard verification
  tools.

  ```python
  from pathlib import Path
  from scripts.generate_checksums import generate_checksums

  generate_checksums(Path("dist"))  # Creates dist/*.sha256 files
  ```

#### Exceptions

- **`NoArchivesFoundError`** — Raised when `find_archives()` or
  `generate_checksums()` cannot locate any archive files matching the
  configured patterns. This exception indicates either an empty directory or a
  path mismatch.

#### Integration with release workflow

The script is invoked by the rolling-release workflow after archives are
packaged. Checksum files are uploaded alongside archives as workflow artefacts,
allowing users to verify download integrity using standard tools (see the
[README](../README.md) for platform-specific verification instructions).

## Refusing a source build

The installer prefers published binaries and falls back to a source build when
one is absent: a missing prebuilt lint library becomes a local compilation, and
a missing Dylint tool archive becomes `cargo install`. Both succeed. A run that
took either reports success while having built something nobody pinned, and the
only evidence is a line in the log.

`--no-source-fallback`, or `WHITAKER_NO_SOURCE_FALLBACK` in the environment for
callers that cannot easily add a flag, turns each fallback into an
`InstallerError::SourceFallbackForbidden` naming the artefact and the reason
the fetch failed. The flag conflicts with `--build-only`, `--experimental` and
`--suite-version`, because each of those requires a source build, so clap
rejects the combination rather than silently preferring one. clap only sees
flags, so `InstallArgs::validate_source_options` repeats the check against the
effective policy before any work starts; otherwise a lane that enabled the rule
through the environment would meet the contradiction as a mid-install error.

The environment variable treats any value other than an empty string, `0` or
`false` as on, case-insensitively. Exporting the variable expresses an
intention, and reading `yes` as off would remove a protection the caller asked
for.

`quiet` and this rule travel together as `deps::SourcePolicy`. Both are
decisions about how a run reacts to an absent artefact, and threading two
booleans through the same signatures would let them drift apart. The policy is
resolved once, in `main`, and passed down.
`InstallArgs::forbids_source_fallback` reads the process environment, so
consulting it at each decision point would read ambient state repeatedly within
a single installation.

Refusals are not counted. `InstallMetrics` records successful installs only,
and adding failure categories is not a matter of four more fields: the file is
unversioned JSON and the loader maps any parse failure to a default, so a file
written by an older installer would be silently replaced by zeroes. That
compatibility decision is
[issue #422](https://github.com/leynos/whitaker/issues/422), deliberately
separate from the refusal itself.

Each installation that selects a suite source prints the path it took on
standard output, through the writer the caller injected rather than through
`println!`. A dry run returns before the selection and prints nothing:

```text
whitaker-installer: suite-source=prebuilt
```

The value is `prebuilt` or `source`. It is additive rather than a replacement.
`install-whitaker` infers the path by matching the wording of the installer's
fallback notice, which a rephrasing would break silently, and it keeps doing
so; the marker gives it a second and stable signal. Dropping the scan in favour
of the marker alone would let a source build the marker missed pass as
`prebuilt`, so both stay.

The two signals are on different streams, and a consumer has to read the right
one. The marker is on standard output, alone, so it can be parsed. Every
diagnostic, including the fallback notice and the unavailable-artefact line,
goes to standard error through `write_stderr_line`.

The rolling release is why this exists. It is republished on every push to
`main`, so a consumer whose install starts during a republish can miss an
archive that is present moments later. In continuous integration a source build
is a defect rather than a degraded mode, so the right response is to fail and
retry.

## Publishing

Before publishing, run the full validation suite:

```sh
make publish-check
```

This builds each package and every lint library in a production-like
environment, without the `prefer-dynamic` flag used during development, and
packages the crates for inspection. It runs no tests: the coverage job is the
single execution of the suite per pull request, as described in "One execution
of the test suite per pull request" above.

[issue-180]: https://github.com/leynos/whitaker/issues/180
[whitaker-run-33748602187]: https://github.com/leynos/whitaker/actions/runs/33748602187
[whitaker-run-33756048103]: https://github.com/leynos/whitaker/actions/runs/33756048103
[whitaker-run-35825720438]: https://github.com/leynos/whitaker/actions/runs/35825720438
[whitaker-run-35825656071]: https://github.com/leynos/whitaker/actions/runs/35825656071
[whitaker-run-35834924110]: https://github.com/leynos/whitaker/actions/runs/35834924110
[whitaker-run-35831488853]: https://github.com/leynos/whitaker/actions/runs/35831488853
[whitaker-issue-457]: https://github.com/leynos/whitaker/issues/457
[whitaker-run-33410178021]: https://github.com/leynos/whitaker/actions/runs/33410178021
[whitaker-run-33369228466]: https://github.com/leynos/whitaker/actions/runs/33369228466
[whitaker-run-33345742967]: https://github.com/leynos/whitaker/actions/runs/33345742967
[whitaker-run-33340945546]: https://github.com/leynos/whitaker/actions/runs/33340945546
[whitaker-run-33322310248]: https://github.com/leynos/whitaker/actions/runs/33322310248

## Test timeouts: four tiers, outermost last

Four independent timers can end a test run, each set somewhere different. A run
that dies without an obvious cause is nearly always one of them, so it is worth
knowing which is which and in what order they can fire. The canonical statement
of the rule lives in the `generate-coverage` README in
[`leynos/shared-actions`][shared-actions-coverage]; this section records what
this repository sets, what each value is sized against, and where the third
tier went.

| Tier                     | What it bounds                     | Where it is set                             | Current value                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------ | ---------------------------------- | ------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Per-test `slow-timeout`  | one test                           | `.config/nextest.toml`, both profiles       | 300 s default; 20 m for ordinary serialized UI and no-default-feature builds; 30 m for isolated package checks; 75 m for parser-pin, nested example-build, the nested-Cargo parity test, the suite driver smoke test and whole UI harness fixtures; 120 m for the alias UI fixture, the trybuild compile contracts and `rstest_helper_should_be_fixture::ui::trybuild_fixtures_compile_without_diagnostics`; 30 m for toolchain-installing behaviour tests |
| nextest `global-timeout` | the whole test run                 | `.config/nextest.toml`, both profiles       | 300 m                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Cargo watchdog           | one `cargo` invocation, wall clock | not used here, see below                    | absent                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Job `timeout-minutes`    | the whole job                      | `ci.yml` and `coverage-main.yml`, job level | 335 m for every lane that runs the suite                                                                                                                                                                                                                                                                                                                                                                                                                   |

*Table: the timers that can end a run, innermost first.*

Each tier must sit above the one before it. Within the innermost tier the
per-harness overrides are a floor scheme, not independent budgets: a test may
exceed the base allowance only because a more specific override raises it, so a
new allowance has to clear the tier below it as well as the one above.

### Paying for nested builds before the timed run

Several tests compile inside their own deadline: the trybuild compile
contracts, the lint-library builds of the Dylint harnesses, and the
nested-Cargo checks. The first run on a cold target directory paid for every
dependency inside one test's allowance. `make warm-test-builds`, a prerequisite
of `make test`, moves that cost out of the timed run. It builds each nextest
pass's test binaries with that pass's own environment, features and `RUSTFLAGS`
(`TEST_PASS_ENV`, `MAIN_PASS_RUSTFLAGS` and `CORE_PASS_RUSTFLAGS`, which
`make test` reads too), so the timed run finds them fresh. It then runs the
tests in `NESTED_BUILD_FILTER` once, because a plain `--no-run` leaves
trybuild's own build tree empty: the `whitaker-common` contract took 58 s after
`--no-run` and 2 s on the next run.

To check that a pass reuses the build, run the target twice with
`WARM_RUNNER="cargo-nextest nextest run --cargo-verbose"`. The second run prints
`Fresh` for every unit and no `Compiling` line. `make coverage`,
`make coverage-build` and `make trybuild-contracts` set `WARM_RUNNER=true`,
because they run their own builds (instrumented ones, or the contract tests
themselves) that a plain build would not match. When a test starts compiling
through nested Cargo into a directory that outlives it, add it to
`NESTED_BUILD_FILTER`. A test that builds into a per-run directory it removes
afterwards (the macro-aware parity and feature-matrix tests, the suite smoke
test and the `whitaker-common` packaging test) stays out: running it early
would fill nothing its timed run could reuse.

### What was missing

Three of the four were absent or partial before this was written, and the gaps
compounded rather than sitting apart.

No profile set a base `slow-timeout`. nextest's own default reports a slow test
without ever terminating it, so an ordinary hung test was reported slow forever
on every lane, and only the job timer could end it.

The named exceptions were bounded. A custom profile inherits
`[profile.default]`, and when a custom profile is selected nextest still
consults `[[profile.default.overrides]]`, applying a matching default override
ahead of the selected profile's own scalar setting. So the 30 m toolchain and
20 m Dylint allowances did reach the `ci` profile, which is what the Windows
lane runs. What nothing bounded was every test those two overrides do not name.

Neither profile set a `global-timeout`, so nothing bounded the whole run.

The Windows lane declared no `timeout-minutes`, inheriting GitHub's six-hour
default. That left the outermost tier missing as well: a hung test there could
have burned six hours before anything stopped it, and the cancellation would
have discarded the log.

### Both profiles state their own budgets

Each profile now declares its own base `slow-timeout` and `global-timeout`, and
`ci` restates the toolchain, dylint, and parser-pin build-script allowances as
its own overrides. None of that is required for the run to be bounded: `ci`
would inherit all of it.

It is repository policy, for two reasons. `ci` is the profile that includes the
toolchain-installing behaviour tests the default profile excludes, so it is the
profile with the longest tests, and the budgets that govern the lane belong
where a reader of that profile will find them. Restating them also makes a
later divergence between the two profiles explicit rather than silent, since a
changed default would otherwise change CI without touching the `ci` section.

The no-default-feature regression test checks the library in a nested Cargo
invocation with an isolated target directory, so it rebuilds dependencies
instead of reusing artefacts from the workspace test run. It exceeded the
300-second base allowance while compiler admission was heavily queued. The
20-minute allowance and shared nested-Cargo test group leave room for a cold
build without letting it compete with the parser-pin fixtures.

The package-isolated checks also invoke Cargo with separate targets: one checks
that a crate builds without the Dylint driver feature, and the other checks
that Fluent bundles reach the package tarball. Their 30-minute allowance puts
them in the same serial nested-Cargo group as the parser-pin and
no-default-feature builds.

The macro-free parity test and the suite driver smoke test have the same shape:
each stages a built library and then runs nested `cargo clippy` or
`cargo dylint` builds, so both join the shared serial nested-Cargo group, and
neither retries because a retry repeats every nested build. The parity test
measured 1,451 seconds in a run where compiler admission was heavily queued,
against the 300-second base bound, so a 30-minute allowance looked generous. A
later run was killed at that 30-minute bound with admission queued even deeper,
so it now takes the 75-minute build-sized allowance. The smoke test needed that
from the start: it was killed at the base bound, and a measured 30-minute
attempt was still waiting for compiler admission to clear for the consumer
`cargo check` inside its second `cargo dylint` run. Each keeps a lane of its
own rather than sharing one filter: the smoke test runs on the suite package,
and the parity filter names one test in the lint crate.

The contract holds that policy, and its failure messages say so rather than
claiming nextest requires it.

The ordinary serial UI group has a 30-minute bound. The installer UI case
measured 235 seconds and timed out at the 300-second base allowance on Windows.
The wider allowance lets nested UI builds finish under contention while still
terminating a stalled test. Thirty minutes rather than twenty, because the
group's trailing name terms also capture
`cross_process_lock_contention_and_release`, which waits up to 25 minutes for
the lock a real holder is holding; a 20-minute bound terminated it mid-wait.
The example-harness lock is keyed by the canonical effective Cargo target
directory. Resolution prefers Cargo's `.rustc_info.json` marker, then an
absolute `CARGO_TARGET_DIR`, and finally the profile output directory inferred
from the test executable. Relative overrides are ignored because Cargo resolves
them from its invocation directory, which may differ from the test process. The
lock directory is stored inside the resolved target, so differing `TMPDIR`
values cannot split locks for a shared target. Test processes that share build
artefacts share one lock and serialize, while independent target directories
use independent locks. The direct acquisition regression test shares this
serialized UI group because it exercises the target-scoped lock used by fixture
builds.

The alias UI fixture in `no_unwrap_or_else_panic` exceeded its 20-minute
allowance while rebuilding its lint library through nested Cargo and waiting
for compiler admission. A retry began the same build again and was cut short by
the whole-run timeout. It was raised to 75 minutes, and a later attempt expired
at that bound for the same reason while the admission pool reported itself
healthy with 100-200 compiler groups queued, so it now shares the 120-minute
build-sized allowance the trybuild contracts use. It still takes no retry, so
one queued build can finish without repeating its setup.

The same crate's whole `ui::ui` harness reached the 150-minute global deadline
with a retry rebuilding the lint library while Cargo waited for the shared
package-cache lock. It now gets one 75-minute build attempt in the same serial
UI group, without retries that would repeat the nested build.

The `trybuild_fixtures_compile_without_diagnostics` test in
`rstest_helper_should_be_fixture` exceeded its 75-minute bound in the later
240-minute run. At the timeout, it had reached
`tests/ui/collection_zero_diagnostic.rs`; nested Cargo was still building
fixture dependencies, and its `trybuild000` compile request was 50 slots back
in a healthy admission queue. Give this test one 120-minute attempt with no
retries so the same queued build can finish without repeating its setup.

#### Each setting's first match wins

Overrides are consulted in file order, not by specificity. For a given test and
a given setting, nextest applies the first override that both matches the test
and configures that setting, and precedence is evaluated separately for every
setting, so an override that says nothing about a setting does not shadow it.
That is a per-setting rule rather than a per-test one, and it is easy to get
backwards when reading a long override table.

A later allowance is therefore inert for any test an earlier override already
names *and configures that setting for*. The 120-minute allowance above, the
75-minute allowance for `example_compiles_without_diagnostics`, and the
75-minute alias-fixture allowance were all shadowed in the default profile by
the 20-minute override for the ordinary serial UI harnesses, because that
filter still listed them and also configured `slow-timeout`. The `ci` profile
was unaffected only because its ordinary override never named those tests, so
their specific overrides were reached first.

Keep a test in the ordinary `serial-dylint-ui` filter only when that filter's
20-minute `slow-timeout` is appropriate. Tests with longer allowances remain
excluded from that filter. Their later overrides must configure both
`slow-timeout` and `test-group`, because nextest resolves each setting
independently. Adding those tests to the ordinary filter would make its
20-minute timeout shadow their longer allowances, while omitting `test-group`
from a later override would leave them unserialized.

Every other discovered trybuild compile contract rebuilds fixture crates
through nested Cargo. In a cold workspace, the Bumpy Road public API contract
timed out on three 20-minute attempts; the final attempt reached its pass
fixture after 15 minutes of nested compilation. Retrying restarted that
expensive build without producing a result. A later full run exceeded the
45-minute allowance while Cargo waited on package-cache and compiler-admission
queues. The Bumpy Road contract no longer pays that cost. Its `pass` case made
`trybuild` run `cargo build`, and the generated project merged the crate's
whole Dylint dev-dependency graph, so a cold target recompiled 139 to 148
seconds of dependencies for two tiny fixtures. Its fixtures were removed in
favour of the existing `tests/analysis_behaviour.rs` public-path test and a
`compile_fail,E0432` doctest on `normalize_settings`. The other discovered
compile contracts therefore share a 120-minute allowance and disable retries,
leaving one build more time to reach its fixtures without repeating the same
work.

The six parser-pin build-script integration cases run in the serial
nested-Cargo group and each use a fresh temporary target directory. The
exact-pin case performs both `cargo check` and `cargo run`; a traced run
completed in 591 seconds after waiting on the shared package-cache lock. A
later full run exhausted the 30-minute allowance while compiler admission had a
large queue, then exceeded the 45-minute allowance during the same kind of
contention. The 75-minute allowance accounts for that observed wait, and the
group prevents these fixtures from competing with the no-default-feature build.

### The clocks do not start together

Comparing the configured numbers is not enough, because the timers start at
different moments and cover different work.

The job timer starts when the job starts, before the checkout, the toolchain
setup and the build, and it is still running through whatever follows the
suite. nextest's global timeout starts only once tests begin. A ceiling merely
above the whole-run budget still cancels the job before nextest can report an
overrun, and a cancellation discards the log that would have explained it.

Hitting the global timeout does not stop the run instantly either. nextest
follows its ordinary termination procedure: on Unix it signals the process
group and waits `slow-timeout.grace-period`, five seconds here, before killing
it. On Windows termination is immediate and the grace period is ignored for
timeouts. That allowance is seconds rather than minutes, but it is not zero,
and the contract reads it from the configuration so a profile that raised it
raises the requirement too.

So the requirement is the whole-run budget, plus the five-second grace period
and a minute of margin for nextest to terminate the run, plus fifteen minutes
for the build and the steps either side of the suite, plus a fifteen-minute
margin above that sum. The margin is there because a ceiling equal to the sum
it contains cancels the job at the moment the innermost timer would have
reported the overrun, and the report is the only thing that makes an overrun
actionable. That is 300 m + 65 s + 15 m + 15 m, or 331 minutes 5 seconds, which
`required_ceiling` computes for both profiles.

The ceiling is not that requirement. It is pinned separately at 335 minutes, a
policy value above it: the derivation accepts any ceiling at or above the
requirement, so the value is pinned as well, to stop a lane drifting to a
number nobody chose.

This section first said 70, which is below the requirement once the
fifteen-minute margin is counted. That number was chosen before the margin was
written down, so it has been corrected rather than kept as a special case.

### What the values are sized against

The 300 m whole-run budget responds to a full run under the 240 m limit.
Nextest reported 1,846 of 1,852 tests run, with 1,845 passing (one after
retry), one timed out, and five skipped. Fail-fast left six tests not run. The
timed-out
`rstest_helper_should_be_fixture::ui::trybuild_fixtures_compile_without_diagnostics`
test reached `tests/ui/collection_zero_diagnostic.rs` while its nested Cargo
build was still waiting in the healthy compile-slot queue. Its per-test
allowance rises from 75 m to 120 m without retries. The 60 m increase to the
whole-run budget covers the 45 m per-test increase and leaves 15 m for the
remaining fixtures; the workflow ceiling rises with it so the job can report a
nextest overrun. The preceding 150 m run completed 1,841 tests; the 110 m run
completed 1,834 tests, and the earlier 85 m runs reached 1,842 and 1,846 tests.

The remaining trybuild compile contracts had a 75 m allowance. One local run
measured 51 minutes 39 seconds in a single nested fixture build while compiler
admission was saturated, and terminated the first case 47 seconds later, so the
allowance has to cover a cold fixture project and the cases after it rather
than the cases alone. It is now 120 m, matching the fixture suite, which still
bounds a genuinely hung fixture.

The example-compilation test in `rstest_helper_should_be_fixture` also exceeded
its 20 m per-test allowance during the recovery run: Cargo built the library,
then timed out while building the example. Its retry passed after 764 seconds.
The 75 m override covers both nested builds and retains the existing retry for
transient UI failures.

The `string_continuation_style` UI entries take the ordinary 30 m allowance and
do not get a narrower one of their own. Four entries run, one per locale, and
together they were measured at 31.3 s warm in isolation and 157.7 s inside the
full suite. They are `tests::ui::{ui, ui_cy, ui_gd, ui_fallback}` in the
crate's **lib** target, not a `tests/ui.rs` integration target: `src/lib.rs`
declares the suite with `#[path = "../tests/support/tests.rs"]`, which in turn
declares `#[path = "ui.rs"] mod ui;`. So the `test(tests::ui::)` clause of the
broad Dylint override matches all four, and the `(binary(ui) & test(=ui))`
clause does not apply, because the crate has no integration target named `ui`.

A narrower allowance for a harness the broad entry already matches would have
to be declared **before** it, because nextest applies each setting from the
first matching override; an entry placed after is inert for those tests.
Nothing in the contracts forbids that:
`crates/whitaker_lint_core/tests/nextest_ui_filter.rs` locates the broad entry
by its group and its integration clause rather than by position, and
`nextest_profile_test.py` keys each required entry by its exact filter string.
The fixtures share the broad entry's allowance anyway, because one entry for
the lane keeps the period, the group, and the retry policy together. An entry
placed after the broad one is effective for a harness the broad clause does not
select, which is how a crate with several `tests/ui.rs` harnesses gets a
whole-binary allowance without widening the exact-name clause.

The 15 m allowance for work outside nextest's window is measured, from the
worst of several runs rather than one:

| Lane              | Worst suite step | Worst whole job | Outside the step | Run         |
| ----------------- | ---------------- | --------------- | ---------------- | ----------- |
| `coverage-upload` | 614 s            | 785 s           | 171 s            | 33824606032 |
| `coverage-check`  | 481 s            | 576 s           | 95 s             | 34070807851 |
| `windows-compat`  | 845 s            | 1,099 s         | 254 s            | 34070807851 |

*Table: measured suite-step and whole-job durations, read across 38 successful
`coverage-main.yml` runs and 8 of `ci.yml`.*

None of those was a genuinely cold run, which is why the allowance is 15 m
against a worst observation of 254 s rather than something close to it. One run
is not a measurement of the cold case; it is the coldest run seen so far.

### The tier that is absent, and why

The canonical section has four tiers because the shared `generate-coverage`
action wraps its `cargo` invocation in a wall-clock watchdog, defaulting to
1,800 s. This repository does not use that action: `coverage-main.yml` explains
that it hard-codes `cargo llvm-cov --workspace` with no way to exclude crates,
and this suite cannot run a bare `--workspace` build. Coverage runs through
`make coverage` instead, so there is no watchdog and no third tier.

That absence is asserted rather than assumed. A lane that adopted the action
without setting `RUN_RUST_CARGO_WAIT_TIMEOUT` would inherit the 1,800 s default
underneath a 300 m nextest budget, which is exactly the inversion the canonical
section exists to prevent, and it would do so silently. The contract therefore
fails if either the action appears or the variable is set, so adopting it needs
this section updated in the same change.

### The contract

`tests/workflow_contracts/timeout_ordering_test.py` asserts the ordering by
value, over every step in every workflow that runs the suite, in both the
`.yml` and `.yaml` extensions. Its readings live alongside it: the lane
discovery in `suite_lanes.py`, which is the half that reads the workflow files;
the command matching in `suite_commands.py`, which judges a step's script and
touches no filesystem at all; the nextest arithmetic in `timeout_budgets.py`
over the duration grammar in `nextest_durations.py`; the profile pins in
`nextest_profile_test.py`; the lane discovery driven with supplied documents in
`lane_discovery_test.py`; and the readings driven with controlled
configurations in `timeout_reading_test.py`. The details of its shape below are
deliberate.

It enumerates every suite-running step, including those in jobs that declare no
ceiling, so a missing `timeout-minutes` shows up as a lane with no budget
rather than as no lane at all. That is how the Windows lane's absent ceiling
went unnoticed.

It parses `.config/nextest.toml` with `tomllib` rather than matching its text.
A text match finds a key inside a comment, inside a `filter` string, or in a
table nextest never consults. The commented-out `global-timeout` is the case
that matters most, because this contract requires that tier to be present: a
scraping reader would go on reporting a budget somebody had switched off, and
the four-tier contract would pass with three. Parsing also keeps a profile's
own table separate from its overrides, which is what lets the base allowance be
asserted on its own.

It reads durations through humantime's grammar rather than a subset of it,
because that is what nextest reads them with. humantime sums a sequence of
value-and-unit pairs, so `2h 30m` and `1m30s` are durations; a value may carry
a fraction with whitespace tolerated around the point, so `1.5m` and `1 . 5 m`
are both ninety seconds; `wk`, `wks`, `yr` and `yrs` are units alongside the
longer spellings; whitespace inside the number is ignored, so `1 0s` is ten
seconds; and a bare `0` needs no unit at all. An earlier reader took a single
pair from `ms`, `s`, `m` or `h` and would have refused configuration the runner
accepts, which is a manufactured failure rather than a caught one. The grammar
and the arithmetic live in `nextest_durations.py`; the unit spellings, their
scaling, and the exact values live in `nextest_units.py`, which
`nextest_durations.py` imports and whose `UNIT_SECONDS` it re-exports for
callers. Both are measured against humantime 2.3.0, the version the lockfile of
the pinned cargo-nextest release resolves, and `nextest_duration_test.py` pins
every unit by name rather than sampling them, because one wrong entry would
leave every ordering above comparing two plausible wrong numbers.

That arithmetic is bounded as well as exact. humantime accumulates in 64-bit
unsigned integers and checks every multiplication and addition, so a duration
can be refused for its size as readily as for its spelling, and the bound is
not one number: `18446744073709551616s` is one step past the range, while
`18446744073709551615ns 18446744073709551615ns` names about 1,169 years, far
inside the seconds range, and is refused all the same, because the second value
overflows the nanosecond accumulator before it is carried into seconds.
Python's integers have no such bound, so the reader carries humantime's checks
explicitly. Without them it would report a budget for a configuration nextest
refuses at startup, and every ordering asserted above it would be a comparison
of a number nothing in the tree produced.

The carry is where that bound is easiest to get wrong, because one mechanism
has to give two answers. humantime declines to normalize a nanosecond part of
exactly one second and leaves it to the conversion that follows, which carries
it and aborts rather than erroring when the carry overflows. So
`18446744073709551615s 500ms 500ms` is refused while `0.5s 0.5s` is one second,
and both are pinned: a reader made merely stricter to refuse the first fails
the second, and one that drops the carry accepts the first and reports a
duration a second past the ceiling.

Its digit class is `[0-9]` rather than `\d`, which in Python matches every
Unicode decimal digit. humantime matches `'0'..='9'` and nothing else, so an
Arabic-Indic numeral, alone or sitting inside an otherwise ordinary number, is
a duration this reader would convert happily and nextest would refuse at
startup. The whitespace class stays Unicode-aware, because humantime skips on
`char::is_whitespace`, which is too.

It matches the whole command line rather than a prefix. `make test-doc`,
`make test-glibc-baseline` and `make test-workflow-contracts` all begin with a
suite command's text and none of them runs the suite, so a prefix match would
bind them to budgets they do not run under. The exclusion holds only for a line
that runs one of those and nothing else: `make test-doc; make test` begins with
a non-suite command and goes on to run the suite, and excluding it by prefix
left it bound to no ceiling and reported nowhere. The line, rather than the
matched command, is what it keeps, because `NEXTEST_PROFILE=ci` on that line is
what decides which profile's budgets a lane is judged against.

It folds backslash continuations before judging a line. A command split across
two physical lines is still one command, so reading `make test \` and
`NEXTEST_PROFILE=ci` as separate lines reported a lane whose command carried no
profile, and that lane would then be held to the default profile's budgets
rather than to the ones it runs under.

It also refuses a step that names a suite command without plainly running one.
`if false; then make test; fi` keeps the text and runs nothing, which would
drop that lane from the contract silently and take its ceiling with it;
`make test || true` runs the suite but discards its verdict. Neither is judged
as an invocation, and both are reported, because a contract that cannot tell
what a line does should say so rather than guess.

It pins the condition each lane carries. A skipped step runs no suite, so none
of the budgets above says anything about it: `if: false` on the step or on its
job would leave a lane that looks bounded and is not, and so would a plausible
condition that quietly excluded the event the lane exists for. The conditions
are pinned by value rather than tested for falsity, because YAML parses `false`
to a boolean and enumerating falsy spellings would miss the plausible ones
anyway. `coverage-check` legitimately runs on pull requests only, because
`coverage-main.yml` covers the trunk. `windows-compat` skips only the push to
`main`, which `ci.yml` runs for `linux-full`'s compiler cache alone (see "Who
writes the compiler cache"), and still runs on every pull request and dispatch.
The lane coordinates are compared both ways, so a lane appearing without an
entry fails too.

It pins each override's whole entry, not its budget alone. An override that
raises a per-test allowance and names no `test-group` leaves the tests it
covers running concurrently against the shared target directory, which is the
race the groups exist to stop, and a group named but not declared in
`[test-groups]` is a configuration nextest refuses at startup. So each
override's `test-group` and `retries` are asserted alongside its
`slow-timeout`, each group is pinned at `max-threads = 1`, since any other
count parses and serializes nothing, and every group any override names is
checked against the declarations. The retry backoff and delay are pinned with
the count, because the Dylint UI harnesses retry a transient Windows rename
failure and `crates/whitaker_lint_core/tests/nextest_ui_filter.rs` requires the
key.

It discovers the compile-contract tests rather than listing them. A test that
drives `trybuild` invokes a nested cargo build, so it costs what a build costs
and the base per-test allowance is the wrong order of magnitude for it. The
current discovery finds nine tests across `common/tests/public_api_contract.rs`,
`crates/whitaker_sarif/tests/api_contract.rs`, `installer/tests/ui.rs`,
`crates/whitaker_test_macros/tests/ui.rs`,
`crates/rstest_helper_should_be_fixture/tests/ui.rs`, and the root
`tests/ui.rs`. Three of those binaries are named `ui`, but their test functions
have different names. For example, `whitaker-installer`'s test is in a binary
named `ui` but is not itself named `ui`, so the `(binary(ui) & test(=ui))`
clause never reached it. It ran under the base 300-second allowance, passed at
235 seconds, and timed out at 300.216 seconds on the Windows lane, cancelling
the run. A handwritten list would have had the same hole, and a discovery that
stops recognizing the call would sweep a smaller set silently, so finding
nothing is a failure rather than a pass.

Eight of the tests are members of the capacity-one `serial-trybuild-contracts`
group: `ortho_config_and_clap_derives_compile_together`,
`dependency_check_result_contract_is_public`,
`fixture_expansion_lint_attribute_contract`,
`public_const_api_works_in_const_context`,
`release_packaging_error_is_non_exhaustive`,
`renamed_common_apis_are_public_and_legacy_names_stay_removed`,
`renamed_sarif_api_is_public_and_legacy_names_stay_removed`, and
`sha2_0_11_pre_migration_patterns_fail_to_compile`. Trybuild writes under
`target/tests/trybuild`, separate from Dylint's `debug` and `debug/examples`
artefacts, so this group can run alongside the capacity-one `serial-dylint-ui`
group. The ninth, `trybuild_fixtures_compile_without_diagnostics`, stays in
`serial-dylint-ui`: it shares `ExampleHarnessLock` with the
`rstest_helper_should_be_fixture` example-harness tests, and a separate group
would let the two contend until the lock's six-minute ceiling expired under a
queued nested build. That group still covers Dylint UI tests, those
example-harness tests and `integration_exclusion`. The independence inventory
for issue #513 records the target, environment and lock checks behind this
split.

`tests/workflow_contracts/nextest_group_test.py` holds that boundary in both
profiles: the eight contracts must match no `serial-dylint-ui` override, and
the ninth must keep its own override in that group. Answering the first
question with a real `cargo nextest list` would compile the workspace, so
`tests/workflow_contracts/nextest_filter.py` evaluates a filter expression
against what is known about a test instead. It belongs to the workflow
contracts and has no other callers: code that can afford a listing should take
one, because Nextest remains the authority on what a filter selects. The guard
passes each contract's package, binary and kind from `COMPILE_CONTRACTS`, and a
contract test checks that table against the source tree, because a name alone
cannot rule out an override such as `binary(integration_exclusion)`. The reader
treats a predicate it has no data for, such as `default()`, as unknown rather
than as a miss. It does the same for matchers that need Nextest's own engines:
every regular expression and every glob with a metacharacter, because `re` and
`fnmatch` disagree with Rust's `regex` and `globset` crates on patterns both
accept. Its only definite answers come from comparing exact strings. It raises
`ValueError` on syntax outside its grammar, including the `+` and `-`
operators, so a guard built on it errs towards reporting a capture.
`nextest_filter_property_test.py` checks it against an independent oracle over
generated expression trees.

It drives the lane discovery with workflow documents rather than only with the
files. `_declared_jobs` takes parsed documents and reads the repository's own
only when given none, so `lane_discovery_test.py` can put a job with no
ceiling, a step running the suite twice, and a malformed job through the same
reading. The tree carries none of those shapes. Reading the files is the one
place the module touches the filesystem, and it fails with a named
`WorkflowLoadError` carrying the file's name rather than skipping it: a
workflow the contract cannot read is one whose lanes it cannot judge, and
skipping it would report a repository with fewer lanes than it has. The other
two inputs follow the same pattern. `nextest_config.py` is the one place the
nextest configuration is read, and a missing, unreadable, undecodable or
malformed file fails there as `NextestConfigurationError` naming the file; no
module reads it at import. `rust_source_texts` in
`compile_contract_allowance_test.py` is the one place the Rust sources are
read, failing as `RustSourceError`, and the compile-contract discovery is a
query over what it returns. `contract_inputs_test.py` drives both boundaries
over inputs the tree does not have.

The discovery in `rust_functions.py` attributes a `trybuild::TestCases` call to
the function whose body holds it, found by balancing braces with comments and
literals blanked, and a helper in the same file passes the call on to every
`#[test]` that calls it, wherever the helper is declared. The ordering
arithmetic reads a custom profile the way nextest does: `ci` consults every
`[[profile.default.overrides]]` entry after its own and takes the default
`slow-timeout` only when it declares none, so a longer default-only override
fails `ci`'s ordering too. Whether a profile terminates a test no override
matches is still read from its own table alone.

It pins the values the tables above state as well as ordering them: the base
`slow-timeout` on both profiles compared as a whole table, the 300 m whole-run
budget, both overrides' whole `slow-timeout` including the grace period, and
the 335-minute ceiling on every suite lane. The ordering assertions hold for a
range of values, so on their own they would let any of these drift to a number
nobody chose while still passing. The grace period is pinned for the same
reason it is read: the watchdog and the ceiling above it are sized to cover
exactly that wait, so dropping it would leave them covering a wait that no
longer happens and a test being killed without it.

It compares each job's ceiling against the profile that lane actually runs.
`make coverage` re-enters `make test` without a profile, so it runs under
`default`; only the Windows lane passes `NEXTEST_PROFILE=ci`. The value is read
whole, so `NEXTEST_PROFILE=ci-long` is not taken for `ci`, and a lane selecting
a profile `.config/nextest.toml` does not declare fails the contract.

That reading is complete only while the variable is never set another way, so
`nextest_profile_test.py` sweeps all three `env` scopes, workflow, job and
step, and requires that none of them names `NEXTEST_PROFILE`. A job-level
declaration would put every lane in that job under `ci` while the reader still
judged them under `default`, and nothing would fail, because both profiles
carry a full set of values and the comparison would simply succeed against the
wrong ones.

The sweep decides by key membership and reads no value, because a declaration
masks the outer scopes whatever it holds, and blank has two spellings that
parse differently: `NEXTEST_PROFILE: ""` is the empty string and a valueless
`NEXTEST_PROFILE:` is None. A reader testing for truth, or for `is not None`,
covers the quoted spelling and walks past the valueless one.
`profile_declaration_test.py` drives the sweep with documents this tree does
not contain, over both blank spellings and a named one at each of the three
scopes, because workflows that declare the variable nowhere agree with a sweep
that reads nothing.

Finally, `timeout_budget_properties_test.py` states what must hold for values
this repository does not use: a duration is its number times the length of its
unit, a composite is the sum of its pairs, the required ceiling never falls
when the budget it covers rises, and it always sits strictly above that budget.
Bounded cases pin the numbers in the tree; these catch an arithmetic change
that agrees with them and with nothing else.

[shared-actions-coverage]: https://github.com/leynos/shared-actions/blob/main/.github/actions/generate-coverage/README.md

## Toolchain updates

`rust-toolchain.toml` pins `nightly-2026-05-28`. Dependabot's `rust-toolchain`
entry in `.github/dependabot.yml` (directory `/`, daily, the `rust-toolchain`
label alone, one `minor-and-patch` catch-all group) opens a pull request when a
newer toolchain exists. Review it like any other change: CI builds and tests
the project on the new toolchain. Dated nightly versions carry no SemVer
meaning, so whether Dependabot groups a bump or opens it alone depends on how
it classifies the version; both are normal. The entry sets no cooldown:
Dependabot's toolchain fetcher publishes no release date, so a cooldown would
delay nothing.

The whitaker pin is coupled to more than the toolchain file.
`nightly-2026-05-28` goes with the `ra_ap_syntax` parser snapshot, the Dylint
and `clippy_utils` revisions, `installer/clippy-snapshot.toml` and the
documents that name it. A bare Dependabot bump therefore will not build on its
own: when the pull request appears, move those revisions and files in the same
change. Dependabot cannot express the coupling, so the pull request is the
signal that a coordinated update is due.

The entry carries no `dependencies` label on purpose. The Dependabot automerge
workflow requires that label (`required-label` defaults to `dependencies`) and
merges a green pull request that has it, so a toolchain bump, which needs the
coupled revisions moved by hand, must not merge unattended.

The scheduled [Clippy nightly-gap monitor](#clippy-nightly-gap-monitor) reports
how far Clippy's own nightly is ahead of Whitaker's, but it neither moves the
pin nor proves a move safe. Treat it as an early-warning signal for starting
the coordinated update above, not as a replacement for it.
