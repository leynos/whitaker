# Whitaker 0.3.0 migration guide

This guide covers source-breaking public API changes when upgrading library
consumers from the 0.2.x line to Whitaker 0.3.0. The release standardizes
Rust-facing identifiers on en-GB-oxendict spelling. Existing consumers must
update source references to the replacement names below; compatibility aliases
are not provided for the removed spellings.

## Migration scope

Most changes affect Rust imports, type names, field access, and method calls.
They do not change the SARIF 2.1.0 serialized representation. Serde renames
keep the JSON keys `artifacts` and `artifactLocation`, so no serialized-data
migration is needed.

Four changes affect the diagnostics a suite user sees rather than an API a
library consumer calls.
[`string_continuation_style`](#string_continuation_style) is new and
experimental, so the prebuilt suite reports source-line joins only in a
workspace that lists it under `[whitaker] experimental` in `dylint.toml`. (A
suite built locally with `whitaker-installer --experimental` enables every
experimental lint by default.)
[`bumpy_road_function` and `conditional_max_n_branches`](#macro-provenance-in-existing-lints)
now judge macro-generated code by the origin of each token, so a workspace can
report different complexity findings on unchanged source.
[`no_std_fs_operations`](#unknown-no_std_fs_operations-keys) now reports an
unknown key in its `dylint.toml` table instead of silently discarding every
exclusion the table sets.
[`macro_aware_cognitive_complexity`](#macro_aware_cognitive_complexity) is
experimental, so the prebuilt suite reports it only in a workspace that lists
it under `[whitaker] experimental` in `dylint.toml`, again with the
`--experimental` local build as the exception.

## Per-lint opt-in for experimental lints

Experimental lints now ship inside every suite, including the prebuilt one, and
each runs only where a workspace names it
([ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md)). Installer and
library consumers should note:

- `whitaker-installer --experimental` still builds the suite from source, now
  with `experimental-enable-all`, which starts every experimental lint enabled.
  A prebuilt install no longer needs it, and CI no longer needs a source build
  to use one experimental lint.
- `--lint <experimental crate>` no longer requires `--experimental`; naming the
  crate is the opt-in.
- `InstallerError::ExperimentalLintRequiresFlag` is removed. Match arms naming
  it must be deleted; the installer no longer produces that failure.
- `whitaker_installer::resolution::validate_crate_names` takes only the names.
  The `CrateResolutionOptions` argument is gone because validation no longer
  depends on `experimental`.
- The suite's `experimental-macro-aware-cognitive-complexity`,
  `experimental-rstest-helper-should-be-fixture` and
  `experimental-string-continuation-style` features remain for this release as
  aliases of `dylint-driver`. The lints are always compiled in; stop passing
  the per-lint features.
- A misspelt name under `[whitaker] experimental` stops the run with an error
  that names it. An unlisted experimental lint is declared but passless, so a
  leftover `#[allow(…)]` stays silent while a leftover `#[expect(…)]` reports
  an unfulfilled expectation.
- An installer released before 0.2.12 prunes an unrequested standalone library
  only when its compiled-in crate list names the crate, so a library for a
  newer crate survives beside the suite and Dylint registers that lint twice.
  Installer 0.2.12 and later prune every unrequested library staged for the
  toolchain. Consumers that install through
  `leynos/shared-actions/.github/actions/install-whitaker` should use installer
  0.2.12 or later on an action revision that pins it (`leynos/shared-actions`
  #672 or later). See [#565](https://github.com/leynos/whitaker/issues/565).

## Root `whitaker` package

The root package is now the `whitaker` command-line application. It still
declares a library target, but that library is the CLI's own application
boundary — the `adapters`, `cli`, `diagnostics`, and `ports` modules — rather
than the shared support APIs 0.2.x consumers imported from the `whitaker`
crate. Those APIs are no longer available there.

The shared support APIs and the `dylint-driver` feature moved to
`whitaker_lint_core`, which exposes the `config`, `lints`, and `testing`
modules plus a `hir` module behind that feature. Import the same items from the
new crate path:

```rust
use whitaker_lint_core::SharedConfig;
```

Depend on `whitaker_lint_core` when shared configuration, lint templates, or
test helpers are what the consumer actually needs; it is not published to
crates.io, so reach it through a path or Git dependency. Consumers that use one
lint should depend on that lint crate directly.

`whitaker-installer` is unchanged in this respect. It continues to own
installation and lint staging, and the root `whitaker` command drives
installation through it.

## `whitaker_common` APIs

Update the locale helper import and calls:

```rust
use whitaker_common::i18n::normalise_locale;

let locale = normalise_locale(Some("en-GB"));
```

becomes:

```rust
use whitaker_common::i18n::normalize_locale;

let locale = normalize_locale(Some("en-GB"));
```

The complete function mapping is:

| 0.2.x name         | 0.3.0 name         |
| ------------------ | ------------------ |
| `normalise_locale` | `normalize_locale` |
| `rasterise_signal` | `rasterize_signal` |

Update complexity-signal rasterization in the same way. The deprecated
`rasterise_signal` compatibility wrapper is removed; callers must use
`rasterize_signal`:

```rust
use whitaker_common::complexity_signal::rasterize_signal;

let signal = rasterize_signal(function_lines, segments)?;
```

### `suggest_decomposition` now reports analysis failures

`suggest_decomposition` previously suppressed malformed intermediate state and
returned no advice. It now returns `Result` so callers choose their own
reporting policy:

```rust
use whitaker_common::{DecompositionContext, suggest_decomposition};

let suggestions = suggest_decomposition(&context, &methods)?;
```

The failure type is `whitaker_common::DecompositionError`, which is newly
re-exported at the crate root. Callers that treated the query as infallible
should propagate the error or map it onto their own diagnostic. Observability
for the failure now belongs to the calling adapter, not the domain query.

## `bumpy_road_function` API

Rename the settings normalizer at its import and call sites:

```rust
use bumpy_road_function::analysis::{normalize_settings, Settings};

fn normalized(settings: Settings) -> Settings {
    normalize_settings(settings)
}
```

The old `normalise_settings` function is replaced by `normalize_settings`.

The complete settings mapping is:

| 0.2.x name           | 0.3.0 name           |
| -------------------- | -------------------- |
| `normalise_settings` | `normalize_settings` |

## Lint crate exports

Every lint crate previously re-exported its whole driver module with
`pub use driver::*;`. That glob also exposed Dylint macro expansion glue, which
has no documentable source location, so each crate now re-exports only its
documented lint surface:

```rust
use no_expect_outside_tests::{NO_EXPECT_OUTSIDE_TESTS, NoExpectOutsideTests};
```

The lint constant and lint type keep their names and stay behind the same
`dylint-driver` feature gate. Loading the compiled lint library through Dylint
is unaffected; only the undocumented compiler-internal items that the glob used
to expose are gone.

In `module_must_have_inner_docs`, the parser snippet newtypes (`StrWrapper`,
`SourceSnippet`, `AttributeBody`, `MetaList`, and `ParseInput`) are now crate
private. They were parser plumbing rather than a supported consumer interface.
The lint declaration and lint type remain exported. Issue #69 later replaced
the snippet parser with HIR attribute inspection and deleted those newtypes
outright; `StrWrapper` survives as private message-argument plumbing.

That change also narrows one diagnostic. The parser read source text, so it
could report an inner attribute written before the documentation whatever its
kind. The HIR adapter reports only attributes whose user-written span the
compiler still holds. `#![recursion_limit = "…"]` is the common case: it keeps
no span, so a module whose first inner attribute is a recursion limit and whose
second is `//!` is now accepted rather than reported. Every lint-level
attribute keeps a recoverable span and is still reported. An active `cfg_attr`
is reported too, but its span covers only the injected meta item, so the
underline starts partway into the line rather than at `#!`. If your workspace
relied on the old report for `recursion_limit`, move the attribute below the
documentation or accept the narrower guarantee.

## `whitaker_suite` entry point

`whitaker_suite::register_lints` was a `pub unsafe extern "C"` function. The
exported `register_lints` symbol is still present in the cdylib, which is what
Dylint resolves when it loads the suite, but the Rust function is no longer
part of the crate's public surface. Library code that registered the suite
itself should call the safe helper instead:

```rust
use whitaker_suite::register_suite_lints;

register_suite_lints(&mut store);
```

`whitaker_suite::suite_lint_decls` is also now a `const fn`, so callers may use
it in constant contexts.

## `whitaker_sarif` APIs

The SARIF model uses `Artefact` and `ArtefactLocation` for Rust identifiers.
Update type imports and values as follows:

```rust
use whitaker_sarif::{Artefact, ArtefactLocation};

let artefact = Artefact {
    location: ArtefactLocation {
        uri: "src/main.rs".into(),
        uri_base_id: None,
    },
    mime_type: Some("text/x-rust".into()),
};
```

The complete type mapping is:

| 0.2.x name                         | 0.3.0 name                         |
| ---------------------------------- | ---------------------------------- |
| `whitaker_sarif::Artifact`         | `whitaker_sarif::Artefact`         |
| `whitaker_sarif::ArtifactLocation` | `whitaker_sarif::ArtefactLocation` |

Update renamed fields and builder methods at the same time:

```rust
use whitaker_sarif::{Artefact, ArtefactLocation, PhysicalLocation, RunBuilder};

let physical_location = PhysicalLocation {
    artefact_location: ArtefactLocation {
        uri: "src/main.rs".into(),
        uri_base_id: None,
    },
    region: None,
};

let run = RunBuilder::new("tool", "0.3.0")
    .with_artefact(Artefact {
        location: ArtefactLocation {
            uri: "src/main.rs".into(),
            uri_base_id: None,
        },
        mime_type: None,
    })
    .build();

assert_eq!(run.artefacts.len(), 1);
assert_eq!(physical_location.artefact_location.uri, "src/main.rs");
```

The field and method mappings are:

| 0.2.x name                           | 0.3.0 name                           |
| ------------------------------------ | ------------------------------------ |
| `Run.artifacts`                      | `Run.artefacts`                      |
| `PhysicalLocation.artifact_location` | `PhysicalLocation.artefact_location` |
| `RunBuilder::with_artifact`          | `.with_artefact`                     |

The Rust names change while the SARIF wire names remain fixed. The
`Run.artefacts` field carries `#[serde(rename = "artifacts")]`, and the
`PhysicalLocation::artefact_location` field carries
`#[serde(rename = "artifactLocation")]`. Consequently, serialized JSON still
uses the SARIF 2.1.0 keys `artifacts` and `artifactLocation`; no update to
stored SARIF data or downstream SARIF readers is required.

### Type-3 refinement additions

Run 1 (roadmap item 7.3.2) adds the Type-3 refinement pass and changes four
`whitaker_sarif` items that library consumers can observe. Each change is
source-breaking, so it is listed with its before and after form.

`SarifResult.baseline_state` becomes a typed value rather than a string, so an
unknown state can no longer reach the model:

```rust
// Before: any string was accepted.
let result = ResultBuilder::new("WHK002")
    .with_baseline_state("updated")
    .build();

// After: only the SARIF vocabulary is representable.
use whitaker_sarif::BaselineState;
let result = ResultBuilder::new("WHK002")
    .with_baseline_state(BaselineState::Updated)
    .build();
```

`SarifResult.partial_fingerprints` becomes a `BTreeMap`, so the fingerprint
keys serialize in a deterministic order. Code that inserted into the map keeps
working; code that relied on `HashMap` iteration order does not, and that order
was never stable. The guarantee covers key ordering only: two logs whose
results or other fields differ are still different documents.

`WhitakerProperties.cosine` becomes `Option<f64>`, because `0.0` is a
meaningful cosine and an absent score needed a representation of its own:

```rust
// Before
if properties.cosine >= threshold { /* ... */ }

// After
if properties.cosine.is_some_and(|cosine| cosine >= threshold) { /* ... */ }
```

`whitaker_sarif` also gains the Run 1 vocabulary: the `BaselineState` enum, the
`RefinementKind` enum, the `AST_PASS_TOOL_NAME` and `TOKEN_PASS_TOOL_NAME`
producer names, and the `AST_HASH_KEY`, `TOKEN_HASH_KEY` and
`WHITAKER_FRAGMENT_KEY` fingerprint keys. All are additive.

In `whitaker_clones_core`, `NormalizedTree::new` takes both the parsed span and
the covering span, and exposes `covering_span()`. `TokenFragment::new` takes a
`FragmentLocation`: the previous constructor accepted a file URI and did not
take a span at all, and a token fragment recorded no byte extent, so
`FragmentLocation` is what adds that span to the constructor. `AstPassConfig`
no longer exposes `tool_name()`: the emitter always labels Run 1 with
`AST_PASS_TOOL_NAME`, so the producer name is not configuration.

The refinement query no longer records the Run 1 counters. It still reaches
lowering telemetry, because `refine_candidate_pairs` lowers through
`lower_span` and that function records its own `lower_span` metrics on every
call. `refine_candidate_pairs` returns a `Refinement` holding the pairs, one
`PairClassification` per physical pair and the number of fragments lowered, and
it records no metrics. Reporting is a separate, explicit call:

```rust
// Before: refinement recorded its own counters.
let refined = refine_candidate_pairs(&input, &config)?;
let run = emit_run1(&input, &refined, &config)?;

// After: read the results, report the counts where you choose to, then emit.
let refined = refine_candidate_pairs(&input, &config)?;
record_refinement_metrics(&refined);
let run = emit_run1(&input, refined.pairs(), &config)?;
```

`RefinedPair` also no longer carries `baseline_state()` or `refinement()`:
those are SARIF vocabulary and the emitter maps the outcome to them.

Both crates set `publish = false`, so these changes affect in-workspace
consumers only.

## `string_continuation_style`

`string_continuation_style` is new in 0.3.0 and experimental. Every suite
contains it, but unless the suite is a local `--experimental` build it runs
only in a workspace whose `dylint.toml` lists it (see
[Per-lint opt-in for experimental lints](#per-lint-opt-in-for-experimental-lints)):

```toml
[whitaker]
experimental = ["string_continuation_style"]
```

Once listed, the workspace starts reporting source-line joins:

```rust
let message = "first fragment \
               second fragment";
```

The suggestion rewrites the literal as
`concat!("first fragment ", "second fragment")`, which preserves the value and
makes the fragment boundary explicit. The replacement is offered as
`MaybeIncorrect` by default, so `cargo fix` leaves it for a human to accept.

The lint is silent for a whole crate when that crate could substitute the bare
`concat` or a format-macro name with its own definition: a `macro_rules!` or
`macro` definition, a `use` that binds such a name, a glob import, or a
`#[macro_use] extern crate`. That is deliberate. Detection is syntactic and
crate-wide, so it can silence the lint where the name could not actually have
collided, but it never rewrites working code into a call to something else.

A workspace that has opted in and wants to narrow the diagnostics can configure
the lint in `dylint.toml` at the workspace root:

```toml
[string_continuation_style]
applicability = "manual"
excluded_crates = ["my_cli_app"]
excluded_paths = ["my_app::legacy_text"]
```

`applicability = "manual"` is the default and keeps the rewrite a hint. Setting
it to `"machine"` makes the fix machine applicable, so `cargo fix` can apply it
unattended. `excluded_crates` and `excluded_paths` take Rust identifiers with
underscores rather than Cargo package names with hyphens; the latter exempts a
module and everything nested beneath it.

The lint offers no rewrite for a file outside the workspace root, or for a
generated file beneath the target directory. Those files are build output or
dependencies, so a suggestion would point at code the user does not maintain.
If a build invokes the compiler from a directory other than the workspace root,
or does not run the linter through Cargo, the workspace cannot be located; the
lint then treats every literal as generated and reports nothing rather than
guessing. Run the linter from the workspace root, as `cargo dylint` does.

See
[`string_continuation_style` in the users' guide](users-guide.md#string_continuation_style)
for the full behaviour, including which format macros are recognized and which
literals are left alone.

## Unknown `no_std_fs_operations` keys

An unknown top-level key in `[no_std_fs_operations]` now produces a warning
instead of discarding every exclusion in that table. Before 0.3.0 the table
denied unknown fields, so one key written for a newer suite made the whole
table fail to parse and the exclusions silently stopped applying.

A known key with an invalid value still discards the whole section, and the
warning reports the parse error. The difference is deliberate: a wrong-typed
`excluded_paths`, for example, cannot be applied as written, while an unknown
key simply belongs to a suite revision this one does not know.

The warning names the package version and the suite revision:

```plaintext
warning: Ignoring unknown key(s) "future_option" in [no_std_fs_operations] for no_std_fs_operations 0.3.0 (revision 1a2b3c4).
```

`WHITAKER_SUITE_REVISION` supplies the revision. Release packaging and CI set
it from the checked-out commit, and an installer source build derives it from
its own checkout, appending `+dirty` when that checkout has uncommitted
changes. A build that cannot resolve a revision reports `unknown` rather than
guessing.

No configuration change is required. A workspace that wants to stop the warning
should either update the suite to a revision that understands the key, or
remove the key from `dylint.toml`.

See
[`no_std_fs_operations` in the users' guide](users-guide.md#no_std_fs_operations)
for the configuration reference.

## Macro provenance in existing lints

Two existing lints now use the provenance classifier introduced with
`macro_aware_cognitive_complexity`. The same construct is therefore judged by
where it was written rather than by which macro expansion happens to surround
it.

Provenance is decided for the construct, not for each of its operands. The
operands of an authored condition are still counted as written, so an operand a
macro expansion supplies inside that condition keeps its current weight.
Charging generated operands nothing is tracked in
[#622](https://github.com/leynos/whitaker/issues/622), and this release makes
no claim about it.

`bumpy_road_function` previously stopped its traversal at any expression a
macro produced. Code written as a macro argument, such as a `matches!` arm or a
guard, therefore contributed no complexity at all. In 0.3.0 the lint descends
through generated expressions and measures the authored code they wrap, while
the generated structure still contributes neither predicates nor nesting depth.
A function can consequently cross the weighted `threshold` after upgrading even
though none of its own lines changed.

`conditional_max_n_branches` previously inspected every `if`, `while`, and
`match` guard predicate regardless of origin. It now skips a conditional whose
own `if` or `while` node a macro manufactured, and judges a match guard by the
origin of the guard expression. Authored predicates remain checked when they
arrive as a macro argument or pass through an identity macro, and rustc
lowering for source syntax such as `while`, `for`, `?`, and `async` stays
transparent. A workspace that relied on a report for a generated predicate such
as `assert!(a && b && c)` should raise `max_branches` or fix the call-site
predicate instead.

Neither change alters the configured weightings, the diagnostic wording, or the
lints' public API.

## `macro_aware_cognitive_complexity`

`macro_aware_cognitive_complexity` is new in 0.3.0 and experimental. Every
0.3.0 suite contains it, but unless the suite is a local `--experimental` build
it runs only in a workspace whose `dylint.toml` lists it (see
[Per-lint opt-in for experimental lints](#per-lint-opt-in-for-experimental-lints)):

```toml
[whitaker]
experimental = ["macro_aware_cognitive_complexity"]
```

For a local build that enables every experimental lint, or to build the crate
alone, use the installer:

```sh
whitaker-installer --experimental --individual-lints \
  --lint macro_aware_cognitive_complexity
```

The lint reports a body whose authored cognitive complexity exceeds
`max_complexity`, which defaults to 25, Clippy's default. It reproduces Clippy's
`cognitive_complexity` arithmetic over a filtered node set, so a macro-free
body scores exactly as Clippy scores it, while complexity written inside a
macro definition body is left to the macro author.

A workspace that opts in and does not want every diagnostic can raise the limit:

```toml
[macro_aware_cognitive_complexity]
max_complexity = 30
```

See
[`macro_aware_cognitive_complexity` in the users' guide](users-guide.md#macro_aware_cognitive_complexity)
for the scoring rules and the full configuration table.

## Installer dependency query

`whitaker_installer::deps::check_dylint_tools` now returns
`Result<DylintToolStatus>` so callers can distinguish a missing or unpinned
tool from a failed availability query. Propagate the result before deciding
whether to install:

```rust
let status = check_dylint_tools(&executor)?;
if !status.all_installed() {
    install_dylint_tools(&executor, &status)?;
}
```

The error enum also adds `InstallerError::DependencyCheck`. Update exhaustive
matches on `InstallerError` to handle this query failure. A missing tool or a
version mismatch remains a successful query with a `false` status field.
Unexpected command failures or version output without a semantic version now
return an error instead of being treated as permission to install.

## Installer bootstrap and wrappers

This release makes the Dylint driver bootstrap reproducible. Whitaker no longer
lets Dylint clone public Clippy to build its driver; the installer provisions a
verified Clippy snapshot instead, and never falls back to public Clippy. See
[ADR 0009](adrs/adr-0009-verified-clippy-snapshot-for-the-dylint-driver-bootstrap.md)
for the rationale and
[the users' guide](users-guide.md#the-installed-dylint-bootstrap) for the
behaviour.

### Regenerate existing wrappers

The `whitaker` and `whitaker-ls` wrappers no longer embed `DYLINT_LIBRARY_PATH`
or toolchain paths. They call `whitaker-installer run -- ...`. Wrappers written
by an earlier release do not do this, so re-run `whitaker-installer` to
regenerate them. The run also provisions the verified Clippy snapshot and writes
`bootstrap.json` beside it.

### `whitaker ls` replaces the `whitaker-ls` script

The root `whitaker` command now provides `ls` itself, so an install run by the
root binary writes no wrapper scripts at all: it is already the `whitaker`
executable, and a generated `whitaker-ls` script would need a separately
installed `whitaker-installer`. Replace `whitaker-ls` with `whitaker ls`:

```sh
# Before 0.3.0
whitaker-ls

# From 0.3.0
whitaker ls
```

`whitaker ls --json` is also available. The legacy `whitaker-installer install`
command still writes both scripts, so a machine that installs through it keeps
working unchanged; only the root binary's install path omits them.

### The `run` subcommand

`whitaker-installer run -- ARGS...` runs `cargo dylint` with `ARGS` passed
through unchanged. It overwrites `DYLINT_LIBRARY_PATH`, `DYLINT_CLIPPY_REPO`,
and `DYLINT_DRIVER_PATH` for the child process, and passes every other
variable, including `RUSTC_WRAPPER` and `RUSTFLAGS`, through. It requires the
`cargo-dylint` on `PATH` to report the Dylint release the bootstrap was built
for (6.3.0).

### Offline installs

Pass `--clippy-snapshot-bundle FILE` to install a Clippy snapshot bundle, with
its `.sha256` sidecar beside it, instead of downloading the published one. The
bundle is verified exactly as a downloaded one is, which allows offline and
air-gapped installs.

### Skipping the wrappers

Users who relied on `--skip-wrapper` should use the `DYLINT_LIBRARY_PATH`,
`DYLINT_CLIPPY_REPO`, and `DYLINT_DRIVER_PATH` exports that the installer now
prints. Without the wrappers, let one `cargo dylint` run finish before starting
others, because nothing else serializes the first driver build.

### Library API changes

Crates that depend on `whitaker_installer` see these changes:

- The public `bootstrap` and `clippy_snapshot` modules are new.
- `InstallerError` gains the `ClippySnapshot`, `Bootstrap`, and
  `InstallationRecord` variants. Update exhaustive matches on `InstallerError`.
  `InstallationRecord` reports that the successful staging path could not be
  persisted; the root CLI treats it as fatal because forwarding depends on that
  record, while the legacy installer warns and continues.
- The CLI gains `Command::Run(RunArgs)`. Update exhaustive matches on
  `Command`.
- `output::DryRunInfo` replaces its `skip_deps`, `skip_wrapper` and `no_update`
  fields with one `skip: SkipFlags` field, matching the `InstallArgs` grouping
  below. Move the values into that field and read them through it:

  ```rust
  // Before 0.3.0
  let info = DryRunInfo {
      // ... other fields ...
      skip_deps: args.skip_deps,
      skip_wrapper: args.skip_wrapper,
      no_update: args.no_update,
  };

  // From 0.3.0
  let info = DryRunInfo {
      // ... other fields ...
      skip: SkipFlags {
          skip_deps: args.skip.skip_deps,
          skip_wrapper: args.skip.skip_wrapper,
          no_update: args.skip.no_update,
      },
  };

  if info.skip.skip_deps {
      // ...
  }
  ```

  The rendered dry-run text is unchanged; only the struct's shape moves.
- `wrapper::generate_wrapper_scripts` takes one argument, `dirs`, instead of
  two. The `library_path` argument is removed because the wrappers no longer
  embed it:

  ```rust
  let result = generate_wrapper_scripts(&dirs)?;
  ```

## UI test harness builds with `--frozen`

`whitaker_lint_core::testing::ui` now compiles the lint library with
`--frozen`, so that build resolves dependencies from local data and neither
reaches the network nor updates `Cargo.lock`. A wholly offline test run
additionally needs `CARGO_NET_OFFLINE=true` and a prepared Dylint driver.
Crates that use the harness must fetch their dependencies before running tests:

```sh
cargo fetch --locked
cargo test
```

A cold cache or a `Cargo.lock` that disagrees with `Cargo.toml` now fails with
a Cargo resolution error rather than downloading the missing crate. The
`--frozen` change alone needs no source edit, but the harness moved with the
0.3.0 package split: call sites importing `whitaker::testing::ui` must depend on
`whitaker_lint_core` and import `whitaker_lint_core::testing::ui` instead. A
CI job that relied on the test run to fetch dependencies must add the fetch
step.

## Installer Rust APIs

The installer API also changes in 0.3.0. Update implementations of `BaseDirs`
to use its shorter method names:

| 0.2.x method          | 0.3.0 method      |
| --------------------- | ----------------- |
| `home_dir()`          | `home()`          |
| `bin_dir()`           | `executables()`   |
| `whitaker_data_dir()` | `whitaker_data()` |

`InstallArgs` groups related fields into `lint_selection`, `execution` and
`skip` values:

| 0.2.x field        | 0.3.0 field                       |
| ------------------ | --------------------------------- |
| `individual_lints` | `lint_selection.individual_lints` |
| `experimental`     | `lint_selection.experimental`     |
| `cranelift`        | `execution.cranelift`             |
| `dry_run`          | `execution.dry_run`               |
| `skip_deps`        | `skip.skip_deps`                  |
| `skip_wrapper`     | `skip.skip_wrapper`               |
| `no_update`        | `skip.no_update`                  |

The clap groups are flattened, so command-line flags and their spellings are
unchanged.

The install metrics rate accessors now return integer permille (`u64`, from 0
to 1000) instead of floating-point rates:

| 0.2.x method      | 0.3.0 method               |
| ----------------- | -------------------------- |
| `download_rate()` | `download_rate_permille()` |
| `build_rate()`    | `build_rate_permille()`    |

Each unit is a tenth of a percentage point: 333 permille represents 33.3%. Both
accessors are ordinary functions rather than `const` items, because they work
out the rate from the counters at runtime. Code written against an earlier
development build of 0.3.0 that called them in a `const` context has to move
the call to runtime.

Packaging functions now borrow their parameter structs. Pass a reference to
`package_artefact`, `package_installer` and `package_dependency_binary`:

```rust
// Before 0.3.0
package_artefact(artefact_params)?;
package_installer(installer_params)?;
package_dependency_binary(dependency_params)?;

// From 0.3.0
package_artefact(&artefact_params)?;
package_installer(&installer_params)?;
package_dependency_binary(&dependency_params)?;
```

`ClippySnapshotError::invalid` and `ClippySnapshotError::io` borrow their path
argument. Earlier development builds of 0.3.0 took it by value, so pass a
reference:

```rust
// Earlier 0.3.0 development builds
let error = ClippySnapshotError::invalid(path, "archive is missing");

// From 0.3.0
let error = ClippySnapshotError::invalid(&path, "archive is missing");
```

The binstall metadata helpers `load_cargo_toml()` and
`extract_binstall_table()` (available to tests and the `test-support` feature)
now return `Result<toml::Table, String>`. Propagate or handle these errors
instead of assuming the manifest and metadata table are present:

```rust
// Before 0.3.0
let manifest = load_cargo_toml();
let binstall = extract_binstall_table(&manifest);

// From 0.3.0; the caller returns Result<_, String>.
let manifest = load_cargo_toml()?;
let binstall = extract_binstall_table(&manifest)?;
```

For example, update method names, field access and packaging calls at the
caller:

```rust
// Before 0.3.0
let home = base_dirs.home_dir();
let experimental = args.experimental;
let rate_percent = metrics.download_rate() * 100.0;
package_installer(params)?;

// From 0.3.0
let home = base_dirs.home();
let experimental = args.lint_selection.experimental;
let rate_permille = metrics.download_rate_permille(); // 333 represents 33.3%.
package_installer(&params)?;
```
