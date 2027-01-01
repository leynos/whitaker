# Whitaker Rust Dylint Workspace — Lint Suite Design and Roadmap

> [!NOTE]
> Follow-on design work now lives in focused companion documents for newer
> phases, including the
> [brain trust lints design](brain-trust-lints-design.md), the
> [clone detector design](whitaker-clone-detector-design.md), the
> [rstest fixture and test hygiene lints](lints-for-rstest-fixtures-and-test-hygiene.md),
> [ownership shape lints design](ownership-shape-lints-design.md), the
> [async-trait architecture hygiene Dylint suite design](async-trait-architecture-hygiene-dylint-suite-design-for-whitaker.md),
> the
> [test-support dead-code and masked-expectations design](technical-design-for-test-support-dead-code-and-masked-dead-code-expectations.md),
> and the
> [Whitaker and cargo-compile-hygiene technical design](whitaker-and-cargo-compile-hygiene-technical-design.md).
> Use this document for the foundational suite conventions and those
> companion documents for later phase-specific architecture and rollout work.

This single document consolidates the workspace design, the seven core lints
(with the **revised conditional rule**), the separate `no_unwrap_or_else_panic`
lint crate, a feasibility study for a **Bumpy Road** detector, and a phased
**roadmap**.

## 0) Objectives

- Provide seven Dylint rules as separate crates, plus an optional **aggregated
  suite** crate.
- Keep configuration simple via `dylint.toml` and workspace metadata.
- Offer robust UI tests and CI.
- Add an extra restriction lint: **`no_unwrap_or_else_panic`**.
- Explore an advanced maintainability signal (**Bumpy Road**) as an
  experimental lint.

## 1) Workspace layout

```text
<repo-root>/
├─ Cargo.toml                     # workspace + dylint metadata
├─ rust-toolchain.toml            # nightly pinned for lints
├─ dylint.toml                    # optional defaults per lint
├─ src/                            # root `whitaker` CLI and application ports
├─ crates/
│  ├─ whitaker_lint_core/          # internal compiler-private Dylint driver
│  ├─ function_attrs_follow_docs/
│  ├─ no_expect_outside_tests/
│  ├─ public_fn_must_have_docs/
│  ├─ module_must_have_inner_docs/
│  ├─ conditional_max_n_branches/     # revised: complex conditional detection
│  ├─ test_must_not_have_example/
│  ├─ module_max_lines/
│  └─ no_unwrap_or_else_panic/        # separate crate
├─ suite/                         # aggregated dylint library (optional)
├─ installer/                     # installer library and legacy binary
├─ common/                        # shared helpers for lints
└─ ci/                            # CI workflows
```

### Top-level `Cargo.toml`

```toml
[workspace]
members = ["crates/*", "suite", "installer", "common"]
resolver = "2"

[workspace.package]
edition = "2024"

[workspace.lints.rust.unexpected_cfgs]
level = "warn"
check-cfg = ["cfg(dylint_lib, values(any()))"]

[workspace.dependencies]
camino = "1"
dylint_linting = "6.3.0"
dylint_testing = "6.3.0"
serde = { version = "1", features = ["derive"] }
thiserror = "2"
toml = "0.9"

[workspace.metadata.dylint]
libraries = [ { git = "https://example.com/your/repo.git", pattern = "crates/*" } ]
```

> Pin a nightly in `rust-toolchain.toml` aligned with the targeted
> `dylint_linting` version.

### Phase 2 scaffolding

- Introduced `whitaker::lints::LintCrateTemplate`, generating canonical
  manifests and `lib.rs` boilerplate for new lint crates.
- The helper enforces crate-name hygiene, requires relative UI directories,
  and emits a default `whitaker::declare_ui_tests!` invocation to wire shared
  UI tests.
- Crate-name validation now rejects trailing separators, normalizes
  Windows-style separators to forward slashes, and refuses parent directory
  traversal, so template consumers stay within their crate boundaries.
- Workspace dependencies now surface `dylint_linting`, `dylint_testing`,
  `camino`, `serde`, `thiserror`, `toml`, and proxy crates such as
  `rustc_attr_data_structures` so lint crates can opt into shared versions via
  `workspace = true`.
- The workspace pins `nightly-2026-05-28` in `rust-toolchain.toml` and
  forces `-C prefer-dynamic` via `.cargo/config.toml`. Preferring dynamic
  std/core keeps `rustc_private` consumers (for example `rustc_driver` in
  Dylint) from pulling mixed static and dynamic runtimes, eliminating the
  duplicate symbol errors seen on newer nightlies while staying on a toolchain
  recent enough for `dylint_linting` 6.3.0.
- UI harness helpers now prepare the cdylib expected by the driver. Before each
  run, the harness copies `lib<crate>.so` to the `lib<crate>@<toolchain>.so`
  name derived from `RUSTUP_TOOLCHAIN`. The copy is skipped for synthetic crate
  names used by tests, so unit coverage can continue to inject stub runners
  without touching the filesystem.

## 2) Common crate (`common`)

Utilities shared by lints:

- **Attribute helpers:** doc vs non-doc; inner vs outer; detect `#[test]`-like
  attributes (`test`, `tokio::test`, `rstest`).
- **Context:** `in_test_like_context`, `is_test_fn`, `is_in_main_fn`.
- **Types:** `recv_is_option_or_result`.
- **Spans:** `span_to_lines`, `span_line_count`, `def_id_of_expr_callee`,
  `is_path_to`.
- **Visibility:** effective export check via `cx.tcx`/`effective_visibilities`.
- **Diagnostics:** `span_lint`, formatting helpers, suggestion utilities.
- **Paragraph I/O:** `paragraph` records per-statement definitions, kills,
  reads, kind-tagged in-place modifications, and guards, and composes them over
  a contiguous statement range for the paragraph lints.

### Implementation notes — Phase 1 delivery

- Adopted lightweight domain models rather than compiling against the unstable
  `rustc_*` crates. `Attribute`, `ContextEntry`, `SimplePath`, and `Expr`
  encode the data needed by early lints without tying the helpers to a specific
  compiler snapshot.
- Attribute helpers normalize paths into `Vec<String>` segments, allowing
  reusable matching logic for doc comments and test-like markers. This ensures
  future lints can extend the recognized attribute set without restructuring
  the API.
- Context detection operates on an explicit stack of `ContextEntry` frames. The
  helpers analyse the recorded attributes so callers can reason about ambient
  test contexts without leaking traversal state.
- Span utilities introduce `SourceLocation`/`SourceSpan` wrappers with
  validation, providing deterministic line counting and range projection for
  diagnostics while flagging inverted spans early.
- Diagnostics are constructed via a builder (`span_lint`) that gathers notes,
  help messages, and suggestions before emitting a concrete `Diagnostic`. The
  structure mirrors `rustc` concepts but keeps the surface area simple for unit
  and behaviour tests.
- The paragraph I/O model in `whitaker_common::paragraph` is generic over the
  local-identifier type, so it stays compiler-free and testable while the HIR
  adapter in `crates/single_binding_paragraph` instantiates it with
  `rustc_hir::ItemLocalId`. Its algebra is proved in `verus/paragraph_io_*.rs`,
  with `paragraph_io_summary.rs` as the module root.
- UI test harness helpers live in `whitaker_lint_core::testing::ui`. The
  helpers validate crate names and UI directories before invoking
  `dylint_testing::ui_test`, and expose `run_ui_tests!` plus
  `declare_ui_tests!` macros. The macros expand `env!("CARGO_PKG_NAME")` in the
  caller so dependent lint crates always pass their own names to the harness
  while publishing the canonical `ui` test without copying boilerplate. Tests
  inject stub runners via `run_with_runner` to cover happy and unhappy paths
  without touching the real filesystem.
- Path handling standardizes on a caret requirement anchored at `camino`
  v1.1.10. Transitive constraints currently resolve this to 1.2.1. This keeps
  the workspace benefiting from the maintenance fixes delivered since 1.1.6,
  including the `unexpected_cfgs`-warning resolution needed for lint workspaces.
- Shared configuration lives in `whitaker::config::SharedConfig`. The
  `load()` helper uses the Dylint loader for Whitaker itself, while
  `load_with()` accepts the caller's crate name plus an injectable loader so
  individual lint crates can read their matching tables in `dylint.toml` or
  tests can stub the source. `serde` defaults keep fields optional so teams can
  override only the `module_max_lines.max_lines` threshold (default 400)
  without rewriting the table. Unknown fields are rejected via
  `deny_unknown_fields` so configuration typos fail fast during deserialization.
- Unit and behaviour coverage lean on `rstest` fixtures and `rstest-bdd`
  scenarios (v0.5.0) to exercise happy, unhappy, and edge cases without
  duplicating setup logic.
- Adopt the rstest-bdd 0.5.0 stable release to eliminate alpha regressions
  whilst keeping compile-time validation consistent across lint crates.

### Localization infrastructure

- Adopt `fluent-templates` and `once_cell` as workspace dependencies,
  so each lint crate can load translated diagnostics without manual resource
  management. Both crates live in `[workspace.dependencies]` to keep versions
  aligned and to simplify adoption across current and future lints.
- Provide `common::i18n::Localizer`, a wrapper around the static loader that
  records when the fallback locale is used and surfaces missing message errors
  eagerly. The helper exposes convenience accessors for direct messages and
  Fluent attributes while supporting argument interpolation.
- Introduce `common::i18n::get_localizer_for_lint`, centralizing the
  environment/configuration resolution so lint crates share identical logging
  and fallback semantics. The helper reads `DYLINT_LOCALE`, applies workspace
  configuration, emits a debug summary, and returns the resolved `Localizer`.
- Wrap message resolution with `common::i18n::safe_resolve_message_set`, which
  delegates to `resolve_message_set` and captures failures in a single place.
  The wrapper logs the missing key at debug level and returns deterministic
  English strings, so lints can continue emitting diagnostics without panicking.
- Cache a `Localizer` inside each lint pass, so diagnostics can resolve
  translations at emission time without repeatedly negotiating locales. The
  lints supply structured arguments such as the offending attribute snippet or
  receiver type, keeping Fluent bundles free from ad hoc string formatting.
- Classify every lookup attempt as absent, clean, or a formatting failure.
  `Localizer` tries the requested locale and then `en-GB`; the first clean
  result wins. When no attempt is clean, the first formatting failure becomes
  `I18nError::Format` with the key, locale, and Fluent error text, and
  `MissingMessage` is reserved for a key absent from every attempted locale.
- Report each formatting failure to a per-lookup observer. The observer logs
  one `log::warn!` event naming the key, locale, and variables without argument
  values, and the safe helpers' collecting observer records it. A failure
  masked by a later locale is forwarded once to the lint's `report_bug`
  callback. ADR 0015 records that `log` is inert inside a Dylint cdylib, so
  production lint drivers pass `whitaker_lint_core::report_internal_warning`,
  which emits a spanless rustc warning; the log event remains a best-effort
  developer aid.
- Embed `.ftl` resources under `common/locales/<lang>/<crate>.ftl` through a
  project-owned registry. `common/build.rs` emits a sorted
  `(locale, file, source)` manifest with `include_str!`, and the registry
  builds one resource-owning concurrent `FluentBundle` per canonical locale on
  first use. Malformed resources, duplicate identifiers, and canonical locale
  collisions panic with the locale and file name. Embedding avoids runtime I/O
  and keeps CI deterministic.
- Ship an `en-GB` fallback plus `cy` and `gd` secondary locales that translate
  every lint slug. The additional bundles act as reference implementations for
  translators and drive behavioural coverage that exercises non-English
  lookups, including languages with richer plural categories, alongside
  fallback resolution.
- Keep Fluent resources compatible with the `fluent-syntax 0.12` parser shipped
  by `fluent-bundle 0.16`. Named term arguments triggered parser failures in
  the Welsh bundles, so the `cy` resources now inline select expressions and
  avoid helper terms when plural logic is required. This keeps localization
  coverage intact without requiring a dependency upgrade.
- Provide an `en-GB` fallback bundle that always loads. Additional locales live
  alongside it and enter the registry from the generated manifest. Messages use
  stable slugs such as `function_attrs_follow_docs` and its `.note` and `.help`
  attributes to mirror the structure used by `rustc`.
- Honour a `DYLINT_LOCALE` environment variable and a `dylint.toml` override in
  `SharedConfig`. The helper resolves the caller locale in the order: explicit
  argument, `DYLINT_LOCALE`, configuration entry, and finally the fallback.
  This keeps command-line, CI, and editor integrations predictable while
  enabling non-English smoke tests.
- Provide `common::i18n::resolve_localizer`, which returns a
  `LocaleSelection` capturing the chosen locale and its provenance. The
  resolver trims whitespace, skips empty candidates, and logs unsupported
  locales before falling back, so precedence remains observable without
  duplicating the lookup order.
- Exercise locale selection through `rstest-bdd` scenarios so explicit,
  environment, configuration, and fallback branches stay documented. The tests
  assert the resolved source to prevent precedence regressions.
- Emit structured diagnostics by formatting all human-facing text through the
  bundle before calling `span_lint`. Primary messages, labels, notes, and help
  text each source their own Fluent attribute, so translators do not wrestle
  with concatenated phrases. Suggestion titles and placeholders pass concrete
  arguments (`{ flag }`, `{ subject }`) rather than interpolated strings to
  maintain parity with `rustc`'s diagnostic pipeline.
- Extend the UI harness with a Welsh smoke test that exercises the
  `function_attrs_follow_docs` fixtures under `DYLINT_LOCALE=cy`. The harness
  continues to execute via `dylint_testing`'s JSON output to keep diagnostics
  machine-readable while proving non-English locales work end to end.
- Exercise localization helpers with `rstest-bdd` behaviour tests, using stub
  lookups to simulate missing translations alongside happy paths in English,
  Welsh, and Gaelic. This guarantees the Fluent arguments remain stable and
  protects the fallback code paths from regression.
- Add a `ftl_bundles_parse_successfully` integration test that iterates over
  every `.ftl` file with `FluentResource::try_new`. The test collects all
  bundles via `support::i18n_ftl::file_pairs`, surfaces parser errors alongside
  duplicate message identifiers, and panics with actionable file paths so
  malformed resources fail fast.
- Pair the parser check with a BDD module (`ftl_smoke_behaviour`) and a
  matching `i18n_ftl_smoke.feature` file. The scenarios assert discovery
  behaviour, cover representative happy/unhappy parse cases, and keep the smoke
  fixtures executable via `rstest-bdd`.
- Normalize Unicode isolation marks (`\u{2068}`/`\u{2069}`) inside behaviour
  assertions so tests remain readable while still verifying the formatted
  output that Fluent now emits for bidi safety.
- Widen the catalogue set to 35 locales, with `en-GB` as the source and
  `en-US` as a full copy that differs only in spelling. The locale directories
  remain the only production registry; `EXPECTED_TAGS` in
  `common/tests/i18n_catalogue_parity/rules.rs` is an independent test oracle,
  so a directory added or dropped by accident fails the suite. The
  [translator's guide](translators-guide.md) owns the shipped-locale list and
  the catalogue contract.
- Leave `branch_phrase` serving English, Welsh, and Scottish Gaelic only.
  Encoding plural and mutation rules for every language in Rust would move
  wording out of the catalogues and out of translators' reach, so every other
  locale selects on the numeric `$branches` and `$limit` arguments that
  `conditional_max_n_branches` already passes. The parity tests reject the
  pre-rendered phrases in any locale the helper cannot serve.
- Gate the catalogues with the `i18n_catalogue_parity` integration test, which
  parses each resource with `fluent-syntax` and walks the tree. It checks file,
  message, attribute, and term parity against `en-GB`; the variables each call
  site supplies; the plural categories of the installed `intl_pluralrules`
  release; frozen literals; and that every string renders through the embedded
  loader. It also compares every message and attribute byte for byte against a
  test-only `fluent_templates::static_loader!` kept as an independent oracle,
  rejects shipped tags that range-match each other, and renders every
  non-exception key in its own locale through
  `testing::render_without_fallback`, failing on `I18nError::Format`.
  Deliberate exceptions are tables in the test, named by locale and key. The
  older `common/tests/i18n_quality` suite described above is not a Cargo test
  target and does not run.
- Keep bidirectional control characters out of every catalogue. Diagnostics
  are framed by the compiler's own left-to-right text, and
  `normalize_fluent_output` removes Fluent's isolates, so a direction mark at
  the start of a message cannot set the paragraph direction. The translator's
  guide records the cost for right-to-left locales and the follow-up work.
- Match requested locales by whole tag only. A bare language such as `es`, or
  an unlisted region such as `fr-CA`, falls through to `en-GB` even though a
  related catalogue ships. This is recorded as a limitation, exercised by the
  parity tests, and left for a later negotiation rule.

## 3) Seven core lints (specs + sketches)

| Crate                         | Kind            | Summary                                                                                                               | Level |
| ----------------------------- | --------------- | --------------------------------------------------------------------------------------------------------------------- | ----- |
| `function_attrs_follow_docs`  | style           | Outer doc comments on functions must precede other outer attributes.                                                  | warn  |
| `no_expect_outside_tests`     | restriction     | Ban `.expect(…)` on `Option`/`Result` outside test/doctest contexts (per effective visibility of the enclosing item). | deny  |
| `public_fn_must_have_docs`    | pedantic        | Publicly exported functions require at least one outer doc comment.                                                   | warn  |
| `module_must_have_inner_docs` | pedantic        | Every module must start with a `//!` inner doc comment.                                                               | warn  |
| `conditional_max_n_branches`  | style           | Flag conditionals with more than the configured number of predicate branches; encourage decomposition.                | warn  |
| `test_must_not_have_example`  | style           | Test functions (e.g. `#[test]`, `#[tokio::test]`) must not ship example blocks or `# Examples` headings in docs.      | warn  |
| `module_max_lines`            | maintainability | Flag modules whose span exceeds 400 lines; encourage decomposition or submodules.                                     | warn  |

### Per-lint crate scaffolding

Each lint crate is a `cdylib` exposing a single lint. The shared structure
keeps dependencies aligned and ensures UI tests run uniformly.

```toml
[package]
name = "function_attrs_follow_docs"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
dylint_linting = { workspace = true }
rustc_hir = { workspace = true }
rustc_lint = { workspace = true }
rustc_middle = { workspace = true }
rustc_session = { workspace = true }
rustc_span = { workspace = true }
common = { path = "../../common" }

[dev-dependencies]
dylint_testing = { workspace = true }
whitaker = { path = "../../" }
```

Whitaker's workspace includes thin `rustc_*` proxy crates so generated lint
crates can depend on `rustc_private` APIs via `workspace = true` without
repeating the re-export boilerplate in each project.

> Swap the `name` per crate. Tests live under `tests/ui` with `dylint_testing`
> providing the harness.

### 3.1 `function_attrs_follow_docs` (style, warn)

Ensure function doc comments precede other **outer** attributes.

Sketch:

```rust
use dylint_linting::{declare_late_lint, impl_late_lint};
use rustc_hir as hir; use rustc_lint::{LateContext, LateLintPass};

declare_late_lint!(pub FUNCTION_ATTRS_FOLLOW_DOCS, Warn, "function attributes must follow doc comments");

pub struct Pass;
impl_late_lint! { FUNCTION_ATTRS_FOLLOW_DOCS, Pass,
  fn check_item<'tcx>(&mut self, cx: &LateContext<'tcx>, it: &'tcx hir::Item<'tcx>) {
    if let hir::ItemKind::Fn(..) = it.kind {
      let attrs = cx.tcx.hir_attrs(it.hir_id());
      common::check_doc_then_attrs(cx, it.span, attrs, "functions");
    }
  }
  fn check_impl_item<'tcx>(&mut self, cx: &LateContext<'tcx>, it: &'tcx hir::ImplItem<'tcx>) {
    if let hir::ImplItemKind::Fn(..) = it.kind {
      let attrs = cx.tcx.hir_attrs(it.hir_id());
      common::check_doc_then_attrs(cx, it.span, attrs, "methods");
    }
  }
}
```

Implementation details:

- The lint now maps `rustc_hir::Attribute` values into a small
  `OrderedAttribute` abstraction, so the ordering logic can be unit-tested
  without depending on compiler types. `AttrInfo::try_from_hir` records the
  span, whether the attribute is a doc comment (via `doc_str`), and whether it
  is outer by reading the attribute style (`AttrStyle`). It accepts `Unparsed`
  attributes directly, and `Parsed` attribute kinds whose user-written span is
  recoverable through `parsed_attribute_span`'s whitelist — `DocComment` is one
  such parsed kind, handled the same way as `Inline` and `MustUse` — so those
  attributes keep participating in ordering. `Parsed` kinds outside the
  whitelist return `None` and are excluded, whether they carry no span at all
  (such as `Cold`) or carry one that the ordering check deliberately does not
  recover (such as `AllowInternalUnsafe`). Inner attributes remain excluded
  from the ordering check in line with the implementation.
- `attribute_within_item` decides whether an attribute belongs to the item
  being checked. Because modern nightlies exclude outer attributes from the
  item's HIR span — they sit immediately before it rather than inside it — the
  check accepts a span either contained within the item span (older compiler
  behaviour, and inner attributes) or preceding it (outer attributes on current
  nightlies).
- `FunctionKind` labels free functions, inherent methods, and trait methods so
  diagnostics mention the affected item type explicitly.
- Diagnostics now rely on `LateContext::emit_spanned_lint`, highlighting the
  misplaced doc comment and adding a note on the attribute that must move
  behind it. The help message guides the developer to reposition the comment
  before other outer attributes.
- Behaviour-driven tests cover doc comments that already appear first, cases
  where they are misplaced, functions with no docs, and scenarios where inner
  attributes precede the docs. UI fixtures exercise free functions, methods,
  and trait methods to ensure the lint surfaces in each context, including
  explicit `#[doc = "..."]` attributes so attribute-based documentation is
  linted consistently.

### 3.2 `no_expect_outside_tests` (restriction, deny)

Forbid `.expect(…)` on `Option`/`Result` outside tests/doctests.

The lint inspects the crate-wide `Crate::is_doctest` flag, so doctest harnesses
produced by `rustdoc` bypass the check entirely. This keeps documentation
examples ergonomic while leaving the runtime lint strict.

Recognized test attributes now combine the built-in shortlist with an
`additional_test_attributes` array loaded from `dylint.toml`. These values are
stored as fully qualified paths (for example `my_framework::test`) and threaded
through the context collector so custom harness macros are treated like
first-party attributes when summarizing the traversal stack.

Sketch:

```rust
use rustc_hir::{Expr, ExprKind};

declare_late_lint!(pub NO_EXPECT_OUTSIDE_TESTS, Deny, ".expect() must not be used outside of test or doctest");
impl_late_lint! { NO_EXPECT_OUTSIDE_TESTS, Pass,
  fn check_expr<'tcx>(&mut self, cx: &LateContext<'tcx>, e: &'tcx Expr<'tcx>) {
    if let ExprKind::MethodCall(seg, recv, ..) = e.kind {
      if seg.ident.name.as_str() == "expect"
        && common::recv_is_option_or_result(cx, recv)
        && !common::in_test_like_context(cx, e.hir_id) {
        common::span_lint(cx, NO_EXPECT_OUTSIDE_TESTS, e.span, "`.expect(…)` outside tests");
      }
    }
  }
}
The implementation interrogates typeck results to confirm the method receiver
resolves to `Option` or `Result` by walking the ADT definition. A context
summarizer climbs the HIR parent stack collecting function, module, and impl
entries, then flags test scenarios when a recognized attribute or a
`cfg(test)` guard appears. Diagnostics lean on that summary: the primary
message is accompanied by notes that echo the enclosing function name and the
receiver type, plus a help hint that nudges developers toward explicit error
handling.

`cfg_attr(test, ..)` annotations are ignored unless they inject a `cfg(test)`
gate (for example, `cfg_attr(test, cfg(test))`). This distinction prevents
production-only functions that merely relax warnings or lints under test builds
from being misclassified as test code, eliminating a class of false negatives
observed during feature rollout.

**Test harness fallback.** When compiled with `--test`, the builtin
`#[test]` marker may be consumed by the Rust test harness before the lint sees
the function body. This occurs for async wrappers such as `#[tokio::test]`,
where the wrapper function still contains Tokio's runtime
`.expect("Failed building the Runtime")` call even though the original marker
has been rewritten into a sibling const descriptor. The fallback therefore
supplements direct attribute detection by checking whether the enclosing
function is paired with a harness-generated sibling `const` item whose symbol
name and source span match the function. If that descriptor is present, the
lint treats the function as test-only code. The broader module-name and
`tests/` path heuristics remain as secondary signals for conventional test
layouts. This recovery path only activates when `rustc` is running with the
test harness flag (`--test`), keeping production builds strict.

The following flowchart shows how `no_expect_outside_tests` decides whether a
function is treated as test-only code.

```mermaid
flowchart TD
    Start(["Encounter function item during linting"]) --> CheckFunction

    CheckFunction["Does any enclosing function item have a direct #[test]
    or supported test attribute, or a sibling const descriptor with a
    matching symbol and source-equal span?"]
    CheckFunction -->|Yes| MarkAsTest["Mark function as test"]
    CheckFunction -->|No| CheckConventions["Is the code inside a module named test/tests or a file path under tests/?"]

    CheckConventions -->|Yes| MarkAsTest
    CheckConventions -->|No| NotTest["Treat function as non-test"]

    MarkAsTest --> ApplyLintRules["Allow .expect(…) usage inside recognized tests"]
    NotTest --> ApplyNonTestRules["Apply no_expect_outside_tests rules (disallow .expect(…) here)"]
```

*Figure 2: Flowchart showing how function items are classified as tests during
linting.*

Behaviour-driven unit tests exercise the summarizer in isolation, covering
plain functions, explicit test attributes, modules guarded by `cfg(test)`, and
paths added via configuration. UI fixtures demonstrate the denial emitted for
ordinary functions and the absence of findings inside `#[test]` contexts.

### 3.3 `public_fn_must_have_docs` (pedantic, warn)

Any effectively exported function must have a doc comment.

Sketch uses `effective_visibilities` and `has_outer_doc`.

### 3.4 `module_must_have_inner_docs` (pedantic, warn)

Warn when a module fails to open with an inner doc comment such as `//!` or
`#![doc = "…"]`. Teams must explain a module's purpose before adding
configuration attributes or code so that readers understand the file without
scrolling.

**Implementation (2026-11-11).** The lint inspects every `ItemKind::Mod`
definition that originates from source (macro-expanded modules are skipped to
avoid flagging generated helper modules). It reads the attributes the compiler
has already parsed with `cx.tcx.hir_attrs(item.hir_id())` and keeps only the
records whose spans lie within `module.spans.inner_span`; that containment
filter separates inner attributes from attributes on the module declaration.
Documentation is identified with `Attribute::doc_str().is_some()`, which covers
`//!`, `/*! … */`, and `#![doc = "…"]`. `#![doc(hidden)]` lowers to a `Doc`
attribute without a doc string, so it is not documentation. Parsed attribute
kinds contribute a record only when their user-written span is recoverable:
`DocComment`, `Doc`, and `Deprecated`. Trace entries inserted by `cfg_attr`
expansion, along with kinds such as `Path` and `RecursionLimit`, carry no
recoverable span and are ignored rather than assigned a synthetic position.

HIR attribute order is not source order, because expansion can reorder entries,
so records are sorted by `span.lo()` before classification. A module with no
doc record is `MissingDocs` even when other attributes are present; otherwise
the earliest record decides between `HasLeadingDoc` and
`FirstInnerIsNotDoc(span)`, highlighting the offending attribute when a later
inner doc exists. A module whose `inner_span` is dummy or expansion-derived is
`Unknown` and produces no diagnostic. The shared span helpers from
`whitaker_lint_core` supply consistent ranges for the module header note, and
`MissingDocs` targets the start of the body. Localized strings pull from
`common/locales/*/module_must_have_inner_docs.ftl`, passing the module name via
the Fluent argument map, and fall back to a deterministic English message
whenever localization fails.

The change from snippet parsing makes four behaviours deliberate. An ordinary
comment before the first inner attribute is ignored rather than treated as
content. An active `cfg_attr(…, doc = "…")` counts as documentation because the
compiler has expanded it, while an inactive `cfg_attr` contributes nothing.
`#![doc(hidden)]` is not documentation. An outer attribute or outer doc comment
on the first child item is not part of the module's attributes, so a module
documented only that way reports missing inner documentation at the body start.

**Testing.** Unit tests (rstest) exercise the pure classifier over synthetic
records with distinct byte positions: empty record lists, doc-only and
non-doc-only bodies, both attribute orders, unsorted input where the earliest
record differs from the first listed, and a body that cannot be inspected.
Property tests over generated record lists assert the two invariants examples
cannot cover: the verdict depends only on the earliest record by source
position, so any ordering of the same records agrees, and containment is the
inclusive interval test, boundaries included. `rstest-bdd` scenarios exercise
the body-containment filter together with the classifier. UI fixtures capture
inline modules, file modules (via `#[path = "…"]`), macro-generated modules, an
ordinary comment before the docs, every accepted doc form, active and inactive
`cfg_attr`, `doc(hidden)`, and attributes ordered before the docs. The ordering
fixtures cover the cases the span rules single out: an inner lint attribute, an
`#![doc(hidden)]` that is the first inner attribute, an active non-doc
`cfg_attr`, a sibling pair of `cfg_attr` attributes yielding one non-doc and
one doc, one `cfg_attr` carrying both kinds, and an outer attribute on the
module declaration. Paired pass fixtures make those exclusions non-vacuous: a
documented module carrying an outer `#[allow]`, and a module documented through
a nested `cfg_attr`, each fail if the adapter keeps a record it should drop. An
expanded `cfg_attr` fixture pins the span the compiler reports for the injected
meta item, so a change in that span is a test failure rather than a silent
misplacement. A `cfg_attr` that supplies both a non-doc and a doc attribute is
reported on the non-doc meta item, so the ordering rule is documented rather
than inferred. A Welsh (`cy`) UI smoke test asserts that diagnostics localize
correctly under `DYLINT_LOCALE=cy`.

### 3.5 `conditional_max_n_branches` (style, warn)

Renamed from `conditional_max_two_branches` to reflect the new configurable
branch limit. The lint now defaults to **two predicate branches** and emits a
diagnostic when a conditional expression introduces **more than** the allowed
number of predicate branches.

**Intent.** Discourage complex boolean predicates inside `if`, `while`, and
match guard conditions. Inline expressions such as
`if x.started() && y.running() && z.available()` obscure the business rule and
contribute to the Complex Method smell. Encourage encapsulation via a
well-named helper or a local variable.

**Rationale.** Teams often accrete guard clauses by bolting additional `&&`/
`||` /`!` terms into a conditional. The logic becomes entangled with
control-flow, harming readability and reuse. Extracting the predicate makes the
rule explicit, improves testability, and reduces accidental duplication.

**How to fix.** Apply the *Decompose Conditional* refactoring. Prefer
extracting the predicate into a function with a domain-flavoured name. When a
function is overkill, bind the expression to a local variable and branch on
that name.

**Design decision (2025-11-14).** Localization relies on a shared
`common::i18n::branch_phrase` helper to render both the current branch count
and the configured limit. This keeps Fluent resources and diagnostics in sync
across English, Welsh, and Scottish Gaelic without duplicating mutation rules.

**Lint metadata.**

- Crate: `conditional_max_n_branches`.
- Kind: `style`.
- Default level: `warn`.
- Escape hatch: `#[allow(conditional_max_n_branches)]`.

**Detection model.** A *complex conditional* is any boolean-valued expression
in a branching position that contains more predicate branches than the
configured limit. A branch is a boolean leaf (comparisons, boolean-returning
calls, boolean identifiers, etc.). Logical connectives (`&&`, `||`, `!`) form
the internal nodes of the predicate tree.

**Positions checked.**

- `if <cond> { … }` where `<cond>` is not an `ExprKind::Let` (i.e. exclude
  `if let`).
- `while <cond> { … }` with the same exclusion for `while let`.
- `match` guards represented in HIR as `Guard::If(<cond>)`.

**Algorithm.** Traverse the HIR expression and compute the number of branches:

<!-- markdownlint-disable MD033 -->
<pre><code>count_branches(e) = if e is Binary(And|Or, lhs, rhs):
    count_branches(lhs) + count_branches(rhs)
  if e is Unary(Not, inner):
    count_branches(inner)
  else:
    1
</code></pre>
<!-- markdownlint-enable MD033 -->

Emit a diagnostic when `count_branches(e) > max_branches`, where the default
`max_branches` is `2`.

**Implementation sketch (`src/lib.rs`).**

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-rust">use dylint_linting::{declare_late_lint,
impl_late_lint}; use rustc_hir as hir; use rustc_hir::{BinOpKind, Expr,
ExprKind, Guard, UnOp}; use rustc_lint::{LateContext, LateLintPass};

declare_late_lint!(
    pub CONDITIONAL_MAX_N_BRANCHES,
    Warn,
    "complex conditional in a branch; decompose or extract"
);

pub struct Pass;

impl_late_lint! {
    CONDITIONAL_MAX_N_BRANCHES,
    Pass,

    fn check_expr<'tcx>(&mut self, cx: &LateContext<'tcx>, e: &'tcx Expr<'tcx>) {
        match e.kind {
            ExprKind::If(cond, ..) | ExprKind::While(cond, ..) => {
                if !matches!(cond.kind, ExprKind::Let(..))
                    && count_branches(cond) > self.max_branches
                {
                    emit_conditional_lint(cx, cond.span);
                }
            }
            ExprKind::Match(_, arms, _) => {
                for arm in *arms {
                    if let Some(Guard::If(guard)) = arm.guard {
                        if count_branches(guard) > self.max_branches {
                            emit_conditional_lint(cx, guard.span);
                        }
                    }
                }
            }
            _ => {}
        }
    }
} </code></pre>
<!-- markdownlint-enable MD033 MD013 -->

The runtime implementation tracks the configured limit, loads localization via
`SharedConfig`, and feeds both `branches` and `limit` plus their rendered
phrases into Fluent, so diagnostics remain idiomatic across locales.

**Notes.** Parentheses are normalized away by HIR, so grouping does not affect
the branch count. Bitwise operators (`&`, `|`, `^`) are ignored unless they
feed a boolean context via casts. `if let`/`while let` are intentionally
excluded because they are matching patterns, not boolean predicates.

**Macro provenance.** Provenance comes from the shared
`whitaker_lint_core::hir::node_origin::is_generated` classifier, which treats
lowering desugarings as transparent and macro or AST-pass marks as generated. A
source `while` condition therefore remains checked, while conditionals
manufactured by a macro expansion are skipped. A match guard is gated by its
own span rather than by the enclosing match, so an authored guard passed as a
macro argument is still charged even though the match node itself is generated.

**Diagnostics.**

- Message: “Collapse the {name} to {limit_phrase} or fewer.”
- Note (why): “The {name} currently contains {branch_phrase}.”
- Help: “Extract helper functions or simplify the {name} to reduce branching.”

**Configuration.**

```rust
#[derive(serde::Deserialize)]
struct Config {
    /// Maximum predicate branches allowed in a condition. Default: 2.
    max_branches: Option<usize>,
}
```

Read via `dylint_linting::config_or_default` and honour crate-level overrides in
`dylint.toml`.

**False positives / limitations.**

- Intentional short-circuiting (e.g. defensive double checks) may still warrant
  more branches; users can increase `max_branches` or allow the lint locally.
- Predicate name inference in suggestions remains non-trivial. Favour clear
  diagnostic text over brittle guesses.
- Extracting to a function must preserve ownership and short-circuit semantics;
  prefer local binding when moves or borrows complicate extraction.

**UI tests.**

<!-- markdownlint-disable MD033 -->
<pre><code>crates/conditional_max_n_branches/ui/ ├─ fail_if_three_branches.rs
# default limit hit via three-way conjunction ├─ fail_while_guard.rs        #
`while` guard with nested disjunction ├─ fail_match_guard.rs        # match
guard with three branches ├─ fail_configured_limit.rs   # `max_branches = 1`
highlights two-branch cond ├─ pass_if_two_branches.rs    # default limit allows
two branches ├─ pass_custom_limit.rs       # raised limit accepts three
branches └─ pass_if_let.rs             # pattern guards remain out of scope
</code></pre>
<!-- markdownlint-enable MD033 -->

Each `.rs` pairs with a `.stderr` expectation via `dylint_testing::ui_test`.

### 3.6 `test_must_not_have_example` (style, warn)

Forbid examples or fenced code blocks in `#[test]` docs.

Heuristic: detect Markdown `# Examples` heading or fenced code in collected doc
text, including fences that start with backticks or tildes.

**Implementation notes (2026-02-19).**

- The lint is implemented in `crates/test_must_not_have_example` and checks
  free functions, impl methods, and trait methods.
- Test detection reuses the shared `common::Attribute::is_test_like_with`
  matrix via `whitaker::hir::has_test_like_hir_attributes`, so this lint and
  `no_expect_outside_tests` rely on one canonical set of recognized test
  attribute paths and one HIR-adaptation helper. Builtin detection comes from
  `matches_builtin_test_like_path` on each `AttributePath`, so direct builtin
  paths and prelude-qualified builtin forms such as `::core::prelude::v1::test`
  and `::std::prelude::rust_2024::test` both count as test-like. Callers should
  only pass extra `AttributePath` values to `is_test_like_with` when they need
  to extend that builtin set at runtime.
- The driver adds a harness-only fallback that treats function/const pairs with
  the same span as test functions when `rustc` rewrites `#[test]` into
  synthetic descriptors. This path is gated behind `--test` and assumes
  non-harness user code will not produce same-name const/function pairs at the
  same span.
- Documentation scanning uses line-anchored heuristics:
  - headings such as `# Examples`, `## Examples`, and `# examples:`
  - fenced code lines with three-or-more leading backticks or tildes
- Diagnostics are localized via `test_must_not_have_example.ftl` and include
  fallback strings when message lookup fails.

**Tests.**

- Unit tests cover happy, unhappy, and edge cases in
  `crates/test_must_not_have_example/src/heuristics.rs`.
- Behaviour-driven tests (`rstest-bdd` v0.5.0) live in
  `crates/test_must_not_have_example/src/behaviour.rs` with scenarios in
  `crates/test_must_not_have_example/tests/features/doc_examples.feature`.
- UI tests under `crates/test_must_not_have_example/ui/` validate both warning
  and non-warning fixtures through Dylint's expected stderr snapshots. The
  warning fixtures use per-case `dylint.toml` overrides that map
  `additional_test_attributes = ["allow"]` so UI runs can exercise the lint
  without relying on `#[test]` attributes that are lowered away in non-harness
  builds.

### 3.7 `module_max_lines` (maintainability, warn)

Lint when module span exceeds 400 lines. Configurable via `max_lines`.

**Implementation notes (2025-03-17).**

- Module spans are measured using `hir::Mod::spans.inner_span` to count only the
  module body. When the compiler cannot provide an inner span (for example, in
  external modules), the lint falls back to the item span, mirroring how the UI
  expectations are derived.
- Line counts use `SourceMap::span_to_lines`; failures log at debug level and
  skip the module instead of emitting a partially formed diagnostic. This keeps
  the lint resilient when expansion hygiene obscures the original source.
- Macro expansions are ignored. The call site is often a single `mod` block in a
  macro definition and warning there would not guide the developer who wrote
  the expanded code.
- Diagnostics are localized via the shared `Localizer`,
  with fallback strings matching the bundled Fluent resources. The module ident
  span is highlighted whilst an additional note points to the declaration
  header to minimise visual noise in long files.

### 3.8 `no_std_fs_operations` (restriction, deny)

Forbid ambient filesystem calls routed through `std::fs` so teams must rely on
capability-bearing handles (`cap_std::fs::Dir`) and UTF-8 (the 8-bit Unicode
Transformation Format) paths from `camino`. Any `std::fs` import, type,
function, or inherent method usage trips this lint, covering both fully
qualified paths (`std::fs::read_to_string`) and items pulled in via
`use std::fs::{self, File}`.

**Implementation.**

- `NoStdFsOperations` implements `LateLintPass::check_path` so every `hir::Path`
  (expressions, type positions, use trees, patterns) is inspected once.
- Detected paths are converted to strings via `tcx.def_path_str(def_id)` and fed
  into a `SimplePath` parser. A match requires the first two segments to equal
  `["std", "fs"]`. Re-exports remain covered because the resolved `DefId`
  points back to `std`.
- Each finding produces a `StdFsUsage` value that stores only the resolved
  operation label. Classifiers return operation-only usage values, and
  diagnostics use that label to keep translations succinct.
- Diagnostics reuse Fluent bundles (`no_std_fs_operations.ftl`) with the
  operation label supplied via `{ $operation }`. The note explains why ambient
  access is disallowed and the help recommends `cap_std::fs` + `camino`.

**Configuration and suppression.**

- Two `dylint.toml` options relax the lint without editing source:
  `excluded_crates` exempts an entire crate, and `excluded_paths` exempts
  individual modules and their descendants. Each `excluded_paths` entry is a
  fully qualified path anchored at the crate identifier and matched on segment
  boundaries, so `my_app::legacy_io` exempts that module and everything nested
  beneath it but never a sibling such as `my_app::legacy_io_utils`.
- The pass loads both options during `check_crate`: `excluded_crates`
  short-circuits every callback through `should_skip`, while `excluded_paths`
  is parsed into a rustc-free `PathExclusions` set. Module-path exclusion is
  resolved lazily in `is_path_excluded`, and only for genuine `std::fs` hits
  when `excluded_paths` is non-empty, so the common path pays no lookup cost.
- The enclosing item's path is assembled from the crate name plus its def-path
  segments rather than `def_path_str`, which renders the local crate root as the
  `crate` keyword instead of the crate name, and is then compared segment-wise
  by `PathExclusions::excludes`.
- Dylint configuration is loaded through a private forward-compatible boundary
  rather than directly into `NoStdFsConfig`. Known keys are decoded and
  applied, while unknown top-level keys are consumed and reported; a rolling
  suite can therefore run a `dylint.toml` written for a newer suite without
  silently discarding every exclusion. The public `NoStdFsConfig` keeps
  `deny_unknown_fields` for callers that deserialize it directly.
- Configuration problems are emitted as plain rustc warnings before the
  excluded-crate early return, so they remain visible for excluded crates and
  are not promoted to errors by `-D warnings`. The warning names the ignored
  keys or parse error, the lint package version, and the embedded
  `WHITAKER_SUITE_REVISION` (or `"unknown"`). A wrong-typed known value
  discards the section and falls back to the default configuration; unknown
  keys leave the known exclusions in force. Malformed TOML never reaches the
  boundary: Dylint's own `init_config` fails the build before the lint runs.

For screen readers: the following sequence diagram traces a single `std::fs`
finding through `emit_optional`. During `check_crate`, `NoStdFsOperations`
obtains a `PathExclusions` set from `NoStdFsConfig`. Later, when `check_expr`,
`check_item`, or `check_ty` calls `emit_optional`, the pass returns early if
the crate is skipped or the usage is absent. Otherwise it calls
`is_path_excluded`: when no path exclusions are configured it returns false
immediately; otherwise it builds a `SimplePath` for the enclosing item via
`enclosing_item_path` and asks `PathExclusions::excludes` whether that path is
covered. A covered path suppresses the diagnostic, while any surviving usage is
reported through `emit`.

```mermaid
sequenceDiagram
    participant Driver as NoStdFsOperations
    participant Config as NoStdFsConfig
    participant LateContext
    participant PathExcl as PathExclusions
    participant SimplePath

    Note over Driver,LateContext: During check_crate
    Driver->>Config: path_exclusions()
    Config-->>Driver: PathExclusions

    Note over Driver,LateContext: Later, during check_expr/check_item/check_ty
    Driver->>Driver: emit_optional(LateContext, LintSite, Option_StdFsUsage_)
    alt should_skip()
        Driver-->>Driver: return
    else usage is None
        Driver-->>Driver: return
    else usage is Some
        Driver->>Driver: is_path_excluded(LateContext, hir::HirId)
        alt path_exclusions.is_empty()
            Driver-->>Driver: false
        else exclusions configured
            Driver->>LateContext: enclosing_item_path(LateContext, hir::HirId)
            LateContext-->>SimplePath: build SimplePath
            SimplePath-->>Driver: SimplePath
            Driver->>PathExcl: excludes(&SimplePath)
            PathExcl-->>Driver: bool
        end
        alt is_path_excluded
            Driver-->>Driver: return (suppressed)
        else not excluded
            Driver->>Driver: emit(LateContext, Span, StdFsUsage)
        end
    end
```

*Figure 3: Sequence of the module-path suppression decision within
`emit_optional`, from loading `PathExclusions` in `check_crate` to the final
`emit` for any usage that survives the exclusion checks.*

**Tests.**

- Unit tests cover the operation classifier, ensuring paths such as
  `std::fs::File::open`, `std::fs::remove_file`, bare module references, and
  renamed imports all produce operation-only usage values while `cap_std::fs`
  remains untouched.
- Behaviour-driven tests (via `rstest-bdd 0.5.0`) exercise localization, failure
  fallbacks, and the world state used to model capability hints. Scenarios
  cover en-GB, cy, and gd locales, as well as missing-message paths.
- UI fixtures demonstrate unhappy paths (imports, function calls, and type
  aliases) along with happy paths that rely on `cap_std::fs` and `camino`
  equivalents. Locale smoke tests run through the Welsh harness to keep Fluent
  bundles wired up.

### 3.9 `macro_aware_cognitive_complexity` (experimental, warn)

Scores each function body with Clippy's cognitive-complexity arithmetic, but
charges only nodes that the source authored. Macro bodies and compiler
generated plumbing contribute nothing; macro arguments and source desugarings
contribute in full.

**Revision.** The arithmetic and body selection mirror the Clippy revision the
pinned Dylint driver selects, `9fca3bc9fc2bc83c60bde26d18ed68f11564b228`, from
Whitaker's verified snapshot `e4608a25c2e20116fbc1e97a51a73f094a1db7a1`. The
repository pin is `nightly-2026-05-28`.
[ADR 0013](adrs/adr-0013-node-origin-provenance-classifier.md) records the full
compiler receipt and the gap to upstream `main`. Moving the pin requires
re-establishing the parity fixture, the real-lowering fixtures and the hygiene
tables together.

**Per-node origin.** Provenance is decided per HIR node, never per file, body
or span. The compiler-free policy in `whitaker_common::node_origin` reads
expansion marks outermost first: every `Desugaring` mark is transparent, and
the first `Macro` or `AstPass` mark proves generation. The rustc adapter in
`whitaker_lint_core::hir::node_origin` is the only code that touches
`SyntaxContext`, `ExpnId` or `ExpnKind`.
[ADR 0013](adrs/adr-0013-node-origin-provenance-classifier.md) records the
decision, the real-lowering evidence and the proof boundary;
[RFC 0010](rfcs/rfc-0010-macro-aware-cognitive-complexity.md) is the prior
design and its material differences are recorded in the RFC's implementation
status section.

`AstPass` marks are generated deliberately. Prelude injection and test-harness
generation are not authored control flow, so charging them would attribute
compiler plumbing to the user. Derive output is generated for the same reason,
and a body whose anchor is generated is skipped before any score is computed.

**Charges.** The branch count starts at one and gains one per authored `if`,
multi-arm `match` and match-arm guard. Guards arrive through `visit_arm`, not
through the match node, so each guard keeps its source position between the
preceding arms and its own arm body; recording them eagerly would separate
returns that are adjacent in source. Returns are charged only when the previous
authored expression is not a return. Generated events are discarded before that
state changes, so they neither charge nor break adjacency. A guard charge does
not break adjacency either: Clippy counts guards while visiting the enclosing
`match` and compares each return with the previously visited expression, so a
`return` in a guard is adjacent to the `return` that ends the arm before it.
The adjustment is the return count for a `Result` body and its truncating half
otherwise, and the total never falls below the branch count.

**Traversal and selection.** Each function, method and closure is one scoring
unit. The visitor walks every expression in a selected body in source order,
while rustc's default nested-body filter keeps closure bodies out of the
enclosing unit, matching Clippy's `for_each_expr_without_closures`. A body is
skipped when its anchor is generated, or, for a closure, when its span is
`from_expansion()`, and coroutine wrappers are skipped explicitly so an
`async fn` is scored once. A function behind a re-emitting attribute macro has
a generated item span and an authored anchor, so it is scored, and `#[test]`
functions are scored like any other. A function whose body block a macro wrote
reports only if it holds an authored charge. That silences the wrappers
`#[rstest]` creates under the authored name, except one whose `#[case(..)]`
expression branches, which is charged to that wrapper. Both depart from Clippy
deliberately (RFC 0010 section 7.5). An authored closure anchors on its
declaration header and reports the subject `<closure>`.

The lint is an experimental suite member, listed in the installer's
`EXPERIMENTAL_LINT_CRATES` and in `whitaker_common::experimental`. Every suite
declares it, and its pass is registered only for repositories that list it under
`[whitaker] experimental` in `dylint.toml`
([ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md)). The suite
registry, a nested `cargo dylint` smoke run and the installer resolution
contracts assert that the lint is declared exactly once, that its pass is
absent without an opt-in, and that it runs when listed.

**Separation from the Sonar-style model.** This lint reproduces Clippy's model
so that pinned Clippy stays an oracle and `cognitive-complexity-threshold`
keeps its meaning. The Sonar-faithful model, which treats nesting, `else if`
chains and boolean sequences differently, remains the deferred work in
[roadmap](roadmap.md) item 15.6 and in the future `brain_type` measure; it is
not selected by a configuration key here. The shared classifier is the part
those models have in common, and ADR 0013 permits only the complexity lints to
consume it.

**Tests.** The compiler-free policy has `rstest` cases, exhaustive chain
enumeration, `proptest` properties and an independent arithmetic oracle. A
macro-free fixture is scored by both pinned Clippy and this lint and compared
per anchor line. Driver-gated UI fixtures pin authored and generated
constructs, the strict limit boundary, guard ordering and the three locales. An
isolated feature-graph test compares `tracing`'s `log` bridge on and off.
`verus/node_origin.rs` proves the mark-sequence policy and nothing beyond it.

### 3.10 `missing_docs_in_test_functions` (experimental, warn)

Requires a documentation comment on source-authored functions compiled for a
test harness. The pass is registered with `impl_pre_expansion_lint!`, so it
runs over the parsed abstract syntax tree before any macro expansion and sees
the authored function, its attributes, and its doc comments rather than whatever
`#[rstest]` or `rstest-bdd`'s `#[given(...)]` later rewrote them into.
[ADR 0024](adrs/adr-0024-pre-expansion-pass-for-missing-docs-in-test-functions.md)
records the decision, the interim path gate, and the soft-deprecation exit
plan.

**Candidate selection.** The decision is a compiler-free function over six
facts in `crates/missing_docs_in_test_functions/src/policy/`, in the fixed gate
order harness, provenance, context, body, path, documentation. The first
failing gate names the skip reason. In scope are free functions whose every
enclosing item is a module, inherent associated functions in the same position,
and trait methods with a default body; methods in trait implementations,
bodiless declarations, functions nested inside another item, and
macro-generated items are out of scope. Any sugared doc comment, a `doc`
attribute with an `=` value, and a `cfg_attr` carrying one all satisfy the
documentation gate; the classification is by attribute shape, so
`#[doc = include_str!("...")]` counts.

**Pass wiring.** Rustc instantiates the pass afresh for the crate root and for
every out-of-line module file it loads, and module-file runs never call
`check_crate`. The pass therefore keeps no per-crate state: a balanced
container stack records the enclosing item tree, and the localizer is a
process-wide `OnceLock` in `driver/diagnostics.rs`. The diagnostic is attached
to the function's identifier, falling back to the item span when the identifier
span is a dummy.

**Suite registration.** The lint is experimental under
[ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md). It is compiled into
every suite and declared in `SUITE_LINT_DECLS`, and it carries the suite's first
`PassKind::PreExpansion` descriptor. Its pass is registered only through
`experimental_passes()`, so a repository that does not list it under
`[whitaker] experimental` gets a declared, passless lint that cannot run.
Promotion to the default suite is roadmap item 2.2.13 and must follow 2.2.12.

**Interim path gate.** Until 2.2.12 adds configured include and exclude
patterns, `PathPolicy::InterimUnrestricted` selects every real source file.
That reproduces the alternative RFC 0003 §10 rejects for one roadmap step; the
fixture `fail_library_source_interim.rs` records the behaviour and records that
2.2.12 inverts it.

**Tests.** The selection contract is discharged by exhaustive enumeration of
the production predicate over all 160 fact records against an independently
written conjunction and an ordered gate scan, with an `insta` snapshot of the
full truth table. The container stack is checked by a `proptest` property
against a recursive tree oracle over generated item trees. UI fixtures compiled
with and without `--test` pin the harness gate, the documentation shapes, the
in-scope function forms, the two-attribute `allow` workaround, the crate-root
allow's scope in out-of-line module files, and the procedural-attribute example.

## 4) Additional restriction lint (separate crate): `no_unwrap_or_else_panic`

Separate Dylint crate that **only** targets panicking `unwrap_or_else`
fallbacks on `Option`/`Result`. Plain `.unwrap()` / `.expect(...)` remain the
remit of other policies; this lint closes the “unwrap_or_else(|| panic!(…))”
loophole without broadening scope.

### Intent

Discourage disguising panics as error handling. Expressions such as
`maybe.unwrap_or_else(|e| panic!("{e:?}"))` should propagate errors rather than
crashing. Provide a diagnostic nudging developers toward structured error
returns.

### Crate layout

<!-- markdownlint-disable MD033 -->
<pre><code>crates/no_unwrap_or_else_panic/ ├─ Cargo.toml ├─ src/ │  ├─ lib.rs
# feature gating, public surface │  ├─ context.rs           #
context detection (tests/main/doctest) │  ├─ policy.rs            # pure
decision logic (unit tested) │  ├─ panic_detector.rs    # shared panic +
unwrap/expect detector │  └─ diagnostics.rs       # localization + emission └─
ui/ ├─ bad_unwrap_or_else_panic.rs      # direct panic ├─
bad_unwrap_or_else_panic_any.rs  # panic_any ├─ bad_unwrap_or_else_unwrap.rs
# inner unwrap panic ├─ bad_main.rs                      # main panics
without allow ├─ bad_in_test.rs                   # test context denied ├─
ok_in_test.rs                    # safe fallback in tests ├─ ok_main_allowed.rs
# allow_in_main config ├─ ok_map_err.rs                    #
propagates errors ├─ ok_unwrap_or_else_safe.rs        # safe fallback ├─
ok_plain_unwrap.rs               # plain unwrap allowed ├─ ok_plain_expect.rs
# plain expect allowed └─ ok_custom_unwrap_or_else.rs      #
non-Option/Result receiver ignored </code></pre>
<!-- markdownlint-enable MD033 -->

### `Cargo.toml`

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-toml">[package] name = "no_unwrap_or_else_panic"
version = "0.1.0" edition = "2024"

[lib] crate-type = ["cdylib"]

[dependencies] dylint_linting = { workspace = true } common = { path =
"../../common" } serde = { version = "1", features = ["derive"] } clippy_utils
= { workspace = true, optional = true }

[features] dylint-driver = [
    "dep:dylint_linting",
    "dep:log",
    "dep:rustc_ast",
    "dep:rustc_hir",
    "dep:rustc_lint",
    "dep:rustc_middle",
    "dep:rustc_span",
    "dep:serde",
    "dep:whitaker",
] clippy = ["dylint-driver", "dep:clippy_utils"]

[dev-dependencies] dylint_testing = { workspace = true } </code></pre>
<!-- markdownlint-enable MD033 MD013 -->

> `dylint-driver` gates rustc_private linkage; tests build without it to avoid
> duplicate std/core. `clippy` is optional and now shares the same panic-path
> detector as the non-Clippy build.

### Detector highlights

- Gated to `unwrap_or_else` on `Option`/`Result` only.
- Panics detected via a shared `PANIC_PATHS` table (core/std panic entry points)
  plus inner `unwrap`/`expect` on the closure body.
- Clippy and non-Clippy builds share the same path-based detector; no substring
  heuristics.
- Context guard:
  - skips doctests (`UNSTABLE_RUSTDOC_TEST_PATH` present),
  - test-like scopes are linted (no exemption),
  - optional `allow_in_main` config (default: false).
- Policy is a pure function (`policy::should_flag`) with unit tests covering all
  branches.

### Tests

- **Unit:** policy matrix (`should_flag`), panic detector path matching,
  `receiver_is_option_or_result`.
- **UI:** panicking closures (direct panic, `panic_any`, inner unwrap), allowed
  paths (map_err, safe fallback, allow_in_main), scope guards (plain
  unwrap/expect, non-Option/Result receivers), plus panicking and safe
  fallbacks inside tests.
- **Build guard:** integration test ensures `.cargo/config.toml` retains
  `-C prefer-dynamic` to prevent duplicate std/core during lint cdylib builds.

### Behaviour

- Emits on panicking `unwrap_or_else` in tests and production code; doctests
  remain exempt.
- Suggests propagating errors or using `expect` with a message; the lint does
  **not** flag plain `unwrap` / `expect`.
- Config: `no_unwrap_or_else_panic.allow_in_main = true` permits panics in
  `main`; default is `false`.

### UI tests

```text
bad_unwrap_or_else_panic.rs   # warns on inline panic
ok_map_err.rs                 # ok: propagates errors via map_err/Result
bad_in_test.rs                # warns inside #[test]
ok_in_test.rs                 # ok: safe fallback inside #[test]
bad_indirect_panic.rs         # document limitation: helper fn panics indirectly
```

Pair each `.rs` with a `.stderr` expectation using `dylint_testing::ui_test`.

### Workspace integration

- Already covered by the `crates/*` glob in the workspace members.
- Intentionally excluded from the aggregated `suite` crate so teams can opt in
  separately when the policy fits.

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-toml">[workspace.metadata.dylint] libraries = [
    { git = "https://example.com/your/repo.git", pattern = "crates/no_unwrap_or_else_panic" },
] </code></pre>
<!-- markdownlint-enable MD033 MD013 -->

### CI and build matrix

- `cargo test --workspace --all-targets` (includes this crate).
- UI suite exercises panicking and non-panicking fallbacks, allow-in-main,
  panic_any, inner unwrap, plain unwrap/expect (allowed), and non-Option/Result
  receivers.
- Build guard test asserts `.cargo/config.toml` keeps `-C prefer-dynamic`
  (prevents duplicate std/core during lint cdylib builds).
- Optional `--features clippy` builds share the same panic-path detector as the
  default build; no substring heuristics remain.

### Limitations and future work

- Indirect panics invoked through helper functions are not flagged by
  default; the UI test documents this behaviour.
- Consider a `detect_indirect` configuration knob backed by MIR analysis for
  closures that always diverge (`!` type), albeit at higher maintenance cost.
- Allow a module allowlist, mirroring `no_expect_outside_tests`, if teams
  need targeted exemptions.

### Implementation decisions (2025-11-27)

- The lint now ships in `crates/no_unwrap_or_else_panic` with a
  default **deny** level and localization wired through the shared Fluent
  bundles.
- A new `allow_in_main` boolean configuration controls whether panicking
  fallbacks are permitted inside `main`; the default keeps panics forbidden.
- Panic detection prefers `clippy_utils::macros::is_panic` when the optional
  `clippy` feature is enabled and falls back to matching well-known panic paths
  (e.g. `core::panicking::panic_fmt` and `std::rt::panic_fmt`) plus `unwrap`/
  `expect` on `Option`/`Result` receivers.
- Behavioural coverage relies on `rstest-bdd` scenarios that assert lint
  decisions across production, test, doctest, and `main` contexts; UI tests
  document both the enforced and allowed configurations.

## 5) Aggregated library (`whitaker_suite`) — optional

Bundle all lint crates for users who prefer a single dynamic library. The
`whitaker_suite` crate enables the `constituent` feature on each lint
dependency so their individual Dylint entrypoints stay dormant. The shared
entrypoint macro exports Dylint's required `register_lints` symbol and forwards
to the suite's internal `register_suite_entry` function.

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-toml">[package] name = "whitaker_suite" version =
"0.1.0" edition = "2024"

[lib] crate-type = ["cdylib", "rlib"]

[dependencies] dylint_linting = { workspace = true } whitaker-common = {
workspace = true } function_attrs_follow_docs = { path =
"../crates/function_attrs_follow_docs", features = ["dylint-driver",
"constituent"] } no_expect_outside_tests = { path =
"../crates/no_expect_outside_tests", features = ["dylint-driver",
"constituent"] } module_must_have_inner_docs = { path =
"../crates/module_must_have_inner_docs", features = ["dylint-driver",
"constituent"] } conditional_max_n_branches = { path =
"../crates/conditional_max_n_branches", features = ["dylint-driver",
"constituent"] } module_max_lines = { path = "../crates/module_max_lines",
features = ["dylint-driver", "constituent"] } no_unwrap_or_else_panic = { path
= "../crates/no_unwrap_or_else_panic", features = ["dylint-driver",
"constituent"] } no_std_fs_operations = { path =
"../crates/no_std_fs_operations", features = ["dylint-driver", "constituent"] }
</code></pre>
<!-- markdownlint-enable MD033 MD013 -->

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-rust">use
conditional_max_n_branches::ConditionalMaxNBranches; use
dylint_linting::{declare_combined_late_lint_pass, dylint_library}; use
function_attrs_follow_docs::FunctionAttrsFollowDocs; use
module_max_lines::ModuleMaxLines; use
module_must_have_inner_docs::ModuleMustHaveInnerDocs; use
no_expect_outside_tests::NoExpectOutsideTests; use
no_std_fs_operations::NoStdFsOperations; use
no_unwrap_or_else_panic::NoUnwrapOrElsePanic; use rustc_lint::{LateLintPass,
LintStore}; use rustc_session::Session;

dylint_library!();

declare_combined_late_lint_pass!(SuitePass => [
    FunctionAttrsFollowDocs,
    NoExpectOutsideTests,
    ModuleMustHaveInnerDocs,
    ConditionalMaxNBranches,
    ModuleMaxLines,
    NoUnwrapOrElsePanic,
    NoStdFsOperations,
]);

fn register_suite_entry(sess: &Session, store: &mut LintStore) {
    dylint_linting::init_config(sess);
    store.register_lints(&[
        function_attrs_follow_docs::FUNCTION_ATTRS_FOLLOW_DOCS,
        no_expect_outside_tests::NO_EXPECT_OUTSIDE_TESTS,
        module_must_have_inner_docs::MODULE_MUST_HAVE_INNER_DOCS,
        conditional_max_n_branches::CONDITIONAL_MAX_N_BRANCHES,
        module_max_lines::MODULE_MAX_LINES,
        no_unwrap_or_else_panic::NO_UNWRAP_OR_ELSE_PANIC,
        no_std_fs_operations::NO_STD_FS_OPERATIONS,
    ]);
    store.register_late_pass(|_| Box::new(SuitePass));
}

whitaker_common::declare_dylint_register_entry!(register_suite_entry);
</code></pre>
<!-- markdownlint-enable MD033 MD013 -->

Re-export `register_suite_lints` and `suite_lint_decls` so tests and
documentation can assert the wiring without needing a `Session`. Behaviour
coverage uses `rstest-bdd 0.5.0` to prove the happy path registration and to
surface the duplicate-lint panic when called twice.

### Early-pass registration addendum

`string_continuation_style` is the suite's first `EarlyLintPass`. It cannot join
`SuitePass`, because `declare_combined_late_lint_pass!` expands `LateLintPass`
methods, so the suite registers it on its own line:

```rust
store.register_early_pass(|| Box::new(StringContinuationStyle::default()));
```

That line has no compile-time guard. Control flow keeps it honest by putting
the descriptor list and the registration in different files, so a divergence is
visible in review:

- `suite/src/lints.rs` owns `SUITE_LINTS`, one `LintDescriptor` per lint, each
  carrying a `pass: PassKind` tag. `suite_lint_names_for_pass` projects that
  list by phase.
- `suite/src/driver.rs` owns the `register_early_pass` and `register_late_pass`
  calls.

A late lint omitted from `late_lint_methods!` fails to compile. An early lint
whose `register_early_pass` call is deleted compiles cleanly, still appears in
every descriptor-alignment assertion, and simply never runs. The registration
behaviour test therefore asserts *which* pass was registered:
`suite/tests/registration.rs` invokes each stored `early_passes` factory and
compares the lint names it reports against
`suite_lint_names_for_pass( PassKind::Early)`. A count would also pass if the
wrong pass had been wired, and adding a second early lint without registering
it now fails that comparison.

`EarlyLintPassObject` is `pub(crate)` in `rustc_lint`, so the test cannot build
a pass directly. Invoking the stored factories is the supported way to see what
the store will run. The factories execute once per crate during a real
compilation (`rustc_lint/src/early.rs`), so calling one from a test has no side
effects beyond producing a fresh pass value.

Any later early lint should follow the same shape: a `PassKind::Early`
descriptor, its own `register_early_pass` call, and no addition to `SuitePass`.

#### Pre-expansion registration

`missing_docs_in_test_functions` extends the addendum to the third phase. It
cannot join `SuitePass` either, and it must be registered with
`register_pre_expansion_pass` rather than `register_early_pass`, because the
whole point of the lint is to see the parsed AST before expansion. It carries a
`PassKind::PreExpansion` descriptor and its own entry in
`experimental_passes()`, built by `pre_expansion_pass::<P>`:

```rust
store.register_pre_expansion_pass(|| Box::new(P::default()));
```

The compile-time guard has the same gap as the early case, and one more: rustc
instantiates the pass afresh for the crate root and for every out-of-line
module file, so no state may be carried between runs.
`registration_pre_expansion.rs` asserts the three properties that matter: an
unselected lint registers no pre-expansion pass at all, a selected one
registers exactly one whose factory declares exactly that lint, and the
`PreExpansion` descriptors and the pass table name the same set.

The decision is recorded in
[ADR 0024](adrs/adr-0024-pre-expansion-pass-for-missing-docs-in-test-functions.md).

The decision that produced the first early pass — and in particular the
position test that makes a rewrite safe to suggest — is recorded in
[ADR 0019](adrs/adr-0019-early-lint-pass-position-proof.md).

## 6) Installer CLI — optional

- Builds/stages the CDyLibs, runs `dylint-link`, copies them to a target dir,
  and prints a shell snippet:
  - `export DYLINT_LIBRARY_PATHS="$HOME/.local/share/dylint/lib"`

## 7) Testing strategy

- UI tests per crate using `dylint_testing`.
- Boilerplate:

```rust
#[test]
fn ui() { dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui"); }
```

### 7.1 Offline test execution

Several test harnesses start their own `cargo` processes. Every such command
takes the exclusive `$CARGO_HOME/.package-cache` lock, which is shared by every
repository and worktree on a host, so an online nested call can wait behind
another build or make everyone else wait behind it. The suite therefore
prepares once and executes offline, as
[ADR 0011](adrs/adr-0011-offline-test-execution-with-prepared-metadata.md)
records.

- **Preparation.** `make fetch` is a prerequisite of `make test`, and
  `make coverage` inherits it. It runs `cargo fetch --locked` for the
  workspace, warms the pinned Dylint driver through
  `dylint_testing::prepare_driver` (via the `warm_driver` example), writes full
  and `--no-deps` workspace metadata, and builds the `cargo_test_driver`
  example. It is the only step that clears `CARGO_NET_OFFLINE`.
- **Execution.** Harness-owned nested Cargo commands pass `--frozen`;
  trybuild-generated projects and the lockfile-free Dylint fixture inherit
  `CARGO_NET_OFFLINE=true` so Cargo can write a temporary lockfile without
  network access. `CARGO_LOCKED` defaults to `--locked`, so the commit gate
  cannot rewrite the workspace lockfile.
- **Out of scope.** `installer/src/builder.rs` keeps its network access: the
  installer runs on an end user's machine with an empty cache.
- **CI.** `ci.yml` and `coverage-main.yml` run `make fetch` before the test
  step, so a runner with an empty registry follows the same path.
- **Limitation.** Offline mode does not avoid the package-cache lock:
  `--offline`, `--frozen`, and `CARGO_NET_OFFLINE=true` all still acquire it.
  Coordinating nested calls so they never wait on that lock, and the
  host-exclusive warm timing comparison, are tracked in issue #543.

### 7.2 Prepared-metadata and Nextest routing

`cargo-llvm-cov` invokes Cargo with `--cargo-metadata` and a `--manifest-path`
that Nextest rejects, so the coverage lane puts
`dylint_testing::cargo_test_driver` between the two tools. The shim's boundary
is deliberately narrow:

- It serves the prepared `--no-deps` metadata only for a
  `cargo metadata --no-deps` request whose working directory is the prepared
  workspace, whose root `Cargo.toml` can be opened, and whose every
  `--manifest-path` selector resolves to that root manifest and can be opened.
- Every other request reaches the real Cargo unchanged. A full metadata query
  is forwarded because the prepared file carries no dependency graph.
- `cargo nextest run` is routed to the standalone `cargo-nextest` binary, with
  a `--manifest-path` naming the prepared workspace dropped and any other
  selector forwarded. The selector is dropped only when the current directory
  is the prepared workspace, so a run started elsewhere keeps the workspace it
  named.
- Argument scanning stops at a bare `--`. Everything after it belongs to the
  program Cargo runs, so a token there is never read as a Cargo flag.

A selector that cannot be resolved or opened is never treated as prepared. The
driver does not answer from metadata describing a file that is gone: the real
Cargo reports the problem, and Nextest routing keeps the selector it would
otherwise drop. The classifier preserves the underlying `io::ErrorKind`, and a
failure that happens before a child exists names the operation that failed, so
a missing file stays distinguishable from a permission problem. The routing
lives in a library module with unit, property, and process-boundary tests, so
the shim is testable without running the coverage lane.

## 8) CI (GitHub Actions)

- Matrix on Linux/macOS/Windows.
- Steps: build; `cargo dylint --workspace -- -D warnings`; UI tests;
  `cargo clippy -D warnings`; `cargo fmt --check`.
- Optional feature matrix for `clippy_utils`.

## 9) Consumer integration

**Workspace metadata** (preferred):

```toml
[workspace.metadata.dylint]

[[workspace.metadata.dylint.libraries]]

git = "https://example.com/your/repo.git"

pattern = "crates/*"
```

Then:

```bash
cargo install cargo-dylint dylint-link

cargo dylint --all
```

VS Code rust-analyser integration uses `cargo dylint` as the check command.

## 10) Configuration knobs (examples)

- `module_max_lines.max_lines = 400`
- `conditional_max_n_branches.max_branches = 2`
- `no_expect_outside_tests` allowlist of modules (regex)
- `no_unwrap_or_else_panic.allow_in_main = false`

## 11) Examples (bad → good excerpts)

- **Function attributes order**

```rust
// bad
#[inline]
pub fn frob() {}
```

```rust
// good

/// Frobnicate.
#[inline]
pub fn frob() {}
```

- **`.expect(…)` outside tests**

```rust
// bad

let n = env::var("PORT").expect("PORT missing");
```

```rust
// good

let n = env::var("PORT").map_err(|e| anyhow::anyhow!("PORT: {e}"))?;
```

- **Public fn must have docs**

```rust
// bad

pub fn important() {}
```

```rust
// good

/// Important entry point.

pub fn important() {}
```

- **Module must have `//!`**

```rust
// bad

mod util {
    /* … */
}
```

```rust
// good

mod util {
    //! Utilities.

    /* … */
}
```

- **Complex predicate (decompose conditional)**

```rust
// bad

if x.started() && y.running() {
    process(x, y);
}
```

```rust
// better

fn should_process(x: &X, y: &Y) -> bool {
    x.started() && y.running()
}

if should_process(x, y) {
    process(x, y);
}
```

- **Tests without examples**

```rust
#[test]
fn adds() {}
```

- **Module line limit**
Split oversized modules into submodules.

## 12) Advanced lint feasibility: **Bumpy Road**

The “Bumpy Road” smell captures functions that contain several distinct
clusters of nested branching and complex predicates. The lint is practical to
implement with a Dylint `LateLintPass`: model a per-line complexity signal,
smooth it, and flag functions exhibiting two or more peaks (“bumps”).

**Lint contract.**

- Name: `bumpy_road_function` (alias `complexity_bumpy_road`).
- Kind: `style` (could be `maintainability`).
- Default level: `warn`.
- Scope: free functions, inherent and trait methods (closures optional).
- Trigger: at least two bumps above a configurable threshold.
- Message: “Multiple clusters of nested conditional logic; extract smaller
  functions to smooth this ‘bumpy road’.”

**Signal construction.** Traverse each function body, tracking nesting depth
and predicate complexity.

- Maintain a depth counter for entering/leaving `if`/`else`, `match`, loops.
- Count predicate branches with `count_branches(expr)` where `&&`/`||` add,
  `!` recurses, comparisons and boolean leaves count as one.
- Optionally add a control-flow weight for constructs such as `match` to reflect
  structural heft.

Collect segments `(start_line, end_line, value)` using `SourceMap` mapping and
accumulate contributions with weights (`wD = 1.0`, `wP = 0.5`, `wK = 0.5`).
Rasterize once per function to produce a per-line signal `C[line]` representing
local complexity.

```rust
fn count_branches(expr: &Expr<'_>) -> usize {
    match expr.kind {
        ExprKind::Binary(op, lhs, rhs)
            if matches!(op.node, BinOpKind::And | BinOpKind::Or) =>
        {
            count_branches(lhs) + count_branches(rhs)
        }
        ExprKind::Unary(UnOp::Not, inner) => count_branches(inner),
        ExprKind::Binary(op, ..)
            if matches!(
                op.node,
                BinOpKind::Eq | BinOpKind::Ne | BinOpKind::Lt | BinOpKind::Le | BinOpKind::Gt | BinOpKind::Ge
            ) =>
        {
            1
        }
        _ => 1,
    }
}
```

Apply a small moving-average window (`window = 3` by default) to smooth spikes.
Threshold the smoothed signal at `T = 2.5` to identify contiguous bumps; ignore
intervals shorter than `min_bump_lines` (default 2). Warn when the function has
two or more such bumps. Record severity via the area above the threshold and
highlight the top two intervals in the diagnostic.

**Reference semantics and known gap.** Semantic alignment with CodeScene is the
project goal established by
[ADR 0020](adrs/adr-0020-bumpy-road-reference-semantics.md). The shipped
weighted detector does not yet meet that goal: two shallow nested regions can
fail the score, smoothing or minimum-span filters. Direct HIR `let` conditions
add no predicate segment, and `let ... else` adds no dedicated `if` region.
Enclosing depth and match-arm weights still contribute. Smoothing depends on
neighbouring samples; it has no universal percentage reduction.
[RFC 0013](rfcs/rfc-0013-bumpy-road-semantic-alignment.md) records the
reproduction, gap analysis and proposed structural strategy. That proposal does
not change the current defaults or configuration schema.

**The `?` operator.** `?` is a branch: the detector charges it as the
early-return `if` it abbreviates, not as zero and not as its lowered two-arm
`match`, as decided in [ADR 0016](adrs/adr-0016-question-mark-is-a-branch.md).

**Phase 5 implementation decisions.**

- Treat function and segment line ranges as one-based and inclusive.
- Reject any segment that does not intersect the function line range (do not
  clamp it), so span-mapping mistakes fail fast during lint development.
- Rasterize segments using a difference array, so the build cost is
  `O(lines + segments)` per function.
- Require `window` to be positive and odd, so the average is centred.
- Contract the smoothing window at the start/end of a function rather than
  padding, so edges are deterministic without introducing extra artefacts.
- When configuration values are invalid (negative threshold, even/zero window,
  negative weights), fall back to defaults and log at debug level rather than
  panicking.
- Include the lint in the aggregated `whitaker_suite` crate by default as a
  stable rule, while still allowing direct usage by loading the lint crate.

**Numeric and span boundaries.** Fluent diagnostic integer arguments are signed
64-bit values, so `diagnostic_integer_argument` and
`saturating_diagnostic_integer` clamp oversized counts at `i64::MAX`.
`SegmentWeight::Fixed` keeps its supplied value, while
`SegmentWeight::Predicate` uses `saturating_branch_count` and
`predicate_segment_weight` to cap branch counts at `u32::MAX` before scaling.
Compiler `BytePos` offsets are `u32`; `span_byte_offset_range` rejects any
highlighted range with an unrepresentable endpoint. `line_range_byte_offsets`
also rejects starts before the snippet's base line, reversed ranges, and starts
missing from its line table; when the end line has no following entry, it uses
the snippet length as the end offset. A rejected or unrepresentable range omits
the secondary label while preserving the primary diagnostic. The
conditional-branch lint uses the same signed boundary for Fluent counts.
Boundary tests cover the maximum accepted values and the first values above
them.

Production tests that pass values beyond a `usize` boundary use
`#[cfg(target_pointer_width = "64")]`; 32-bit targets cannot represent those
inputs. Bumpy Road tests `diagnostic_arguments_saturate_oversized_bump_counts`
and `span_mapping_omits_unrepresentable_offsets` in `driver/diagnostic.rs`, plus
`production_diagnostic_arguments_saturate_at_the_signed_boundary`,
`production_predicate_weight_saturates_excess_branches`,
`production_span_offset_ranges_reject_an_unrepresentable_end`, and
`production_line_range_mapping_rejects_an_unrepresentable_offset` in
`driver/numeric.rs`. The conditional-branch test is
`production_diagnostic_arguments_saturate_at_the_signed_boundary` in its
`driver/numeric.rs`.

**Algorithm sketch.**

1. Walk the function HIR, updating depth and collecting segments for blocks,
   branches, and predicate spans.
2. Rasterize segments to per-line values, then smooth with the configured
   window.
3. Detect bumps where the smoothed value meets or exceeds `threshold`.
4. Emit a diagnostic on the function name span when bumps ≥ 2, attaching labels
   on the largest intervals and explaining that distribution (multiple peaks)
   is the issue.

**Configuration** (via `dylint.toml`).

<!-- markdownlint-disable MD033 MD013 -->
<pre><code class="language-toml">[bumpy_road_function] threshold = 2.5 window =
3 min_bump_lines = 2 include_closures = false weights = { depth = 1.0,
predicate = 0.5, flow = 0.5 } </code></pre>
<!-- markdownlint-enable MD033 MD013 -->

**Diagnostics and guidance.** The lint recommends extracting helper functions
or refactoring highlighted sections. Secondary labels point to the top bumps,
and a note clarifies that the smell concerns several peaks rather than a single
deep nest.

**Precision considerations.** Provenance comes from
`whitaker_lint_core::hir::node_origin::is_generated`, which treats macro and
AST-pass marks as generated and lowering desugarings as transparent. Generated
branching contributes neither predicates nor nesting depth, so `assert!`,
`matches!`, and derived or otherwise generated bodies add no noise. Generated
structure is still descended so authored descendants — macro arguments, lowered
loop bodies, and match guards — are scored. Guard-clause heavy functions
typically remain below the threshold after smoothing. Deep single nests fall
under other lints such as `excessive_nesting`.

Transparent lowering means a source `for` loop reaches the builder as an outer
`match` over `IntoIterator`, a `loop`, and an inner `match` over
`Iterator::next`, all carrying the loop's own spans. Scoring those nodes
individually charges one nesting depth per arm plus two control-flow weights
over lines the author wrote once, so an ordinary `for` loop measured roughly
three times the weight of the equivalent `while` loop. `SegmentBuilder` treats
`MatchSource::ForLoopDesugar` as the single construct the author wrote: the
iterator expression, then one nesting level over the authored body. The body
stays measurable, so conditional clusters inside a `for` loop are still
detected. A plain `loop` remains weighted by its block, which is what the
author wrote.

The shared contribution is nesting depth, not total weight. A `while` loop's
condition is an authored predicate and `handle_while_loop` charges it through
`visit_predicate`; a `for` loop has no authored condition, because its iterator
protocol is lowering. A `while idx < n` loop and a `for` loop over the same
body therefore differ by one predicate weight with the default settings. A
direct `while let Some(value) = iter.next()` condition is the exception:
`push_predicate_segment` skips `ExprKind::Let`, so that form carries nesting
depth only and matches the `for` loop exactly.

The `?` operator is lowered into a `match` too, but it is scored differently
from a `for` loop, because `?` is a branch
([ADR 0016](adrs/adr-0016-question-mark-is-a-branch.md)). `value?` becomes a
`match` over `Try::branch` with a success arm binding the value and a residual
arm returning from the enclosing function, so scoring both arms charged a
propagation as two nested branches. `SegmentBuilder` treats
`MatchSource::TryDesugar` as the handwritten early-return branch it
abbreviates: the scrutinee is walked, because it is the expression the author
applied `?` to, and the `?` token is charged one predicate branch, one nesting
depth, which is what the authored early-return `if` earns, while the lowered
arms contribute nothing. The discrimination survives: an explicit `match` over
the same fallible call is still charged for its two authored arms, which is
what the author wrote there.

**Performance.** The pass is linear in the size of each function’s HIR. Segment
rasterization touches at most the number of lines in the function, keeping the
overhead negligible for typical Rust code.

**Test plan.** Provide UI cases covering two separated nested blocks,
distributed complex predicates, guarded matches, and negative examples (single
peak, guard clauses, macro-heavy code from external crates).

**Implementation notes.** Use `SourceMap` for line mapping and
`whitaker_lint_core::hir::node_origin::is_generated` to decide when a node is
generated. Generated structure is descended without being recorded, so authored
descendants — macro arguments, lowered loop bodies, and guards — are scored.
The authored depth management, including the manual
`visit_expr_with_depth`/`visit_block_with_depth` bookkeeping and the
`DesugaringKind::WhileLoop` special case, is unchanged. Consider extracting the
signal/bump detector into an internal helper crate for unit tests. The approach
dovetails with `conditional_max_n_branches` and other maintainability lints for
a complementary suite.

**Verdict.** The Bumpy Road lint is realistic and actionable. It approximates
CodeScene’s smell by emphasising the distribution of complexity within a single
function and is suitable as a stable Dylint rule in the default suite.

## 13) Maintenance policy

- Treat nightly pin as a floor; bump alongside `dylint_linting`.
- Version each lint crate independently; offer `whitaker_suite` for
  convenience.
- Keep a changelog; document behaviour changes (e.g., conditional lint
  semantics).

## 14) Deliverables checklist

- [ ] Eight `cdylib` crates under `crates/*` with skeletons.
- [ ] `common` helpers.
- [ ] Optional `whitaker_suite` aggregated crate.
- [ ] Optional `installer` CLI.
- [ ] UI tests per crate.
- [ ] CI workflows.

## 15) Phased roadmap (small, nested tasks)

> [!NOTE]
> The historical phased outline below captures the original suite-delivery
> sequence. Active follow-on planning for the later specialist phases now lives
> in [docs/roadmap.md](roadmap.md), with detailed architecture in the companion
> design documents for ownership-shape lints, async-trait hygiene,
> test-support dead-code analysis, and cargo-compile-hygiene.

### Phase 0 — Repo scaffolding

- Initialize workspace
  - Create `Cargo.toml` with `[workspace]`, resolver = 2, members = `crates/*`,
    `common`, `suite`, `installer`.
  - Add `rust-toolchain.toml` (pin nightly) and `rustfmt.toml`.
  - Add `dylint.toml` (empty to start).
- Set up licensing, CODEOWNERS, CONTRIBUTING, README.
- Add a minimal `justfile`/Makefile for common commands.

### Phase 1 — Common infrastructure

- Implement `common` crate helpers
  - Attribute helpers; context (`in_test_like_context`, `is_test_fn`,
    `is_in_main_fn`).
  - Type helpers; span helpers; visibility helpers.
  - Diagnostics helpers and suggestion utilities.
- Add `dylint_testing` harness macro.
- CI skeleton
  - Workflow with cache + matrix (Linux/macOS/Windows).
  - Jobs: build; UI tests on all lints.

### Phase 2 — Implement seven core lints

- `function_attrs_follow_docs` (order checks + UI tests)
- `no_expect_outside_tests` (receiver type check + context guard + UI tests)
- `public_fn_must_have_docs` (effective visibility + UI tests)
- `module_must_have_inner_docs` (inline/file modules + UI tests)
- `conditional_max_n_branches` (**complex predicate** detector)
  - Count predicate branches; config `max_branches`; examples in diagnostics;
    UI tests for `if`/`while`/guards.
- `test_must_not_have_example` (doc text scan + UI tests)
- `module_max_lines` (line counting + config + UI tests)

### Phase 3 — Additional restriction lint (separate crate)

- `no_unwrap_or_else_panic`
  - Detect panicking closure; config `allow_in_main`.
  - UI tests: direct panic, allowed in tests; note indirect-panic limitation.

### Phase 4 — Aggregated suite (optional)

- `whitaker_suite` cdylib with all lints as constituents; combined pass macro.
- UI test verifying registration via `cargo dylint`.

### Phase 5 — Installer CLI (optional)

- Enumerate cdylibs; build `--release`; run `dylint-link`; copy to dest.
- Print `DYLINT_LIBRARY_PATHS` snippet.
- Smoke-test with a tiny sample project.

### Phase 6 — Configuration, docs, and examples

- Per-lint docs: rationale, why, how to fix (include *Decompose Conditional*
  guidance).
- `examples/` projects (before/after and a kitchen sink crate).
- VS Code/rust-analyser override command snippet.

### Phase 7 — CI hardening and QA

- Enforce `cargo dylint -- -D warnings`, `cargo clippy -D warnings`,
  `cargo fmt --check`.
- Feature matrix for `clippy_utils` on/off.
- Deterministic UI tests; add `just fix-ui` target.

### Phase 8 — Publishing & consumer integration

- Tag/publish or provide Git URL usage.
- Document consumer setup via `[workspace.metadata.dylint]`.
- Adoption checklist for downstream teams.

### Phase 9 — Field feedback and tuning

- Collect FP/FN reports; add fixtures.
- Adjust defaults (`max_branches`, `max_lines`); add targeted allowlists.

### Phase 10 — Extensions (nice-to-haves)

- Experimental **Bumpy Road** lint behind a feature flag.
- Auto-suggestions for local-binding extraction in complex predicates.
- Optional JSON report of lint counts per crate/module.

### Phase 11 — Maintenance

- Track rustc/dylint; bump nightly + deps in lockstep.
- Maintain CHANGELOG; periodic re-runs of examples; refresh UI snapshots.

______________________________________________________________________

## 16) Phase 3 documentation design decisions

This section records design decisions made during Phase 3 consumer guidance and
workspace metadata documentation work.

> [!NOTE]
> The installer-first CLI model described in this section is now historical
> context. New CLI work should follow the
> [Whitaker CLI design](whitaker-cli-design.md), which proposes a single
> `whitaker` binary, `whitaker.toml` as the canonical config file, unified
> `check`/`install`/`ls`/`doctor` commands, and first-class localization and
> accessibility requirements.

### CLI documentation placement

**Decision:** Document `whitaker-installer` CLI in the existing
`users-guide.md` rather than creating a separate file.

**Rationale:** Keeping all consumer-facing documentation consolidated reduces
navigation overhead for users. The CLI is an optional convenience tool that
complements the workspace metadata approach; it does not warrant standalone
documentation. Users benefit from seeing both methods (workspace metadata and
pre-built libraries) in the same guide so they can compare and choose.

### Documentation testing approach

**Decision:** Use rstest-bdd scenarios to validate that documented TOML
examples parse correctly. Tests live in `installer/tests/behaviour_docs.rs`
with feature specifications in
`installer/tests/features/consumer_guidance.feature`.

**Rationale:** BDD scenarios document expected behaviour in human-readable
form, which aligns with the project's existing test patterns. Validating TOML
examples ensures documentation does not drift from valid syntax over time. The
tests are lightweight (parsing only) and run quickly as part of the standard
test suite.

### Installer packaging and distribution

**Decision:** Distribute `whitaker-installer` as a standalone Cargo crate and
make `cargo install whitaker-installer` the primary end-user workflow. For
contributors and CI, install from source via
`cargo install --path installer --locked`. The workspace root does not expose
the binary; ownership lives solely in the installer crate. The design does not
promise prebuilt binaries yet.

**Rationale:** Publishing the installer as its own crate keeps the CLI
discoverable in standard Rust tooling and avoids coupling the binary to the
workspace root. A single owner for the binary eliminates duplicated builds,
boundary ambiguity, and documentation tooling friction. Installing from the
installer crate path preserves a straightforward local workflow while keeping
the package boundary clear.

**Trade-offs considered:**

- **Workspace-root binary exposure** — simplifies `cargo install --path .` but
  reintroduces dual ownership and blurs package boundaries; discarded to keep
  the CLI owned by exactly one crate.
- **Installer-crate-only** — requires `--path installer` for local source
  installs but keeps ownership clear and aligns with the published crate.
- **Separate distribution (prebuilt binaries or bespoke installer)** — offers
  faster installs but adds release automation, platform support, and signing
  responsibilities that are out of scope for Phase 3.

**User impact:** End users follow the same workflow documented in the user's
guide (`cargo install whitaker-installer`), while contributors use an explicit
path install. The installer remains an optional convenience layer; users can
still rely on workspace metadata and the suite without installing the CLI. The
decision records the Phase 3 packaging model and guards against regressions to
workspace-root binary exposure.[^1][^2]

**MSRV decision:** `whitaker-installer` declares Rust 1.88 as its minimum
supported Rust version. The repository's `installer-msrv-check` Makefile target
performs a locked source install with Rust 1.88 into a temporary root and runs
the resulting binary's `--version` command. This real installation boundary is
the authoritative compatibility check for installer changes. The installer
keeps the `zip` dependency on the 7.2-compatible line because `zip` 8 requires
Rust 1.88; only its Deflate feature is enabled.

`whitaker-common` declares Rust 1.88 and the root `whitaker` crate Rust 1.91.
Rust 1.88 is the oldest release on which `whitaker-common` and
`whitaker-installer` build with the newest dependencies Cargo picks. Rust 1.91
is a chosen minimum for `whitaker`, not a measured one: in December 2026 the
crate also built that way on 1.90. The
[fresh consumer check](developers-guide.md#fresh-consumer-check) builds all
three published crates without this repository's lockfile, because a locked
build does not show what other users get.

### Installer release artefacts (cargo-binstall)

**Decision:** Support `cargo binstall whitaker-installer` by publishing GitHub
Release assets that follow cargo-binstall defaults and by adding
`[package.metadata.binstall]` entries to `installer/Cargo.toml`.

**Rationale:** cargo-binstall provides a faster install path for users who do
not want to compile from source. Matching the default binstall naming and
layout keeps configuration minimal and reduces release automation complexity.
Because cargo-binstall resolves the latest version from crates.io, every
published version must have a corresponding GitHub Release with matching
assets; otherwise `cargo binstall` will fail for the most recent version.

**Release workflow requirements:**

- Build and publish release archives for the supported target triples:
  - `x86_64-unknown-linux-gnu`
  - `aarch64-unknown-linux-gnu`
  - `x86_64-apple-darwin`
  - `aarch64-apple-darwin`
  - `x86_64-pc-windows-msvc`
- Build the installer binary for each supported target triple using
  `cargo build -p whitaker-installer --release --target <triple>`.
- Package each build into an archive named
  `whitaker-installer-<target>-v<version>.tgz` (use `.zip` for Windows).
- Ensure the archive contains a top-level directory named
  `whitaker-installer-<target>-v<version>/` with the binary inside
  (`whitaker-installer` or `whitaker-installer.exe`).
- Generate an SHA-256 sidecar for each archive named
  `whitaker-installer-<target>-v<version>.<ext>.sha256`.
- Publish the archives and checksum sidecars as assets on a GitHub Release
  tagged `v<version>` so binstall can resolve the `pkg-url` template and users
  can verify downloaded archives independently.
- Publish `whitaker-installer` to crates.io with the same `version` used for
  the release tag and asset names; cargo-binstall resolves the latest version
  from the registry before downloading GitHub assets.

**Installer metadata:**

- Add `[package.metadata.binstall]` with `pkg-url`, `bin-dir`, and `pkg-fmt`
  defaults matching the archive naming scheme.
- Add a Windows override to use `pkg-fmt = "zip"` and a `.zip` `pkg-url` for
  the `x86_64-pc-windows-msvc` target.
- `v<version>` must match the crate `package.version` exactly; if a
  pre-release identifier is used (for example, `0.2.0-rc.1`), mirror it in the
  release tag and asset names without adding extra suffixes or prefixes.
- The metadata should mirror the archive layout explicitly. Example:

```toml
[package.metadata.binstall]

pkg-url = "https://github.com/leynos/whitaker/releases/download/v{version}/{name}-{target}-v{version}.tgz"

bin-dir = "{name}-{target}-v{version}/{bin}{binary-ext}"

pkg-fmt = "tgz"

[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]

pkg-url = "https://github.com/leynos/whitaker/releases/download/v{version}/{name}-{target}-v{version}.zip"

pkg-fmt = "zip"
```

This template relies on cargo-binstall placeholders for `{name}`, `{version}`,
`{target}`, `{bin}`, and `{binary-ext}`. The archive extension is literal, not
`{archive-format}`: binstall probes several spellings of that placeholder for
`tgz` (`tgz`, then `tar.gz`), and each probe is another GitHub API call that a
rate-limited runner can fail, while the release publishes only `.tgz`. The
`{binary-ext}` placeholder is `.exe` for Windows targets, so the resolved path
names `whitaker-installer.exe` inside the Windows archive (#592).

**Implementation status:** The `[package.metadata.binstall]` entries above have
been added to `installer/Cargo.toml` and are validated by unit tests in
`installer/src/binstall_metadata_tests.rs` and BDD scenarios in
`installer/tests/features/binstall_metadata.feature`.

**Implementation status (4.3.1, extended by 3.5.3):** The release workflow at
`.github/workflows/release.yml` builds and packages the installer binary for
all five supported targets, generates per-archive SHA-256 sidecars, and
publishes the archives plus checksums to GitHub Releases. From 0.4.0 it also
builds and packages the root `whitaker` binary for the same targets, in a
separate build command. The `release_packaging` module in
`installer/src/release_packaging.rs` provides archive creation logic for both
executables, validated by unit tests and BDD scenarios in
`installer/tests/features/installer_release.feature`.

**Linux compatibility decision:** Published x86_64 GNU/Linux installer,
dependency-tool, and lint artefacts are built on Ubuntu 22.04 and must not
require any glibc symbol newer than `GLIBC_2.35`. The read-only
`scripts/check_glibc_baseline.py` release adapter validates explicit ELF paths
after build and before upload; it does not own building, packaging, extracting,
downloading, or executing artefacts. The tagged release workflow separately
extracts the packaged installer and dependency tools on Ubuntu 22.04 and runs
all three executable surfaces before publication.

[^1]: <https://github.com/leynos/whitaker/pull/93>
[^2]: <https://github.com/leynos/whitaker/pull/93#discussion_r1234567890>

### Dependency binary releases

**Decision:** Publish repository-hosted `cargo-dylint` and `dylint-link`
binaries from the same GitHub release surface Whitaker already uses, and make
the installer prefer those archives before running Cargo installers.

**Rationale:** This keeps the required dependency-tool versions auditable in
the repository, reduces dependence on the end user's Cargo network path, and
lets Whitaker ship exact upstream binaries for the same five supported targets
used by the installer itself.

**Implementation decisions (4.3.2):**

- Commit the required upstream package metadata to
  `installer/dependency-binaries.toml`. This file is the single source of truth
  for package name, executable name, version, licence, and repository URL.
- Package dependency binaries with deterministic archive names:
  `cargo-dylint-<target>-v<version>.tgz` / `.zip` and
  `dylint-link-<target>-v<version>.tgz` / `.zip`.
- Generate one shared provenance asset,
  `dependency-binaries-licences.md`, from the committed manifest and upload it
  alongside the archives.
- Extend `.github/workflows/rolling-release.yml` so dependency binaries are
  rebuilt only when `installer/dependency-binaries.toml` changes on `main`, or
  when the workflow is run manually with `force_dependency_binary_rebuild=true`.
- Extend `.github/workflows/release.yml` so tagged releases publish the same
  dependency-binary archives and provenance document next to the
  `whitaker-installer` archives.
- Keep the dependency-tool installer in `installer/src/deps/mod.rs` so its
  implementation children, including `install.rs`, remain colocated with the
  module that owns the fallback policy.
- Teach `installer/src/deps/mod.rs` to install missing tools in this order:
  repository archive, `cargo binstall`, then `cargo install`. Repository-path
  failures stay non-fatal and degrade cleanly into the Cargo fallback path.

**Installer-side behaviour:** The installer now resolves the current host
target from the supported target matrix, downloads repository assets into the
user's local bin directory, ensures Unix executables are marked runnable, and
then re-runs the same version check used for discovery. If verification fails,
the installer logs the fallback and continues with Cargo-based installation.

### Prebuilt Dylint lint library distribution

**Decision:** Distribute prebuilt lint libraries as rolling release assets
built with the pinned toolchain. The installer prefers a verified download,
extracts to `~/.local/share/whitaker/lints/<toolchain>/<target>/lib`, and falls
back to local compilation when no matching artefact is available.

**Rationale:** This reduces first-run latency on common platforms while keeping
toolchain alignment and a deterministic fallback. A rolling release tag keeps
the latest assets discoverable without tagging every commit.

**Scope notes:** Linux builds target a conservative glibc baseline; musl
artefacts remain optional. The decision is recorded in
`docs/adrs/adr-0001-prebuilt-dylint-library-distribution.md` (Accepted
2026-02-03).

**Implementation decision (2026-02-18):** The installer now derives prebuilt
extraction paths from `BaseDirs::whitaker_data()` and writes libraries to
`<data_dir>/lints/<toolchain>/<target>/lib`. Wrapper scripts and shell snippets
use that exact `lib` directory for `DYLINT_LIBRARY_PATH`. Local build staging
continues to honour `--target-dir` and existing release-layout behaviour.

**Implementation decision (2026-02-21):** The installer now records local
aggregate metrics at `<data_dir>/metrics/install_metrics.json`, counting only
successful installs. Each successful run increments either the
download-installs counter or the build-installs counter and adds elapsed
installation time to a cumulative total. Download and build rates use
successful installs as the denominator. Metrics storage failures are non-fatal:
the installer logs a warning and still exits successfully. If the metrics file
is malformed, the installer resets it to defaults and records the current run.

### Workspace metadata example selection

**Decision:** Include examples for suite-only, individual crates,
version-pinned (tag and commit), and pre-built path configurations in the
user's guide.

**Rationale:** These cover the primary consumer use cases:

- **Suite-only** — Simplest setup for projects wanting all lints with minimal
  configuration.
- **Individual crates** — For projects needing selective lint adoption or
  independent version pinning.
- **Version pinning** — Essential for reproducible CI builds.
- **Pre-built path** — Enables faster lint runs when libraries are pre-staged
  via `whitaker-installer`.

The examples progress from simple to advanced, matching the learning curve for
new adopters.

Flowchart: consumer decision flow for adopting Whitaker lints, showing suite
versus individual crate choices, installation and workspace configuration
options, version pinning strategies, and final lint execution.

```mermaid
flowchart TD
    A_start[Start: Want Whitaker lints in project] --> B_decide_mode{Prefer simplest setup and all lints enabled?}
    B_decide_mode -->|Yes| C_suite[Use aggregated suite pattern = whitaker_suite]
    B_decide_mode -->|No| D_selective{Require selective lints or independent version pinning?}

    C_suite --> E_install_choice{Prefer pre_built libraries?}
    D_selective --> F_individual[Use individual crates pattern = crates/*]

    E_install_choice -->|Yes| G_run_installer[Run whitaker_install to build and stage suite]
    E_install_choice -->|No| H_use_git[Use git source in workspace metadata only]

    F_individual --> I_version_pin{Require reproducible CI builds?}
    I_version_pin -->|Tag| J_tag_pin[Pin using tag field tag = v0.1.0]
    I_version_pin -->|Commit| K_rev_pin[Pin using rev field rev = abc123…]
    I_version_pin -->|No| L_unpinned[Use git without tag or rev]

    G_run_installer --> M_workspace_path[Configure workspace_metadata_dylint with path to staged libs]
    H_use_git --> N_workspace_git[Configure workspace_metadata_dylint with git and pattern]

    M_workspace_path --> O_set_env[Set DYLINT_LIBRARY_PATH in shell config]
    N_workspace_git --> O_set_env
    J_tag_pin --> O_set_env
    K_rev_pin --> O_set_env
    L_unpinned --> O_set_env

    O_set_env --> P_run_lints[Run cargo_dylint_all]
    P_run_lints --> Q_end[End]
```

*Figure 1: Consumer decision flow for Whitaker lint adoption.*

### Lint documentation structure

**Decision:** Document each lint with consistent sections: Purpose, Scope and
behaviour, Configuration, What is allowed, What is denied, How to fix.

**Rationale:** This structure mirrors the existing lint documentation pattern
established for `no_unwrap_or_else_panic` and `function_attrs_follow_docs`. It
ensures users can quickly find the information they need without reading the
full section. The "How to fix" sections provide actionable guidance rather than
just describing what is wrong.
