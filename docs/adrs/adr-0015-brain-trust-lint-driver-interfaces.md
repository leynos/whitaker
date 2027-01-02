# Architectural decision record (ADR) 0015: brain trust lint driver interfaces

## Status

Accepted (2026-09-27): Hold `whitaker-common` and `whitaker_sarif` as
independent leaves and place the brain trust finding-to-SARIF mapping in a
third adapter crate, `whitaker_brain_trust_sarif`, whose manifest cannot name
the localization stack; and fix the location, capture, rendering, lifecycle,
and language-boundary contracts here rather than leaving each consumer to
reinvent them.

## Date

2026-09-27.

## Context and problem statement

The `brain_type` and `brain_trait` lints (roadmap items 6.2 and 6.3) detect
types and traits whose complexity and cohesion have grown past a threshold.
Both lints must resolve a compiler span to a location, walk compiler
intermediate representation (HIR) to populate metric builders, turn
decomposition advice into both a compiler diagnostic and a Static Analysis
Results Interchange Format (SARIF) result, and do so under a lint-pass
lifecycle that begins before the crate has been fully visited and ends after
rustc would otherwise have dropped the pass.

None of that is a single consumer's business. Roadmap item 6.2.4 builds
`brain_type`, 6.3.3 builds `brain_trait`, 6.5.1 emits brain trust findings as
SARIF, and 6.6.2 and 6.6.3 localize the diagnostics. Six roadmap items would
otherwise each decide for themselves how a `rustc_span::Span` becomes a file
identifier, which HIR callbacks capture what, when a suggestion is computed,
how a finding reaches the compiler, and which text is translated. Those choices
interlock: the location rule determines what the diagnostic can point at, the
capture rule determines whether the lightweight threshold can see a complete
method set, and the emission rule determines whether the diagnostic is raised
at the node it names.

The question is therefore not what the lints should measure — the design
document settles that — but where the seam lies between compiler-facing code
and the pure domain, and what crosses it.

Two constraints make the seam non-obvious.

The first is a dependency cycle. `whitaker-common` holds the domain: metric
builders, evaluation, decomposition advice, spans, and the localization helpers.
`whitaker_sarif` holds the SARIF 2.1.0 model. The mapping from a finding to a
SARIF result needs both, because a `FindingLocation` carries a
`RepoRelativePath` and a `SourceSpan` from the domain while a `Run` is a wire
type. If either crate depends on the other, the other's reason for existing is
undermined: `whitaker-common` is published
(`.github/workflows/release.yml:338`) and `whitaker_sarif` is not
(`crates/whitaker_sarif/Cargo.toml:5`).

The second is that `whitaker-common` reaches its localization stack
unconditionally. `common/src/lib.rs:14` is a bare `pub mod i18n;` with no `cfg`
gate, and `common/Cargo.toml:11-12` declares `[features] default = []` while
`fluent-templates` is a non-optional dependency (`common/Cargo.toml:17`). A
rule of the form "SARIF is English-only, and the crate that writes it must not
be able to load a Fluent bundle" therefore cannot be expressed as "that crate
does not depend on `whitaker-common`". It has to be expressed against the
localization dependencies themselves.

Concurrent with this ADR, roadmap item 6.5.1 carries its own execplan proposing
a different placement, so the two documents must be reconciled rather than
merged.

## Decision drivers

- Keep the cycle broken without disturbing what either leaf is for:
  `whitaker-common` must remain publishable and `whitaker_sarif` must remain a
  pure wire-format model.
- Make every rule that a future implementer could get wrong without noticing
  decidable by inspecting one manifest, one type, or one callback.
- Preserve the byte-stability that the merge and continuous-integration
  comparison workflow depends on.
- Keep the lightweight gate cheap, so deep analysis runs only for subjects
  that have already crossed a threshold.
- Keep compiler-facing code out of the pure domain, so the domain can be
  tested without a compiler.
- Give a reader a way to suppress each lint, through `dylint.toml`
  configuration rather than through source annotations.

## Requirements

### Functional requirements

- `BTD-REQ-01`: a `rustc_span::Span` and a typing context must yield a
  repository-root-relative file identifier and a `SourceSpan`.
- `BTD-REQ-02`: HIR traversal must populate `TypeMetricsBuilder` and
  `TraitMetricsBuilder`.
- `BTD-REQ-03`: `DecompositionSuggestion` values must reach diagnostic and
  SARIF rendering.
- `BTD-REQ-04`: the lint-pass lifecycle must collect and finalize findings.
- `BTD-REQ-05`: the boundary between English SARIF text and localized
  diagnostics must be stated.

Requirement identifiers quote `docs/roadmap.md:288-297`, where item 6.1.3 names
this ADR as its deliverable.

### Technical requirements

- No rule may require a change to an existing public signature in either leaf
  crate, since `whitaker-common` is published.
- No new production dependency may be introduced into either leaf crate.
  Development dependencies are exempt: `whitaker_sarif` already carries `toml`
  and `cap-std` for the architecture-fitness guard in
  `tests/architecture_boundary.rs`, and `whitaker-common` carries `proptest`,
  `regex`, and `logtest`. A dev-dependency reaches no published artefact, so it
  cannot break the publish contract this rule exists to protect.
- Output must be byte-stable across runs and across compilation units.
- The SARIF output must conform to SARIF 2.1.0, including its column and
  end-column conventions.

## Options considered

The three options below concern the crate-edge decision, which is the only
choice here that changing later would break published artefacts. The capture
strategy and the emission lifecycle are compared after it.

### Option A: `whitaker-common` depends on `whitaker_sarif`

The domain would own the SARIF mapping by depending on the wire model. This is
the smallest change in file terms, and it puts the mapping next to the metrics
it reads.

It is rejected on two counts. It breaks `cargo publish -p whitaker-common`:
`whitaker-common` is published while `whitaker_sarif` carries
`publish = false`, so the packaged manifest would carry an unresolvable
registry requirement. And it inverts the dependency that the layering exists to
preserve — a pure domain would depend on a wire format, so every consumer of
the metrics would also acquire the SARIF model.

### Option B: `whitaker_sarif` depends on `whitaker-common`

The wire model would depend on the domain in order to offer the mapping as an
inherent capability. This is acyclic and publishable, and it keeps the mapping
in one crate.

It is rejected because it drags the localization stack into every consumer of
the SARIF model. `whitaker_sarif`'s only current consumer is the clone
detector, which has no use for Fluent bundles, and `common/src/lib.rs:14` makes
`i18n` unreachable-by-cfg from any dependent. It also leaves the mapping inside
`whitaker-common`'s orbit if that is where the module is placed, beside
`common/src/i18n/`, where no manifest check can distinguish a mapping that
writes English text from one that resolves a Fluent key.

### Option C: a third adapter crate depends on both (chosen)

Neither leaf depends on the other. A new `crates/whitaker_brain_trust_sarif`,
marked `publish = false`, depends on both and owns the mapping.

This mirrors the shape the repository already uses for the clone detector:
`crates/whitaker_clones_core` depends on `whitaker_sarif` and is itself
`publish = false` (`crates/whitaker_clones_core/Cargo.toml:5,21`), while
depending on no compiler crate. The adapter is the only crate that must know
both vocabularies, and it is the only crate that needs to.

| Topic                                           | Option A                              | Option B                        | Option C                     |
| ----------------------------------------------- | ------------------------------------- | ------------------------------- | ---------------------------- |
| Cycle                                           | Broken                                | Broken                          | Broken                       |
| `whitaker-common` publishable                   | No: unresolvable registry requirement | Yes                             | Yes                          |
| `whitaker_sarif` a pure model                   | Yes                                   | No: gains the domain and Fluent | Yes                          |
| Mapping crate's manifest names the Fluent stack | n/a                                   | Yes                             | No: its absence is checkable |
| Existing precedent                              | None                                  | None                            | `whitaker_clones_core`       |
| New crates                                      | 0                                     | 0                               | 1                            |

_Table 1: Comparison of crate-edge options._

Option B is the strongest alternative and the one the 6.5.1 execplan
effectively proposes. It is rejected because the property it gives up — that
the English-only rule is a manifest fact rather than a convention — is the
property that makes the rule enforceable at all.

### Capture strategy: single-phase fan-out against two-phase capture

The first draft of this decision required a single traversal that fanned out to
all four metric sinks as it went. That makes the traversal itself the deep
analysis, so the lightweight threshold can only gate the clustering step, and
it forces the pass to retain six string collections per method for every type
in the crate until the crate has been fully visited.

The chosen strategy is two-phase. Cheap scalars are recorded during the
callbacks — per method, a `DefId`, a name, a `BodyId`, a `Span`, and a line
count. At finalization the lightweight threshold is evaluated against the
_complete_ accumulated method count, and only then are the surviving subjects'
bodies re-fetched through the typing context and walked deeply.

This satisfies both halves of a requirement that a single phase cannot: the
design document states that deep analysis runs only after lightweight
thresholds are crossed (`docs/brain-trust-lints-design.md:361-365`), and the
gate must see a complete method count to be meaningful. Where no sound
prefilter exists the crossing admits every subject, as the capture rules below
establish; the two-phase split still saves phase one's retention, which is the
larger cost. `BodyId` is `Copy` and carries no lifetime, so phase one can live
on a pass struct that is not parameterized by the compiler's lifetime — which
every shipped driver's is not
(`crates/bumpy_road_function/src/driver/mod.rs:75`).

### Emission lifecycle: emit during traversal against defer to crate-post

Emitting during traversal is what nine of the ten shipped lint crates do, by
calling `cx.emit_span_lint`. For a per-item lint that is correct, because the
context's notion of "the item currently being linted" is the item just visited.

It is rejected here because the deferred lifecycle is the one both lints need,
and because deferral moves the node at which the lint level is resolved away
from the item being linted. The two lints reach that requirement by different
routes, which is worth stating plainly rather than papering over.

`brain_type` is whole-crate by necessity. A type's methods are spread across
arbitrarily many `impl` items, so no single callback has seen enough to decide
anything, and the gate cannot run until the crate has been fully visited.

`brain_trait` is not. Its unit of analysis is a single trait definition
(`docs/brain-trust-lints-design.md:60-64`), and every item it measures — a
required method, a default method body, an associated type, an associated const
— lives inside the one `ItemKind::Trait` item. `TraitMetricsBuilder` reflects
that shape: it is constructed with a trait name and accepts only trait items
(`common/src/brain_trait_metrics/metrics.rs:120-235`), so it needs no data from
any other item. A trait's `check_item` callback has therefore seen everything
the lint needs, and emitting there would be correct on its own terms. This is
not a hypothetical: `crates/bumpy_road_function/src/driver/mod.rs:99-100`
reaches a trait default body's `BodyId` synchronously from `check_trait_item` —
the same data `brain_trait` would need — so an immediate-emission path is
demonstrably available.

`brain_trait` is nonetheless deferred. The reason is uniformity of the seam,
not a constraint that forced the choice. Both lints share this ADR, and a
future contributor reading one lifecycle contract with a single carve-out is
more likely to reintroduce the level-resolution bug below in the lint that has
the exception than to reproduce the exception faithfully. Deferral also gives
the two lints one deterministic-order guarantee and one artefact handoff
instead of two. The cost is real and is accepted: `brain_trait` pays a deferral
it did not need.

Deferral moves where the lint level is resolved. `LateContext::opt_span_lint`
resolves the lint level at `self.last_node_with_lint_attrs`
(`rustc_lint/src/context.rs:600-615`, field at `:500`), which at crate-post
time is the crate root. The ordinary `cx.emit_span_lint` path would therefore
resolve the level at the crate root rather than at the trait — and it is
precisely because `brain_trait` could otherwise emit immediately that the
hazard is worth stating for it explicitly.

The chosen lifecycle is deferred emission through a path that takes the
subject's `HirId` explicitly, so the level is resolved at the subject. Note
that this is a correctness property of the emission path, not an undertaking
that `#[allow]` is how users suppress the lint; see lifecycle rule 1 and
`Goals and non-goals`.

## Decision outcome / proposed direction

Adopt Option C, with two-phase capture and `HirId`-aware deferred emission.

In the context of two whole-crate complexity lints that must each produce both
a localized compiler diagnostic and an English SARIF result, facing a
dependency cycle between the pure domain and the wire-format model and a
localization stack that no feature gate can hide, Whitaker chooses a third
adapter crate owning the mapping, over making either leaf depend on the other,
to keep both leaves fit for their purpose, accepting a new crate and the
requirement that the language boundary be stated as a dependency rule rather
than a crate rule.

The dependency direction this establishes:

Screen-reader description: the diagram shows five participants in three tiers.
The top tier holds the two Dylint lint crates and the root `whitaker` crate's
location resolver, all of which use the compiler's internals. The middle tier
holds one adapter crate that maps findings to SARIF. The bottom tier holds two
independent leaf crates that depend on nothing else in the workspace:
`whitaker-common`, the pure domain, and `whitaker_sarif`, the wire-format
model. Arrows point downward only. The two leaves do not depend on each other.

```mermaid
flowchart TD
    A["brain_type / brain_trait lint crates<br/>(rustc_private)"]
    B["whitaker::location resolver<br/>src/location, dylint-driver<br/>(rustc_private)"]
    C["whitaker_brain_trust_sarif<br/>finding to Run mapping<br/>publish = false"]
    D["whitaker-common<br/>domain: metrics, evaluation,<br/>decomposition, paths, spans"]
    E["whitaker_sarif<br/>SARIF 2.1.0 model<br/>publish = false"]
    A --> B
    A --> C
    A --> D
    B --> D
    C --> D
    C --> E
```

_Figure 1: Dependency direction across the brain trust lint driver seam._

Two rules follow from the diagram, and both are load-bearing.

1. **Everything that knows about the compiler lives in the top tier, and
   nothing below it may depend on anything above it.**
2. **`whitaker-common` and `whitaker_sarif` are leaves and must not depend on
   each other.** Wherever the two must meet, they meet in
   `whitaker_brain_trust_sarif`.

The mapping crate depends on `whitaker-common`, because the value crossing the
seam — a `FindingLocation`, carrying a `RepoRelativePath` and a `SourceSpan` —
is a domain type. It must not depend on `fluent-templates` or `unic-langid`,
which is the edge that makes the English-only rule checkable. It must not
depend on a compiler crate either: `SubjectLocation` pairs that domain value
with the `HirId` that deferred emission needs, and it stays in the root
`whitaker` crate, above the seam. The adapter consumes the domain half and
never sees the compiler half.

## Location resolution

The domain has no file identity today: `SourceSpan` holds only start and end
line and column (`common/src/span.rs:50-53`). A sibling type is added rather
than growing it.

**All three types below are planned, not implemented.** `RepoRelativePath`,
`FindingLocation`, and `LocationUnavailable` do not yet exist in
`whitaker-common`: the module that will hold them is `common/src/path.rs`,
which today defines only `SimplePath`. Each block therefore states a contract
with `todo!()` bodies, and the implementing change replaces those bodies rather
than adding the types afresh. Naming them as planned is what stops a reader
from expecting `whitaker_common::path::FindingLocation` to resolve today.

Screen-reader description: the first of the following three code blocks
declares a validated repository-relative path type in `whitaker-common`. It has
a constructing function that validates and normalizes, and an accessor
returning the forward-slashed form used in diagnostics and fingerprints, which
callers must percent-encode before building a SARIF URI. The second declares
the compiler-free location value that crosses the seam, also in
`whitaker-common`, bundling that path with a source span and carrying the
reason a location may be unavailable. The third declares, in the root
`whitaker` crate, the resolving function that takes a late context, a span, and
an `HirId`, and the type it returns: the domain location paired with the
`HirId` the lint driver needs to emit at the right node.

```rust,ignore
// common/src/path.rs — no rustc_private, built on camino.

/// A validated repository-root-relative path, forward-slashed.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoRelativePath(Utf8PathBuf);

impl RepoRelativePath {
    /// Validates and normalizes a candidate path.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is absolute, contains a `..` or `.`
    /// component, carries a drive prefix, or is empty.
    pub fn new(candidate: &Utf8Path) -> Result<Self, PathError> { todo!() }

    /// Returns the decoded, forward-slashed path, for diagnostics and
    /// fingerprints.
    ///
    /// This is **not** a SARIF URI reference and is **not** percent-encoded.
    /// A caller building `artifactLocation.uri` must percent-encode the result
    /// first, or a path containing a space or a `#` will not be a valid URI
    /// reference. See the encoding rule in `Location resolution`.
    #[must_use]
    pub fn as_str(&self) -> &str { todo!() }
}
```

```rust,ignore
// common/src/path.rs, continued — still camino only, still no rustc_private.

/// A subject's location as the domain sees it.
///
/// This is the value that crosses the seam. It carries no compiler type, so
/// the SARIF adapter can name it without gaining a rustc dependency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindingLocation {
    file: RepoRelativePath,
    span: SourceSpan,
}

impl FindingLocation {
    /// Constructs a location from a validated path and a span.
    #[must_use]
    pub fn new(file: RepoRelativePath, span: SourceSpan) -> Self { todo!() }

    /// Returns the repository-relative file.
    #[must_use]
    pub fn file(&self) -> &RepoRelativePath { todo!() }

    /// Returns the span within that file.
    #[must_use]
    pub fn span(&self) -> SourceSpan { todo!() }
}

/// Why a subject's location could not be resolved.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocationUnavailable {
    /// The span has no real backing file.
    NotRealFile,
    /// The source map could not resolve the span.
    Unresolvable,
    /// The path resolved outwith the repository root.
    OutwithRepositoryRoot { path: Utf8PathBuf },
}
```

```rust,ignore
// src/location/mod.rs in the root `whitaker` crate, behind `dylint-driver`.

/// A resolved location for a lint subject, with the node to emit at.
///
/// This is the driver's type, not the adapter's: it pairs the domain's
/// `FindingLocation` with the `HirId` that deferred emission resolves the lint
/// level at (lifecycle rule 1). The `HirId` stays here, above the seam, so the
/// adapter never needs a compiler crate.
#[derive(Clone, Debug)]
pub struct SubjectLocation {
    location: whitaker_common::path::FindingLocation,
    hir_id: rustc_hir::HirId,
}

impl SubjectLocation {
    /// Returns the compiler-free location the SARIF adapter consumes.
    #[must_use]
    pub fn location(&self) -> &whitaker_common::path::FindingLocation { todo!() }

    /// Returns the node whose lint level governs emission.
    #[must_use]
    pub fn hir_id(&self) -> rustc_hir::HirId { todo!() }
}

/// Resolves a compiler span to a repository-relative location.
pub fn resolve_subject_location(
    cx: &rustc_lint::LateContext<'_>,
    span: rustc_span::Span,
    hir_id: rustc_hir::HirId,
) -> Result<SubjectLocation, whitaker_common::path::LocationUnavailable> { todo!() }
```

The normative rules are these.

1. **Home, and where the seam falls.** `RepoRelativePath` and
   `FindingLocation` live in `whitaker-common`, whose invariant is a
   repository-path invariant rather than a SARIF one.
   `resolve_subject_location` lives in the root `whitaker` crate at
   `src/location/mod.rs` behind `dylint-driver` — the established home for
   shared compiler-facing helpers (`src/lib.rs:13-25`), already depended on by
   every lint crate with that feature, and not in the publish set. A new module
   rather than `src/hir/`, which is 374 lines against the 400-line cap in
   `AGENTS.md:31`.
2. **Path source, and the root it is relative to.** The file is obtained from
   the session's source map. A path the compiler reports as relative is
   resolved against the compiler's working directory, not used unchanged; an
   absolute path is used as reported. Either way the result is then derived
   against the repository root and validated there, because it is a
   _repository_-relative path that `RepoRelativePath` promises and a SARIF
   `artifactLocation.uri` requires. Keep those two frames distinct: the
   compiler's frame is the workspace, and only a subsequent derivation makes
   the path repository-relative. Under Cargo the working directory is the
   workspace root and rustc receives a workspace-root-relative source path, so
   the two frames coincide whenever the workspace _is_ the repository — which
   is the case in this repository, where the root `Cargo.toml` is the
   `[workspace]` manifest and no member carries its own. When a workspace is
   nested inside a repository the frames diverge, and a path left
   workspace-relative would name the wrong file at repository level. The
   repository root is therefore not assumed to equal the working directory: it
   is discovered from the file system, and a resolved path that escapes it is
   `OutwithRepositoryRoot` under rule 7 rather than being silently accepted.
   This was confirmed by probe — see `docs/execplans/6-1-3-...md`
   `Artefacts and notes`.
3. **Normalization, and encoding at the URI boundary.** Forward slashes on every
   platform, no leading `./`, no leading slash, no `..` component, per SARIF
   2.1.0 §3.4.3, which requires a relative-path reference under RFC 3986 §4.2.
   No source-path normalization exists in the tree today; the forward-slash
   intent documented at `crates/whitaker_sarif/src/paths.rs:24-25` concerns the
   output artefact directory, not source URIs.

   Normalization is not encoding, and the two must not be conflated.
   `RepoRelativePath::as_str` yields the decoded repository path — the
   characters a reader sees in a diagnostic — and it is **not**
   percent-encoded. Encoding is the SARIF boundary's job rather than the path
   type's, because the same value feeds compiler diagnostics and fingerprints,
   where percent-encoding would be wrong, and `artifactLocation.uri`, where it
   is required. A path containing a space or a `#` must therefore be
   percent-encoded when the mapping builds `artifactLocation.uri`, or the
   result is not a valid URI reference. This is a live case rather than a
   hypothetical: the repository tracks
   `docs/execplans/3.4.6. Record download-versus-build rates.md`, whose name
   contains spaces.

   The incumbent producer does **not** do this. It copies its file path into
   `artefact_location.uri` with no encoding, which is why the clone detector's
   goldens read `"src/a.rs"` verbatim
   (`crates/whitaker_clones_core/src/run0/tests.rs:192`). Its paths happen to
   contain no reserved characters, so the defect is latent rather than
   observable, and no percent-encoder exists anywhere in the tree today. The
   mapping crate is where the encoder belongs, and this rule makes writing one
   a requirement rather than a judgement call. **Recorded as follow-up work**:
   the clone detector shares the defect, and no existing verification property
   covers it, because the properties are over region coordinates rather than
   over URI text.
4. **Column convention.** Lines and columns are one-based, and columns count
   UTF-16 code units, satisfying `RegionBuilder::build`, which rejects a zero
   column (`crates/whitaker_sarif/src/builders/location_builder.rs:91`) and
   matching the unit the repository's only existing SARIF producer counts
   (`crates/whitaker_clones_core/src/run0/span.rs:78-79`, which converts through
   `line_slice.encode_utf16().count()`). The compiler reports zero-based
   `CharPos` columns in Unicode scalar values, and its two line accessors
   differ: `span_to_lines` yields a zero-based `line_index` while
   `lookup_char_pos` yields a one-based `Loc::line` (`rustc_span/src/lib.rs`
   documents the field as "(1-based) line number"). The conversion is stated
   per accessor, and the bases are **not** the same on the line axis: add one to
   `line_index`, but take `Loc::line` unchanged. Adding one to `Loc::line`
   would report every SARIF region one line too high. On the column axis both
   accessors are zero-based in `CharPos`, so both columns are converted to
   UTF-16 code units and then incremented. This ADR specifies `span_to_lines`
   for the resolver, because it supplies the file and both line indices in one
   call; the `lookup_char_pos` bases are recorded here so a later implementer
   who swaps accessors does not carry the wrong offset across.

   The two axes do not terminate alike, and the difference is normative rather
   than cosmetic. `endLine` is **inclusive** — it names the last line the
   region occupies. `endColumn` is **exclusive** — per SARIF 2.1.0 Errata 01
   §3.30.8 it is "one greater than the column number of the last character in
   the region", and "a text region does not include the character specified by
   `endColumn`", so `startColumn: 2, endColumn: 4` spans the two characters
   `bc`. A region ending at the final character of line 3 therefore pairs
   `endLine: 3` with the column _past_ that character, which on a single-line
   region is `startColumn` plus the number of characters in the region, both
   measured in UTF-16 code units — for `bc` that is `2 + 2 = 4`. Setting
   `endColumn` to the last included character's own column is an off-by-one,
   and it is the error the incumbent producer makes — see `Goals and non-goals`
   and `Known risks`. `span_to_region` is the only place the rule is enforced,
   and `VP-2` is the obligation that tests it.
5. **Enforcement point.** `SourceLocation::new` is an infallible `const fn`
   and does not enforce the convention (`common/src/span.rs:31`). The single
   enforcement point is `span_to_region`, which **rejects** a zero line or
   column rather than clamping it. Clamping would convert a driver off-by-one
   into a valid-but-wrong region that no gate can catch. Where a column
   genuinely cannot be determined — a span starting mid-grapheme, a
   tab-indented line under an ambiguous width rule — `startColumn` is omitted
   entirely, which `Region.start_column: Option<usize>` already permits, rather
   than fabricating `1`.
6. **No real file.** Macro expansions, command-line inputs, doctests, and any
   non-real `FileName` yield `Err(NotRealFile)`. The lint still emits its
   compiler diagnostic, because rustc renders such spans correctly. The finding
   is excluded from SARIF and counted.
7. **Outwith the repository.** A path escaping the repository root yields
   `Err(OutwithRepositoryRoot)`, with the same consequence as rule 6.
8. **Never a bug channel.** `resolve_subject_location` must not call
   `span_delayed_bug`, `delayed_bug`, `span_bug`, or `bug` on any
   data-dependent path. On the pinned toolchain a flushed delayed bug becomes
   an internal compiler error when the compilation is otherwise clean
   (`rustc_errors/src/lib.rs:1480-1486`), and a warn-only lint never emits a
   real error, so every delayed bug it creates aborts the build. Unresolvable
   input is reported the way rule 9 specifies — never through `tracing`, and
   not through `log` either, for the reason given there — and through the run's
   counters. The control flow to follow is
   `crates/module_max_lines/src/driver.rs:86-93`, which reports and returns
   rather than escalating; its `log::debug!` sink is inert, as rule 9 records.
   **Known limitation**: four existing call sites carry this hazard today —
   `crates/bumpy_road_function/src/driver/mod.rs:224` and `:235`, and
   `segment_builder.rs:164` and `:186` — recorded here as follow-up work.
9. **Observability.** Every drop is counted, naming the subject and the reason.
   The emitted run carries an unresolved-subject count per reason **even when
   it is zero**, so that "clean" is falsifiably different from "resolution
   broken".

   **The counters need a merge contract, or the guarantee does not survive
   compilation-unit fan-out.** `Run` has no counter field today
   (`crates/whitaker_sarif/src/model/run.rs:38-55`), and `merge_runs` copies
   only `results`, `artefacts`, and `invocations`
   (`crates/whitaker_sarif/src/merge.rs:146-171`). The per-unit runs are
   reduced by that merge, so a counter that lives nowhere in `Run` is dropped
   on the floor at exactly the step the rule depends on. Two requirements
   follow, and both are part of this rule rather than follow-up work:

   - `Run` gains a **named properties bag** for Whitaker's own counters — at
     minimum `unresolvedSubjectCounts`, a map from drop reason to count. It is
     a map rather than a struct so a new reason does not change the schema, and
     it is **serialized when empty**, which is what makes "no drops" and "the
     field was never populated" distinguishable in the wire format.
   - `merge_runs` **sums** each reason's count across the input runs, and
     pre-seeds the merged map with every reason it knows about at zero. Summing
     is the only correct reduction for a count, and pre-seeding is what stops a
     reason that occurred in no unit from vanishing from the merged document.

   `VP-8` is the obligation this creates: a direct test that merging two runs
   carrying counts for different reasons yields the sum for each and a zero for
   a third reason neither carried. Without it the rule is untestable, because
   the merge is a separate step from the lint and no lint-level test can reach
   it.

   **Neither `log` nor `tracing` may carry that count**, which reverses the
   rule as first drafted. The drafting error was to reason from the driver's
   `env_logger` call to the lint's reachability, and a probe shows the
   inference is false. Dylint does generate the driver's `main` and call
   `env_logger::init()` in it (`dylint` 6.0.1, `src/driver_builder.rs:35`), but
   that logger belongs to the **driver's** `log` instance, and each lint
   library statically links its own. `dylint_driver` opens each lint library
   with `libloading` under `RTLD_LAZY | RTLD_LOCAL | RTLD_NODELETE`
   (`dylint_driver` 6.3.0, `src/lib.rs:120-131` — the version the probe ran,
   and the one PR 372 and `main` select), and `RTLD_LOCAL` withholds the
   library's symbols from global scope, so the lint's `log` statics can neither
   see the driver's logger nor be interposed by it. The installed binaries
   confirm the linkage: four built lint cdylibs define 83–96 `log` symbols and
   import none, with `MAX_LOG_LEVEL_FILTER` bound `LOCAL`, while the driver's is
   `GLOBAL`. The loading flag is a property of `dylint_driver`, not of the
   `dylint` version in `Cargo.lock`, so the conclusion does not depend on which
   `dylint` release a given layer pins; only the citation is versioned.

   The behavioural probe is the decisive evidence, and it uses the branch
   itself as the control. With
   `[no_std_fs_operations] excluded_crates = ["logprobe"]`, that lint takes its
   `info!` arm (`crates/no_std_fs_operations/src/driver.rs:86-89`): the
   diagnostic that the same file emits under an empty exclusion list
   disappears, so the arm provably ran. Run under `RUST_LOG=debug` in the same
   process, the driver's own `log::debug!` prints and the lint's `info!` prints
   nothing. `log` is therefore **not** a live sink for lint code, and the
   earlier claim that it was is superseded by this record.

   `tracing` is no better, though for a different reason. This workspace builds
   `tracing` with `default-features = false` and only `attributes` and `std`
   (`Cargo.toml:31`), which leaves its `log` bridge off, and no
   `tracing-subscriber` exists anywhere in the tree. `AGENTS.md` forbids a
   library installing a global subscriber, so a lint crate cannot wire one up,
   and `RTLD_LOCAL` would keep any such subscriber local to the lint anyway.

   The count therefore travels through the **run's counters**, which are the
   channel that does cross the library boundary. A per-item record travels
   through the **compiler diagnostic**, not through SARIF: rules 6 and 7
   exclude a finding with no resolved location from the SARIF output, and an
   excluded finding has no properties for a record to be attached to. The rules
   are consistent with each other only because the two channels are disjoint by
   design — the SARIF run carries the count, and the diagnostic carries the
   item. Stating it the other way, as an earlier draft did, would require an
   unresolved finding to appear in SARIF, which is what rules 6 and 7 forbid.

   So on the excluded path the **compiler diagnostic is the only per-item
   channel**, and it is a sufficient one: rustc renders the diagnostic with the
   subject's span, so the user sees which subject failed and why without any
   SARIF round-trip. The SARIF consumer sees the count and can tell that
   resolution broke — that is the emission requirement above, and `VP-8` is
   what keeps it true after the merge; it does not see the individual failures,
   and that asymmetry is deliberate rather than an oversight. This keeps the
   rule's purpose — a clean run must be distinguishable from a broken one —
   while using channels that demonstrably arrive.
10. **`uriBaseId`.** Brain trust results emit `artifactLocation.uri` as the
    repository-relative path with `uriBaseId` absent. SARIF §3.4.4 permits
    this, and GitHub code scanning documents a repository-root-relative path
    as the preferred form. Emitting `%SRCROOT%` would additionally require a
    conforming `originalUriBaseIds` entry whose `uri` ends in a single forward
    slash (§3.14.14), and `Run` has no such field today. **Outstanding**: the
    clone detector also emits `uri_base_id: None`
    (`crates/whitaker_clones_core/src/run0/emit.rs:174`) while the model's
    doctests show `%SRCROOT%` (`model/location.rs:178`); a future item should
    settle that across both producers at once.
11. **`columnKind`.** Every Whitaker run must state
    `columnKind: "utf16CodeUnits"` explicitly. `Run` has no such field
    (`crates/whitaker_sarif/src/model/run.rs:36-54`) and must gain one. The
    default for an absent `columnKind` is contested, so relying on it is
    unsafe regardless of which reading is correct, and SARIF §3.14.27 requires
    a text-artefact producer to state it whenever it reports a non-empty
    result set.

## HIR capture

The contract is **two-phase capture**: cheap scalars during the callbacks, deep
capture at finalization for gated subjects only.

1. **Callbacks.** `brain_type` captures from `check_item` for
   `ItemKind::Impl`, and from `check_item` for `ItemKind::Struct`,
   `ItemKind::Enum`, and `ItemKind::Union`. The latter is what supplies the
   subject's **declaration** span and `HirId`; without it the diagnostic has
   nowhere to point and, per lifecycle rule 1, no node at which the lint level
   is resolved. `brain_trait` captures from `check_item` for `ItemKind::Trait`.
   No capture callback emits.
2. **Phase one records scalars only, and only the scalars an item has.** For a
   method _with a body_ — an inherent or trait-impl method, or a trait default
   method — phase one records the `DefId`, the name, the `BodyId`, the `Span`,
   and the line count. `BodyId` is `Copy` and carries no lifetime, so it can
   live on a pass struct that is not parameterized by the compiler's lifetime.
   For everything else the trait metrics count — required methods, associated
   types, and associated constants — phase one records the name and the `Span`
   and nothing further, because those are the only scalars such an item has. A
   required method is a declaration with no body, so it has no `BodyId`; the
   builder reflects that asymmetry exactly, since `add_required_method`,
   `add_associated_type`, and `add_associated_const` each take a name and
   nothing more, while only `add_default_method` takes a complexity value
   (`common/src/brain_trait_metrics/metrics.rs:168-235`). Recording a `BodyId`
   per _method_ without that qualification would be unsatisfiable for a
   `brain_trait` subject. Phase one must not build `MethodInfo`,
   `MethodProfile`, or any string set.
3. **The gate runs between the phases.** At finalization, the lightweight
   threshold is evaluated on the _complete_ accumulated method count, and only
   then is each surviving subject's bodies re-fetched through the typing
   context and walked deeply. This satisfies both
   `docs/brain-trust-lints-design.md:361-365` ("deep analysis is only performed
   after lightweight thresholds are crossed") and the requirement that the gate
   see a complete method count. **The threshold is a gate only while it is
   sound for every enabled rule.** Where it is not, every subject survives it
   and the deep walk runs for subjects the threshold would have discarded; the
   paragraphs below establish that this is the shipped default, not an edge
   case. In that configuration the deferral saves phase one's retention, not
   the traversal.

   **A method-count gate alone would silently drop complexity-only
   escalation.** The rule sets are not all count-driven.
   `docs/brain-trust-lints-design.md:91-96` escalates a `brain_type` when
   `WMC >= 100`, and WMC is a _sum of per-method cognitive complexity_: a type
   with twelve deeply nested methods can cross it while staying well under any
   method-count threshold. `brain_trait` has the same shape at `:110-114`,
   escalating on `30` methods _regardless of complexity_ but warning on
   complexity as well. A gate keyed on the method count alone therefore admits
   every count-triggered subject and drops every complexity-triggered one, and
   the drop is invisible because the subject never reaches phase two at all.

   The gate must therefore be conservative in the right direction: **it may
   exclude a subject only when no rule in the active configuration could flag
   it.** That is the invariant, and the gate's correctness is judged against it
   rather than against how much work it saves.

   **No cheap phase-one scalar bounds `WMC`.** The tempting prefilter — admit a
   subject when its accumulated line count crosses the brain-method line
   threshold — does not satisfy the invariant, and the shortfall is not
   hypothetical. `WMC` is a _sum_ over methods, so it is reached by breadth as
   readily as by depth: twelve methods of moderate complexity can sum past
   `100` while no single method reaches the `80`-line brain-method threshold
   the tripwire reads. A type like that trips no line trigger, would be
   excluded, and would never be assessed against the escalation rule that fires
   on it. Counting the excluded subjects does not repair this either: a counter
   records that a subject was skipped, not that its `WMC` was below `100`, and
   it emits no finding. A counter makes an exclusion _visible_; it does not
   make it _sound_.

   The sound prefilter is the one phase one cannot compute cheaply. Cognitive
   complexity is produced by `whitaker_common::CognitiveComplexityBuilder`,
   which the HIR walker feeds incrementally as it descends a body
   (`common/src/brain_type_metrics/cognitive_complexity.rs:11-60`). Knowing a
   subject's `WMC` therefore requires walking every one of its bodies — which
   is the deep analysis the gate exists to defer. There is no third route: the
   quantity that decides complexity-only escalation is only available after the
   work the gate was meant to skip.

   **So the gate is configuration-dependent, and that is the decision.** The
   active configuration is inspected for what it can flag, and the gate is
   built from that:

   - A rule that escalates only on signals phase one records — a method _count_,
     a required-method count, a declared override — is safely prefiltered. The
     gate admits a subject when any such trigger fires, which is exactly the
     tripwire the previous draft specified.
   - A rule that escalates on complexity alone — `brain_type`'s `WMC >= 100`,
     `brain_trait`'s default-method complexity sum — cannot be prefiltered from
     the recorded scalars. While such a rule is enabled, the gate **admits every
     subject** and the two-phase split saves nothing on the gate boundary. The
     split still earns its place: phase one still avoids retaining
     `MethodInfo`, `MethodProfile`, and the string sets, which is most of the
     memory the design defers.

   The gate therefore never excludes a subject that any enabled rule could
   flag, because it only excludes on triggers derived from rules that can only
   flag on those same triggers. With the shipped defaults — which include
   `WMC >= 100` — that means the gate admits everything, and an implementer
   should not read that as a missing optimization but as the honest cost of a
   sound design. Restoring a real filter requires either a cheap bound on `WMC`
   that does not exist today, or computing complexity in phase one and
   accepting the loss of the deferral; both are recorded here as the
   alternatives rather than left for an implementer to discover.

   Phase two re-fetches _declarations_, not only bodies, and the two retrievals
   are different. A body is reached from the `BodyId` phase one retained, and a
   body does not carry its own declaration's signature. A bodyless required
   method has no `BodyId` at all, so no amount of body re-fetching can reach
   it. Phase two therefore re-enters each gated subject through the `HirId`
   that capture rule 1 already retains — the trait's or the type's own
   declaration item — and enumerates that item's methods from it:

   - **`brain_trait`.** The subject is one `ItemKind::Trait` item, which owns
     every item the lint measures (rule 2 above), so its own declaration is the
     single entry point. The retained `HirId` resolves to that item, and its
     associated items are enumerated from there, giving each required method's
     declaration together with its `FnDecl`.
   - **`brain_type`.** The subject is a type whose methods are spread across
     arbitrarily many `impl` items ("Capture strategy: single-phase fan-out
     against two-phase capture"), so the retained `HirId` identifies the type,
     and the `impl` items that belong to it supply their own methods. Each
     `impl` item's associated items are enumerated in the same way as the trait
     case.

   Enumeration yields a declaration for every method — bodied or not — so the
   single declaration entry point of rule 4 is reachable for a required method
   by exactly the path that reaches a default method. The bodies retained in
   phase one remain the input for the deep walk, which needs a body; the
   enumeration supplies the declaration the deep walk cannot. Recording the
   declaration `HirId` rather than re-deriving it by name keeps the two phases
   aligned: the gate counted a method because phase one saw its declaration,
   and phase two revisits the same declaration rather than a name lookup that
   could match a different item.

   This is a retrieval requirement, not an emission one. The `HirId`-aware
   emission requirement ("Emission lifecycle: emit during traversal against
   defer to crate-post", rule 1) uses the same retained identifier for a
   different purpose, and the two must not be conflated: a subject whose
   `HirId` resolves for emission can still have a declaration enumeration that
   misses a required method, and that gap is what `VP-9` tests.

   `VP-9` is the obligation this creates: a direct test over a trait that mixes
   required methods, default methods, and associated types and constants, and
   over a type whose methods span more than one `impl`, asserting that the
   phase-two declaration enumeration yields every method the gate counted — a
   required method included — with its signature features, and that no
   associated type or constant is admitted as a method.

   The assertion must reach the built `MethodProfile`, not stop at the
   enumeration. A test that only counted enumerated declarations would still
   pass if phase two never called `MethodProfileBuilder::record_signature_type`
   (`common/src/decomposition_advice/profile.rs:171`), leaving
   `signature_types` empty and the `SignatureType` feature silently absent.
   `VP-9` therefore inspects the `MethodProfile` produced for **both a required
   method and a default method** and asserts that
   `MethodProfile::signature_types`
   (`common/src/decomposition_advice/profile.rs:113`) contains the expected
   parameter and written return types for each. The bodyless method's zero
   complexity contribution is asserted separately, so a profile that exists but
   records complexity is distinguished from one that exists and records none.

   `VP-9` has two non-vacuity controls, and the test must be able to fail on
   either. Removing the declaration enumeration and leaving only the body walk
   must drop every required method from the inventories. Separately, omitting
   the `record_signature_type` calls must make the profile assertions fail
   rather than pass with empty sets — the control that keeps the profile half
   of the obligation from being satisfied by an empty `BTreeSet`.
4. **Phase two fans out from one walk, over declarations as well as bodies.**
   For a gated subject, every method _declaration_ is visited once and
   dispatched to all four sinks — `CognitiveComplexityBuilder`,
   `MethodInfoBuilder`, `MethodProfileBuilder`, and `ForeignReferenceSet`. A
   body walk alone is not sufficient: a required trait method has no body, and
   a body walk never visits its signature, so restricting phase two to bodies
   would omit every required method from both the information and profile
   inventories while the lightweight gate had already counted it. Phase two
   therefore takes each declaration's signature features — name, parameter
   count, `Span`, the presence or absence of a body, and **the parameter and
   return types** — and builds a profile for a bodyless method exactly as it
   does for one with a body, with the complexity contribution of a bodyless
   method fixed at zero rather than absent.

   The types are named explicitly because the parameter count is not a
   substitute for them. `MethodProfile::signature_types` is a
   `BTreeSet<String>` populated only through
   `MethodProfileBuilder::record_signature_type`
   (`common/src/decomposition_advice/profile.rs:171`), and
   `build_feature_vector` turns each entry into a
   `FeatureCategory::SignatureType` feature at weight four
   (`common/src/decomposition_advice/vector.rs:150`; the weight is fixed in
   `docs/brain-trust-lints-design.md:393-397`). A capture rule that recorded
   only the count would leave that set empty, and an empty set is
   indistinguishable from "this method has no interesting types" — the feature
   category would drop out of the similarity graph silently, taking with it the
   strongest type-level signal separating two methods that share a name and
   arity but operate on unrelated domains. HIR supplies both halves directly:
   `FnDecl::inputs` is the parameter type slice and `FnDecl::output` is an
   `FnRetTy` whose `Return` arm carries the written type
   (`rustc_hir/src/hir.rs:4148-4153`, `:4263-4271`). `FnRetTy::DefaultReturn`
   records no type, because none was written — the same asymmetry as the
   bodyless case, and resolved the same way: the profile exists, and the absent
   input contributes nothing rather than being fabricated.

   This resolves the divergence between `lcom4::MethodInfo` and
   `decomposition_advice::MethodProfile` at the driver without changing either
   domain type. The dispatch surface is a single visitor type owning all four
   builders, exposing one method per HIR event rather than one per sink, so
   that a contributor cannot feed three sinks and forget the fourth, and it
   exposes one declaration entry point that both bodyless and bodied methods
   reach.
5. **Nesting balance is structural, not disciplinary.**
   `CognitiveComplexityBuilder::build` panics on an unbalanced nesting stack and
   `pop_nesting` panics on an empty one
   (`docs/brain-trust-lints-design.md:257-259`). Because nesting is entered and
   left across separate visitor callbacks, the pairing is enforced by a scope
   guard whose `Drop` pops, not by matching call sites.
6. **Macro filtering happens once, in the driver.** The driver computes
   `span.from_expansion()` per HIR node and passes the boolean to every builder
   that accepts one. The domain never sees a `Span`. This extends the
   convention recorded for roadmap items 6.1.2 and 6.2.3
   (`docs/brain-trust-lints-design.md:162-169`, `:237-247`). Consequently the
   resolver never receives an expanded subject span in the ordinary path; rule
   6 of the location contract covers the residual case where a subject's own
   declaration is macro-generated.
7. **Subject keying must be total.** The self type is normalized through
   `tcx.type_of(...)`, and both an `AdtDef` and a local `DefId` are required. A
   subject yielding neither is skipped, with the stated consequence that
   blanket implementations, implementations on primitives, references, slices,
   tuples, function pointers, and `dyn Trait`, and implementations on foreign
   types, contribute to no brain type. References are peeled before the test, so
   `impl Trait for &Foo` merges into `Foo`. Multiple instantiations of one
   source `impl` merge into one subject, and a method is counted **once per
   source definition site**: `impl<T> Foo<T> { fn bar }` is one `impl` item and
   contributes once, while `impl Foo<u8> { fn bar }` and
   `impl Foo<String> { fn bar }` are two distinct source methods and both
   contribute. See `Counting a method once` below.
8. **Bound the clustering input.** `suggest_decomposition` builds a similarity
   edge for every method pair
   (`common/src/decomposition_advice/community.rs:40-68`) and runs label
   propagation for up to twice the node count (`community.rs:77`), so it is
   quadratic in edges and cubic in the worst case — and a warned brain type is
   by definition the dense worst case. The existing caps
   (`common/src/decomposition_advice/note.rs:14-15`) bound the _output_, not
   the input. A configurable `max_methods_for_advice` above which clustering is
   skipped and the note omitted, with the omission reported, is therefore
   normative here rather than left for 6.2.4 and 6.3.3 to invent independently.

### Counting a method once

The design document's subject boundary reads "the type definition and all
inherent `impl` blocks; all trait implementation methods for that type in the
crate", followed by "each method contributes to complexity and cohesion metrics"
(`docs/brain-trust-lints-design.md:51-58`). Read against the capture rule
above, this yields one contribution per source definition site, and that is the
rule.

Per-instantiation duplication cannot arise under this contract, because the
capture is HIR-based and rustc's HIR holds one `ImplItem` per source `impl`
block regardless of its generic parameters. Enumerating instantiations would
require a typing-context walk over monomorphized instances, which no shipped
code does — every method-bearing construct in the tree is reached through HIR
callbacks — and which this ADR does not mandate.

That two entries may share a name is expected rather than exceptional, and the
shipped cohesion code already accommodates it. `build_method_index` is
documented as a "method-name-to-indices map, preserving duplicate names"
(`common/src/lcom4/mod.rs:235-242`), and `union_by_method_calls` states the
reason: "when multiple methods share a name (e.g. trait impl methods on the
same type), the caller is unioned with every matching callee" (`:244-248`). A
driver that deduplicated by name would defeat that design, and would silently
discard one body's measured complexity.

`TypeMetricsBuilder::add_method` takes only a name, a cognitive-complexity
value, and a line count, and pushes unconditionally
(`common/src/brain_type_metrics/mod.rs:295-306`). It is therefore not a
deduplicating API and must not be treated as one: the count is exactly the
number of source definitions the driver feeds it.

## Suggestion rendering

1. **Computation.** `suggest_decomposition` is called once per gated subject
   at finalization, on the complete method set. Calling it per callback would
   cluster a partial set and produce advice that changes with visitation order.
2. **Diagnostic path.** The shipped `format_decomposition_note` renders the
   note, and the result is attached as a `note`. That renderer is English-only
   today by an explicit earlier decision
   (`docs/brain-trust-lints-design.md:446-449`); moving it behind Fluent
   belongs to roadmap item 6.6.2 and does not change this contract.
3. **SARIF path.** A `DecompositionSuggestion` carries a label, an extraction
   kind, method _names_, and a rationale
   (`common/src/decomposition_advice/suggestion.rs:95-118`) — no spans. SARIF
   `relatedLocations` is therefore not merely unattractive but
   _unrepresentable_: `RelatedLocation.physical_location` is mandatory in this
   model (`crates/whitaker_sarif/src/model/location.rs:121-131`). Suggestions
   reach SARIF as structured property-bag data under the `whitaker` key, with
   the same English note text also present in the result message.
4. **One source, two renderings.** Both derive from the same
   `Vec<DecompositionSuggestion>` on the finding. Neither renderer may
   re-cluster or re-order. The display caps of three suggestions and three
   methods each are _presentation_ limits; where SARIF inherits them it must
   also emit an omitted-count, mirroring the `brainMethodsOmitted` shape the
   6.5.1 execplan already uses for methods, so that a machine consumer can tell
   truncation from absence.
5. **The property bag needs a schema statement.** `WhitakerProperties` has no
   version field, no `#[serde(default)]`, and no `deny_unknown_fields`
   (`crates/whitaker_sarif/src/whitaker_properties.rs:37-52`), so every
   existing field is mandatory on read while unknown fields are tolerated.
   Turning it into an internally tagged enum makes the tag mandatory and would
   reject every artefact the shipped detector has already written under
   `target/whitaker/`, which `merge_runs` re-reads
   (`crates/whitaker_sarif/src/merge.rs:104-145`). This contract therefore
   requires: one versioning convention rather than two, a transitional read
   rule for the absent tag, and a normative statement that consumers ignore
   unknown keys. It also records the `rename_all` trap — an internally tagged
   enum's `rename_all` renames _variants_, not the variants' fields, so each
   payload struct must carry its own.
6. **Outstanding**: adding per-method spans to `DecompositionSuggestion` would
   allow true related locations. That is a domain-type change for a future item.

## Lint-pass lifecycle

| Callback                                            | Responsibility                                                                                                                                                                    |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check_crate`                                       | Clear all accumulated state unconditionally, then load configuration, build the `Localizer`, and resolve the SARIF mode.                                                          |
| `check_item`, `check_impl_item`, `check_trait_item` | Capture scalars only. Never evaluate, never emit, never build a string set.                                                                                                       |
| `check_crate_post`                                  | Finalize once; gate; deep-capture surviving subjects; evaluate; build findings; emit through an `HirId`-aware path in a deterministic order; hand the run to the artefact writer. |

_Table 2: Responsibilities of each lint-pass callback._

1. **Emission must be `HirId`-aware.** `LateContext::opt_span_lint` resolves
   the level at `self.last_node_with_lint_attrs`
   (`rustc_lint/src/context.rs:600-615`), which at crate-post time is the crate
   root — so the ordinary `cx.emit_span_lint` path resolves the level at the
   wrong node. Deferred emission must therefore capture the subject's `HirId`
   and emit through `TyCtxt::emit_node_span_lint`
   (`rustc_middle/src/ty/context.rs:2461-2470`), which resolves the level at
   the supplied node. The resolution sites are that node and the modules
   enclosing it — for `brain_type`, the type's own declaration, which is the
   item capture rule 1 takes the `HirId` from, and any module around it. An
   `impl` block is not a site: the captured `HirId` belongs to the declaration,
   and the ancestor chain it resolves along does not pass through the `impl`.
   The lint crates gain `rustc_middle` under `dylint-driver` for this;
   `crates/clippy_utils` is a local stub carrying only `macros::is_panic`
   (`crates/clippy_utils/src/lib.rs:1-12`) and provides no alternative.

   **Scope: `#[allow]` and `#[expect]` on the subject are out of scope.** This
   ADR does not make an attribute the supported suppression mechanism. Emitting
   through the `HirId`-aware path is still mandatory, because emitting at the
   wrong node would make the lint's behaviour depend on an accident of the
   callback rather than on the subject it names, and would produce a diagnostic
   whose level cannot be reasoned about at all. But a user suppresses a brain
   trust finding through `dylint.toml`, following the `no_std_fs_operations`
   precedent: `excluded_crates` exempts a whole crate and `excluded_paths`
   exempts an individual module and everything nested beneath it
   (`crates/no_std_fs_operations/src/config.rs:26-32`). A dedicated Whitaker
   expectation macro is planned separately (roadmap items 1.3.1 to 1.3.3, ADR
   002) and this ADR neither specifies nor depends on it. The prose above about
   resolution sites therefore describes how the compiler resolves a level, not
   a user-facing contract this ADR is undertaking to provide.
2. **Finalize once, by construction.** The accumulator is consumed by
   finalization and yields a distinct finalized type, so reading unfinalized
   state is unrepresentable rather than merely discouraged. The nearest
   precedent, `CallSiteCollector::finalize`
   (`crates/rstest_helper_should_be_fixture/src/collector.rs:171-181`), is
   idempotent by accident — it is a sort — and its `iter()` is explicitly
   callable beforehand (`:186-192`). This contract asks for a stronger
   guarantee and says so rather than claiming to mirror the precedent.
3. **Deterministic order.** Findings are emitted ordered by _(definition path,
   subject name, file identifier, start line, start column)_. Definition path
   leads because it is globally unique and always available, whereas the file
   identifier is absent for any subject whose location did not resolve — and
   those subjects are still diagnosed. A location-led key also collides for two
   `impl` blocks on one line, for macro-generated types sharing an expansion
   span, and for the same subject compiled for the library and test targets.
   Every accumulator is an ordered container, so order never depends on hashing.
4. **Reset unconditionally.** State is cleared as the first statement of
   `check_crate`, _before and independent of_ the configuration path. In the
   closest precedent the reset sits inside the configuration routine
   (`crates/rstest_helper_should_be_fixture/src/driver.rs:187`), so a future
   refactor that caches the parsed configuration would silently drop it.
5. **The artefact handoff must be named.** `check_crate_post` returns `()` and
   rustc drops the pass, so "produce a `Run` and nothing more" is not
   implementable on its own. One artefact is written per _compilation unit_,
   under `target/whitaker/` following the existing layout convention
   (`crates/whitaker_sarif/src/paths.rs:10-39`), with a name derived from the
   package, crate, target kind, **compilation mode, target triple, lint
   identity, and effective `cfg` configuration**. Each discriminating component
   is named below because each is essential rather than decorative, and for the
   same class of reason: the name has to be unique across every process that
   writes into the directory, and `cargo dylint` runs one rustc process per
   crate and per target, _concurrently_. The first two — package and crate —
   are inherited from the layout convention and are not argued separately; they
   identify which subject was compiled, and the components after them identify
   _which compilation_ of it.

   - _Compilation mode._ Cargo builds one library target twice under
     `cargo test` — once ordinarily and once as a test harness — and both
     share the package, crate, and target kind, so a name built from those
     three alone would let the two concurrent processes rename one artefact
     over the other and lose one side's findings. This is observable, not
     theoretical: a `cargo test --no-run` of this workspace reports two
     `whitaker_common` library artefacts differing only in the `test` flag of
     their profile. rustc tracks exactly that bit in `Options::test`
     (`rustc_session/src/options.rs:328`), set from the `--test` flag
     (`rustc_session/src/config.rs:1805`, `:2651`) and reachable from a lint as
     `cx.sess().opts.test` (`rustc_lint/src/context.rs:596`), so the mode that
     discriminates the two artefacts is available at the point the name is
     built.
   - _Target triple._ A package built once for the host and once for another
     target — a cross-compiled check, a `--target` matrix, a CI job that also
     builds for a supported foreign platform — agrees on the package, crate,
     target kind, and compilation mode for every field listed above, yet
     produces genuinely different findings, because `cfg` gates select
     different code and so different call chains and method sets. Two such
     compilations sharing a name would let one replace the other's findings,
     and the loss would be one-sided: whichever process finished second would
     survive, with nothing in the directory recording that a second build ever
     ran over the same subject. rustc exposes the triple as
     `cx.sess().opts.target_triple`, so it is available where the name is
     built, alongside the mode. Nothing in the package, crate, target kind,
     mode, lint identity, or `cfg` configuration distinguishes a host build
     from a cross build of the same unit.
   - _Lint identity._ The two brain trust lints are **separate Dylint crates**
     — the roadmap places them at `crates/brain_type/` and
     `crates/brain_trait/` (`docs/roadmap.md:416`, `:433`), and every existing
     Whitaker lint follows the one-crate-per-lint layout. Two crates mean two
     independent `register_lints` calls and two independent `check_crate_post`
     invocations for the same compilation unit, in the same process, writing
     into the same directory. A name without the lint identity would therefore
     be identical for both passes, and whichever renamed second would replace
     the first's findings — silently, because both writes are atomic and
     neither fails. The deferral decision earlier in this ADR gives the lints
     one _contract_; it does not give them one _process_, and the artefact name
     is built by the process.
   - _Effective `cfg` configuration._ Package, crate, target kind, compilation
     mode, and target triple can all agree while two compilations still select
     different code, because `--cfg` and Cargo's feature flags are propagated
     to rustc as `cfg` items rather than as a distinct target. `cargo check
     --all-features` and a default-feature build of one package for one target
     under one profile therefore produce genuinely different findings — feature
     gates admit different items, which admit different methods, call chains,
     and external domains — yet agree on every component listed above. Two such
     compilations sharing a name would let one replace the other's findings,
     and the loss would be one-sided for the same reason the target-triple case
     is: whichever process renamed second survives, and nothing records that a
     second compilation ran. rustc exposes the resolved set as
     `cx.sess().config`, a `Cfg` — an indexed set of `(Symbol, Option<Symbol>)`
     pairs (`rustc_session/src/session.rs:97`;
     `rustc_session/src/config/cfg.rs:41`) — which already contains the
     `feature="…"` entries that Cargo adds for enabled features, so the name
     can record the configuration actually in effect rather than the flags that
     were passed. It must be read from `sess.config`, not reconstructed from
     `sess.opts`: `Options` carries `target_triple` and `test`
     (`rustc_session/src/options.rs:323`, `:334`) but no `cfg` field, whereas
     `sess.config` is the built set produced by `build_configuration` and
     `add_configuration` (`rustc_interface/src/interface.rs:456-458`). The set
     must be ordered before it reaches the name, so the digest is stable across
     runs; `Cfg` is insertion-ordered, which is not a guarantee about
     `--cfg` argv order across build systems, so the name sorts it.

   **The directory accumulates, so the merge must select rather than sweep.**
   Because the name includes every discriminating component above, one
   directory holds one artefact per _configuration_ of one subject, and a
   directory that has seen more than one build holds several. A merge that read
   every file would combine findings from configurations that never coexisted:
   an `--all-features` run's findings would reappear beside a default-feature
   run's, and the merged document would report code paths the current build
   never compiled. Selection is therefore by **name, not by content** — the
   merge is given the expected configuration of each compilation unit and
   includes exactly the artefacts whose names carry _that unit's_ configuration
   components, so a stale configuration is excluded by construction rather than
   by a timestamp or a freshness heuristic.

   **The expected configuration is per compilation unit, not per merge.** One
   `cargo` invocation builds several units with different configurations — the
   library and its integration tests, a `--all-targets` run, a cross-target
   check — and each writes artefacts under its own name. A merge given a single
   configuration for the whole directory would therefore exclude artefacts that
   the current build legitimately produced, silently dropping findings from
   every unit but one. The merge's input is a map from compilation unit to the
   configuration expected for it, and each unit's artefacts are included when
   their names carry _that_ unit's configuration. Name-based selection is
   unchanged; only its scope is, from "the merge has one configuration" to
   "each unit has one configuration". The scope difference is observable only
   across units: one unit's cases are satisfied by the map and by the scalar
   alike, so the obligation's test carries a second unit whose expected
   configuration differs from the first's and requires both units' findings to
   survive under their own configurations. That second unit, not any property
   within one unit, is what discriminates a map from a scalar; `VP-10` owns it.

   The consequence for readers is that the directory is **not** a merge input
   on its own. It is a store keyed by configuration, and the per-unit expected
   configurations are an explicit input alongside it, supplied by whatever
   invoked the merge. Byte-stability follows from the same key: because the
   `cfg` set is sorted before it reaches the name, two runs that resolve the
   same configuration to different `--cfg` orderings produce the same file
   name, and the later write replaces the earlier one rather than adding a
   second artefact beside it.

   Isolation is the alternative and is rejected. Giving each configuration its
   own subdirectory would also prevent cross-configuration mixing, but it moves
   the configuration into the path, which the layout convention does not do,
   and it leaves the reader responsible for enumerating configurations — the
   same selection problem with an extra level of indirection. Keying the
   filename keeps one directory, one naming rule, and one selection step.

   The file is written to a unique temporary file in the same directory and
   then renamed, never appended: an unsynchronized append interleaves and
   corrupts the file, which is what the only in-tree precedent does today
   (`crates/rstest_helper_should_be_fixture/src/driver.rs:325-328`). A separate
   merge step reduces the per-unit, per-lint runs through the shipped
   `merge_runs` and `deduplicate_results`, and that step — not the lint — owns
   the final artefact. `VP-10` is the obligation this selection rule creates.
6. **Per-target duplication.** The same source file is compiled for the
   library target and the test target, and the test target sees `#[cfg(test)]`
   methods, so one subject at one location yields different metrics under an
   otherwise identical key. The merge step either states which target's result
   wins or keys the subject by target as well. Rule 5's name selection already
   excludes a target whose configuration the merge did not intend; what remains
   open is the choice _between_ the library and test configurations when both
   are intended, which stays under `Outstanding decisions`.
7. **Incremental builds.** Cargo skips rustc for unchanged crates, so a brain
   trust artefact for an unchanged crate is stale-but-valid. That is stated
   explicitly so that a continuous-integration recipe can choose between
   accepting it and forcing a rebuild.

   **Stale acceptance does not extend to an exclusion change.** The staleness
   clause holds only while the thing that produced the artefact is unchanged,
   and the artefact name encodes the configuration and the subject but **not**
   the `dylint.toml` exclusions. Those exclusions decide which findings were
   written at all: an artefact produced before an exclusion was added still
   carries the findings it now suppresses, and one produced after a new subject
   was excluded from a lint never mentions it. A recipe that accepts a stale
   artefact across an exclusion edit therefore republishes findings the current
   configuration excludes, and `dylint.toml` is by design the file a
   suppression change touches. Any recipe that accepts stale artefacts must
   force a rebuild whenever the exclusion set changes — the safe rule is to
   treat `dylint.toml` as part of the artefact's identity for staleness
   purposes, because nothing in the name lets a reader recover it.
8. **Ordered fingerprints.** `SarifResult::partial_fingerprints` must be an
   ordered map. It is a `HashMap` today
   (`crates/whitaker_sarif/src/model/result.rs:107-108`), serialized in
   randomized order, which defeats the byte-stability that the merge and
   comparison workflow depends on. This **confirms** the 6.5.1 execplan, which
   already changes the field to a `BTreeMap` with no compatibility shim
   (`6-5-1-...md:302-312`); it is not a supersession.
9. **Zero cost when disabled.** With SARIF disabled, no finding is converted
   and no artefact is written. The _analysis_ cost is bounded by the gate in
   the capture contract, not by the SARIF mode; the two are separate budgets.
10. **Rule identifiers.** The brain trust lints allocate `WHK004` for
    `brain_type` and `WHK005` for `brain_trait`, continuing the sequence
    `WHK001` to `WHK003` that the clone detector already holds
    (`crates/whitaker_sarif/src/rules.rs:13-19`). Identifiers are never
    reused and never renumbered, because downstream configuration, baselines,
    and code-scanning filters key on them. Rule metadata — `shortDescription`,
    `fullDescription`, and `helpUri` — is English-only static data.
11. **Configuration selection is tested, not merely asserted.** `VP-10` is the
    obligation lifecycle rule 5 creates. A directly seeded `target/whitaker/`
    directory holds two artefacts for one subject whose names differ only in
    their effective `cfg` component, and the merge is asked to reduce one
    unit's intended configuration. The test asserts three things the rule promises:
    the merged document contains the intended configuration's findings and
    none of the other's; two artefacts whose names encode the same `cfg` set
    in different orders select together, because the name sorts the set; and
    an artefact from a configuration the merge did not request is excluded
    even though it is present, newer, and readable. The last is the
    non-vacuity control: a merge that swept the directory wholesale would
    satisfy the first two only by accident and fails this one outright.

    **A second unit carries the per-unit scope.** Those three assertions are
    all satisfied by a merge that holds one expected configuration for the
    whole directory, which is the reading this rule rejects: one `cargo`
    invocation builds several compilation units at different configurations, so
    a single global expectation either drops every unit's artefacts but one or
    needs a heuristic to choose which unit it meant. `VP-10` therefore also
    seeds a **second subject in a second unit whose expected configuration
    differs from the first's**, and asserts that both units' findings survive
    under their own configurations. The second unit carries **its own stale
    artefact** as well, written under a configuration that unit does not
    expect, and `VP-10` asserts that it is absent from the merged document. The
    exclusion must therefore hold per unit rather than once for the directory:
    a merge that applied one unit's configuration globally would either drop
    the other unit's current findings or admit that unit's stale ones, and
    either failure is observable in this case alone. That is the non-vacuity
    control for the map: the single-unit cases pass whether the input is a map
    or a scalar, so only the second unit discriminates between them.

## Language boundary

1. **Findings hold values, not prose.** A finding carries the subject kind and
   name, the disposition, the measured metrics, the resolved location or the
   reason it is absent, and the decomposition suggestions. It carries no
   rendered message. This is what lets a localized diagnostic and an English
   SARIF result stay semantically identical without either being a translation
   of the other.
2. **SARIF is English-only, and the mapping crate does not declare the
   localization stack.** The SARIF mapping lives in
   `crates/whitaker_brain_trust_sarif`, which does not depend on
   `fluent-templates` or `unic-langid`. That is a claim about the crate's
   _direct manifest edges_, and the narrower claim is the accurate one: the
   crate does depend on `whitaker-common`, because the `FindingLocation` that
   crosses the seam carries a `RepoRelativePath` and a `SourceSpan`. It does
   not depend on a compiler crate, because `SubjectLocation` — which adds the
   `HirId` that deferred emission resolves the lint level at — stays in the root
   `whitaker` crate and is destructured before the adapter is called.
   `whitaker-common` re-exports `get_localizer_for_lint` and `Localizer`, and
   `Localizer` exposes `message`, `message_with_args`, `attribute`, and
   `attribute_with_args` (`common/src/lib.rs:89-105`,
   `common/src/i18n/loader.rs:101-136`). A future author holding that edge
   could therefore resolve a Fluent message, and would need no manifest edit to
   do it: the re-export is already reachable from the crate the mapping depends
   on. The rule is not a reachability proof, and `EP-M2`'s fitness guard checks
   dependency names rather than claiming one. The rule binds by construction
   instead: a finding holds values, not prose (rule 1), and the mapping renders
   those values through English static metadata.

   What the dependency-name rule buys is an _informative_ manifest, which is
   the property Option B and the 6.5.1 placement both surrender.
   `whitaker-common`'s manifest declares `fluent-templates` and `unic-langid`
   outright (`common/Cargo.toml:17`), and must, for its own localization work;
   a mapping nested at `common/src/brain_trust_sarif/` would sit in a crate
   whose manifest says nothing about the mapping's own dependencies, and whose
   Fluent edges cannot be removed to make it say something.
   `whitaker_brain_trust_sarif` is the one crate that can reach
   `whitaker-common` _and_ still be checked for the absence of a localization
   edge, so the absence is a deliberate, reviewable constraint rather than an
   accident of cohabitation.

   The `i18n` module itself cannot be gated, which is why the rule is stated on
   the dependency names rather than on the crate: `common/src/lib.rs:14` is a
   bare `pub mod i18n;` with no feature gate, so no manifest edge can make it
   unreachable for any dependent. **This supersedes the 6.5.1 execplan's
   mapping-module placement** — the same decision recorded under
   `Decision outcome`, stated here from the language-boundary side.
3. **Diagnostics are localized.** Compiler diagnostics resolve primary, note,
   and help text through `safe_resolve_message_set`, which falls back to a
   lint-supplied English `DiagnosticMessageSet` when a Fluent key is missing
   (`common/src/i18n/helpers.rs:180-206`). Fluent entries arrive in roadmap
   item 6.6.2; until then the English fallbacks are the only path, which is a
   temporary state rather than a separate design.
4. **Rule metadata is English-only static data**, as stated in the lifecycle
   contract. The namespace convention governing future allocations is that
   identifiers are allocated sequentially and never reused; roadmap item 3.6.1
   remains free to assign its own selector codes.
5. **Measured values are not translated.** Numbers, type names, method names,
   and extraction kinds appear verbatim in both renderings. Only the connecting
   prose differs.
6. **Consequence to accept.** A localized diagnostic and its SARIF counterpart
   will not be string-equal, and no test should assert that they are. The
   invariant worth asserting, and which roadmap item 6.6.3's user-interface
   tests should assert, is that both carry the same measured values.

## Goals and non-goals

- Goals:
  - Give all six consuming roadmap items one contract, so that none of them
    re-decides the seam.
  - Keep both leaf crates fit for their purpose: one publishable, one pure.
  - Make each rule decidable by inspecting a manifest, a type, or a callback.
  - Preserve byte-stable output.
- Non-goals:
  - Ratifying the existing clone detector's `endColumn`, which is off by one
    against SARIF §3.30.8 and must not be copied.
  - Moving `format_decomposition_note` behind Fluent, which belongs to roadmap
    item 6.6.2.
  - Adding per-method spans to `DecompositionSuggestion` to enable true SARIF
    related locations.
  - Settling whether `uriBaseId` should be emitted, which spans both producers.
  - **Deciding how a user suppresses a brain trust finding.** `#[allow]` and
    `#[expect]` annotations on the subject are explicitly out of scope. The
    supported mechanism is `dylint.toml` configuration, following the
    `no_std_fs_operations` precedent: `excluded_crates` exempts a whole crate
    and `excluded_paths` exempts an individual module and everything nested
    beneath it (`crates/no_std_fs_operations/src/config.rs:26-32`). Because
    `excluded_paths` entries are module paths rather than filenames, the
    granularity it reaches is the module — which for a file-backed module
    amounts to a per-file exclusion. A dedicated Whitaker expectation macro is
    planned separately and is not this ADR's to specify; see
    `Known risks and limitations`.

## Known risks and limitations

- **This ADR supersedes the 6.5.1 execplan in four places.** Each is a
  deliberate divergence, not an oversight, and the 6.5.1 plan states that where
  the two disagree "the ADR wins" (`6-5-1-...md:1395-1398`):
  1. _The crate edge and the mapping module's placement._ The 6.5.1 plan
     places the mapping at `common/src/brain_trust_sarif/`; this ADR places it
     in `crates/whitaker_brain_trust_sarif`. The rationale is publishability
     and the enforceability of the English-only rule — see `Decision outcome`
     and `Language boundary`.
  2. _`FileUri`'s home crate._ The 6.5.1 plan places it in
     `whitaker_sarif::model::location`; this ADR places the equivalent
     `RepoRelativePath` in `whitaker-common`, because its invariant is a
     repository-path invariant rather than a SARIF one, and `whitaker-common`
     already depends on `camino` (`common/Cargo.toml:16`).
  3. _`span_to_region`'s home crate._ The 6.5.1 plan moves `region_for_range`
     into `whitaker_sarif` and adds `span_to_region` beside it; this ADR
     relocates both into `whitaker_brain_trust_sarif`, because
     `span_to_region` is the only function in that shape which would force
     `whitaker_sarif` to know about `whitaker-common`.
  4. _`columnKind`._ The 6.5.1 plan treats the clone detector's convention as
     already matching SARIF's default and relies on that; this ADR makes the
     field normative. The reliance is not merely unstated but currently wrong:
     the incumbent's `endColumn` is off by one against §3.30.8.
- **Four existing call sites use a delayed-bug channel on a data-dependent
  path** and will abort a build if reached:
  `crates/bumpy_road_function/src/driver/mod.rs:224` and `:235`, and
  `segment_builder.rs:164` and `:186`. Recorded as follow-up work; this ADR
  does not fix them.
- **The mapping crate does not exist yet**, so the architecture-fitness guard
  in roadmap item 6.1.3's execplan (`EP-M2`) carries a dormant half: a test
  that scans the mapping crate's real manifest _when one exists_ and returns
  early otherwise, alongside fixture cases that verify the rule in the
  meantime. The dormant test activates on its own when the crate lands, so the
  rule stops resting on fixtures alone without anyone having to remember to
  wire it up.
- **`SourceLocation` does not enforce its own convention.**
  `SourceLocation::new` is an infallible `const fn`; the single enforcement
  point is `span_to_region`. A consumer constructing a `SourceLocation`
  directly can still pass a zero column.
- **`whitaker_sarif`'s `partial_fingerprints` is a `HashMap` today**, so
  byte-stability depends on there being at most one key until the field is
  changed.
- **`WhitakerProperties` has no version field**, so a future tag cannot be
  made mandatory in one step without rejecting artefacts already written under
  `target/whitaker/`.
- **`crates/clippy_utils` is a local stub, not upstream Clippy**
  (`crates/clippy_utils/src/lib.rs:1-12`), so no rule may reach for a
  diagnostic helper such as `span_lint_hir`. The `rustc_middle` route is the
  only one available.
- **`#[allow]` and `#[expect]` are out of scope as a suppression mechanism.**
  The supported mechanism is `dylint.toml` configuration, per the
  `no_std_fs_operations` precedent: `excluded_crates` for a whole crate and
  `excluded_paths` for one module and its descendants
  (`crates/no_std_fs_operations/src/config.rs:26-32`). Two consequences are
  worth stating. First, the granularity is the module, not the item: a user who
  wants one type exempted exempts its whole module. Since `excluded_paths`
  entries are module paths rather than filenames, a file-backed module gets
  per-file granularity by construction, but a module declared inline in its
  parent file does not. Second, lifecycle rule 1's `HirId`-aware emission is
  still mandatory even though attributes are not the supported route — it keeps
  the diagnostic raised at the node it names rather than at the crate root. A
  dedicated Whitaker expectation macro is planned separately (roadmap items
  1.3.1 to 1.3.3, ADR 002). Its eventual shape is not decided here; the
  `HirId`-aware emission path is the part of this lifecycle that a
  level-attribute mechanism would depend on, and that path is fixed.
- **Per-target duplication is stated but the resolution is deferred** to the
  merge step, which does not exist yet. Configuration selection is _not_
  deferred: lifecycle rule 5 fixes it, because a merge that read the directory
  wholesale would mix configurations and that is a defect rather than an open
  choice.
- **Incremental builds produce stale-but-valid artefacts** for unchanged
  crates. This is accepted rather than fixed, **but only while `dylint.toml`'s
  exclusion set is unchanged**: the artefact name does not encode it, so an
  exclusion edit makes every artefact for the affected lints stale-and-invalid
  and a recipe that accepts stale artefacts must rebuild.

## Outstanding decisions

These are recorded rather than deferred silently. Each is a decision this ADR
leaves to the item that owns it, or one that must be settled before the named
milestone closes.

- **Which target's result wins at merge time** when one subject is compiled
  for both the library and the test target (lifecycle rule 6).
- **Whether `uriBaseId` should be emitted**, which affects the clone detector
  as well as the brain trust producer (location rule 10).
- **Whether `SourceLocation` should gain an enforcement path**, or whether
  `span_to_region` remains the sole gate (location rule 5).
- **Whether the four delayed-bug call sites should be repaired** in this
  series or tracked separately (location rule 8).
- **Whether per-method spans should be added to `DecompositionSuggestion`**, to
  enable true SARIF related locations rather than property-bag data (suggestion
  rule 6).
- **What the planned Whitaker expectation macro offers**, and whether the brain
  trust lints adopt it once it exists (roadmap items 1.3.1 to 1.3.3, ADR 002).
  Out of scope here: this ADR fixes the `dylint.toml` route and the
  `HirId`-aware emission path, and neither forecloses the macro.

## Amendments

### 2026-11-24: `brain_type` implementation (roadmap 6.2.4)

The accepted text above is preserved. These amendments record where
implementing 6.2.4 established that a rule's stated mechanism was wrong or
incomplete. Each is a mechanism change; the rule's intent is unchanged.

- **Capture rule 6's predicate is superseded by ADR 0013.** The rule says the
  driver passes `span.from_expansion()` to the builders. ADR 0013, accepted
  later, forbids that in any lint, and RFC 0010 §9 already planned the switch:
  `from_expansion()` is true for compiler desugarings, so using it would drop
  every authored `for` loop, `while` loop and `?`. The builder parameters still
  read `is_from_expansion`, but `brain_type` — which has never shipped — passes
  `whitaker_lint_core::is_generated(span)` from the start. Roadmap item 16.4.1
  retains the parameter rename.
- **Capture rule 5's guard borrows the visitor, not the builder.** The rule
  describes nesting as "entered and left across separate visitor callbacks",
  which matches `check_expr`/`check_expr_post`. With `rustc_hir::intravisit`,
  push, walk and pop happen in one stack frame, and `walk_expr` needs the whole
  visitor mutably, so a guard that borrows only the builder does not compile
  (`E0499`). `NestingScope` therefore borrows the visitor through the
  `HasSinks` trait, and the borrow checker — not the walk — is what forces
  last-in, first-out release.
- **Capture rule 3's retrieval clause is satisfied per method.** The rule asks
  phase two to reach exactly the declarations phase one counted. `brain_type`
  records each method's `LocalDefId` alongside its index in phase one and hands
  the port one method at a time, so the policy — not the adapter — decides what
  is captured, and the port is infallible so the method count cannot diverge.
- **The resolver home recorded in §Location resolution is stale.** The ADR
  places `resolve_subject_location` in the root `whitaker` crate under
  `src/location/`. Compiler-facing shared helpers live in `whitaker_lint_core`
  (ADR 0012) and the root `src/` holds the command-line interface, so roadmap
  item 6.5.1 owns re-siting it. 6.2.4 does not implement the resolver.
- **No `lcom4_deny` disjunct in the phase-one gate.** Decision 3 of the 6.2.4
  ExecPlan establishes that low cohesion escalates a reportable subject rather
  than creating one, so the gate's proved specification has no `lcom4_deny`
  term. The rule's soundness contract is unchanged; its statement narrows.

### 2027-01-02: `brain_trait` implementation (roadmap 6.3.3)

The accepted text above is preserved. These amendments record where
implementing 6.3.3 established that a rule's stated mechanism or example was
incomplete for `brain_trait`. Each is a clarification; the rules' intents are
unchanged.

- **Capture rule 3's complexity-only warning clause does not apply to the
  shipped `brain_trait` rules.** The rule cites `brain_trait` as warning on
  complexity "as well" and therefore needing to admit every subject. The shipped
  `evaluate_brain_trait` warns only when the method count reaches
  `methods_warn` **and** the default-method CC sum reaches `default_cc_warn`
  simultaneously, and denies only when the method count reaches `methods_deny`.
  Under that conjunction a subject with `m < methods_warn` and
  `m < methods_deny` evaluates to `Pass` for every complexity sum, so the
  phase-one gate may skip on the method count alone (the count filter). The
  gate is proved sound for this rule set in `verus/brain_trait_gate/mod.rs`.
  The rule's conservative clause still binds: if a future rule fires on
  default-method complexity alone, the gate must admit every subject until the
  proof is revised.
- **Capture rule 3's retrieval clause is satisfied per method.** Like
  `brain_type`, `brain_trait` retains the trait declaration's `HirId` and
  `LocalDefId` in phase one, re-enters the declaration in phase two, enumerates
  every trait item once, and hands the policy port one method at a time.
  Required methods have no body and still receive profiles with a fixed zero
  complexity contribution; generated items are excluded before capture and
  through the builder's provenance argument.
- **Capture rule 2 records the provided-method line count but no rule reads
  it.** `brain_trait` records a provided method's line count in phase one to
  match the rule's scalar inventory; trait evaluation has no line threshold, so
  the line count is recorded and not consumed. No `BodyId` is recorded for a
  required method because none exists.
- **The shipped primary and note omit numeric values the driver must
  surface.** `format_primary_message` omits the default-method CC sum when it
  is zero and never names the total item count; `format_note` omits the burden
  when there are no required methods and gives no counts. The `brain_trait`
  driver keeps the shipped formatters and adds a numeric summary note naming
  total items, the implementor burden including zero, and `CC=0` when the
  primary omitted it, so an all-default or all-required interface still names
  its full measurement. This is a mechanism completion for `BTD-REQ-03`.
