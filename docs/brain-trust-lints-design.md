# Brain trust lints design for `brain_type` and `brain_trait`

## Purpose and scope

This design introduces two Whitaker lints that detect brain-like constructs in
Rust code:

- `brain_type` flags nominal types that have grown into overly complex,
  low-cohesion "brain" types.
- `brain_trait` flags traits that are too large or too behaviour-heavy to serve
  as a single, coherent interface.

The lints share a cohesion analysis implementation and provide decomposition
advice directly in diagnostic output. They are configurable and can emit
Structured Analysis Results Interchange Format (SARIF) output for tooling
integration.

Non-goals:

- Semantic clone or architectural analysis beyond local type and trait scopes.
- Whole-program data flow or code property graph analysis.
- Cross-crate or cross-language analysis.

## Background: the brain class smell in object-oriented code and Rust

Object-oriented literature (notably Lanza and Marinescu) describes a "brain
class" as a large, complex class that centralizes too much intelligence. Common
signals include:[^brain-class]

- Many methods and high overall complexity (Weighted Methods per Class (WMC)).
- At least one "brain method" that dominates the class's behaviour.
- Low cohesion (for example, high Lack of Cohesion in Methods (LCOM4) or low
  Tight Class Cohesion (TCC)).
- Significant access to foreign data (Access to Foreign Data (ATFD)).

Tools such as CodeScene combine these metrics to detect brain
classes.[^codescene] A brain class violates separation of concerns and becomes
difficult to maintain as responsibilities accumulate.

Rust does not have classes, but similar patterns emerge:

- Nominal types (structs and enums) with inherent and trait methods can grow
  into large, low-cohesion units.
- Traits can become "god interfaces" by accreting many responsibilities or
  by hosting complex default implementations.

## Lint overview

### `brain_type`

The unit of analysis is a nominal type plus all its methods defined in the
current crate:

- The type definition and all inherent `impl` blocks.
- All trait implementation methods for that type in the crate.

External crate methods are excluded. Each method contributes to complexity and
cohesion metrics.

### `brain_trait`

The unit of analysis is a single trait definition:

- Required methods and associated items form the interface size signal.
- Default method implementations contribute to complexity and cohesion signals.

An umbrella alias such as `brain_trust` was considered, but keeping distinct
lints keeps configuration clear while still allowing shared documentation.

## Metrics and heuristics

All metrics are configurable through `whitaker.toml`, and diagnostics report
measured values to justify findings.

### `brain_type` signals

- **Weighted Methods Count (WMC) using cognitive complexity**: sum the
  Cognitive Complexity (CC) of all methods in the type. We align the default
  brain method threshold with Clippy's CC threshold of 25.[^clippy-cognitive]
- **Brain method presence**: a method with CC >= 25 and at least 80 lines of
  code (LOC) flags a "brain method". Both thresholds are configurable.
- **Lack of cohesion (LCOM4)**: build a method graph and count connected
  components. LCOM4 >= 2 indicates low cohesion.
- **Foreign reach (ATFD analogue)**: count distinct external modules or types
  referenced by the type's methods. A high count indicates a wide domain reach.
- **Rust-specific boosters** (do not trigger alone):
  - Interior mutability fields (`Mutex`, `RwLock`, `RefCell`).
  - Heavy use of `async` methods coordinating input/output (I/O).
  - A very large public API surface (high `pub` method ratio).

### `brain_type` rule set (initial defaults)

- **Warn** when WMC is high (>= 60), at least one brain method is present, and
  LCOM4 >= 2 (or TCC <= 0.33).
- **Escalate** (configurable) when WMC >= 100, multiple brain methods exist, or
  cohesion is extremely low.

These defaults are intended as sensible starting points, not absolutes.

### `brain_trait` signals

Traits do not have fields, so cohesion and complexity focus on the interface
and default implementations:

- **Interface size**: total trait items, with a focus on required methods.
- **Default method complexity**: sum CC for default method bodies.
- **Implementor burden**: number of required methods indicates how much work
  each implementor must do.

### `brain_trait` rule set (initial defaults)

- **Warn** when a trait has at least 20 methods and default method complexity
  is at least 40.
- **Escalate** when a trait has 30 or more methods regardless of complexity.

## Cohesion analysis (LCOM4)

LCOM4 is computed by modelling each method as a node in a graph and adding
edges when methods are related. For `brain_type`, relationships include:

- Shared field access (two methods read or write the same field).
- Direct method calls between methods on the same type.

LCOM4 is the number of connected components in this graph. LCOM4 == 1 indicates
high cohesion, while LCOM4 >= 2 suggests multiple unrelated responsibilities.

We will provide a shared helper in the common crate, for example:

```rust
pub fn cohesion_components(methods: &[MethodInfo]) -> usize { /* ... */ }
```

This will allow reuse in future cohesion-aware lints.

### Implementation decisions (6.1.1)

- **Data representation**: `MethodInfo` carries the method name, a
  `BTreeSet<String>` of accessed field names, and a `BTreeSet<String>` of
  called method names. `BTreeSet` is chosen over `HashSet` for deterministic
  iteration and trivial `Eq`/`Ord` derivation.
- **Graph algorithm**: connected components are counted using an inline
  union-find with path compression and union-by-rank. This is O(n α(n))
  amortized and requires no external dependency.
- **Edge semantics**: two methods are connected when they share at least one
  field name in their `accessed_fields` sets, or when one method's
  `called_methods` set contains the other's name. Calls to methods not present
  in the input slice are silently ignored.
- **Empty input**: an empty method slice returns 0 components, which callers
  may treat as "not applicable" rather than "cohesive".
- **No validation errors**: `cohesion_components` is infallible. All string
  inputs are valid; the function cannot fail on well-typed data.

### Implementation decisions (6.1.2)

- **Extraction as pure builder, not HIR visitor**: the extraction module
  (`common/src/lcom4/extract.rs`) provides a `MethodInfoBuilder` that
  accumulates field accesses and method calls without depending on
  `rustc_private`. Lint drivers walk HIR bodies and feed data into the builder,
  following the same pattern as `complexity_signal` (pure library) and
  `bumpy_road_function` (HIR walker). This keeps the `common` crate free of
  compiler dependencies and fully testable without a compilation context.
- **Macro-span filtering via boolean parameter**: rather than importing
  `rustc_span::Span` and calling `from_expansion()` inside `common`, the
  builder's `record_field_access` and `record_method_call` methods accept an
  `is_from_expansion: bool` parameter. The caller (the HIR walker) passes the
  result of `expr.span.from_expansion()`. Entries where `is_from_expansion` is
  `true` are silently discarded. This mirrors the approach in
  `bumpy_road_function`'s `SegmentBuilder`, where `span.from_expansion()` is
  checked before creating a `LineSegment`.
- **Builder pattern over constructor**: `MethodInfoBuilder` uses a mutable
  builder rather than requiring the caller to pre-compute `BTreeSet` values.
  This is more ergonomic for HIR walkers that discover fields and calls
  incrementally during traversal, and avoids intermediate collection
  allocations in the caller.

### Implementation decisions (6.2.1)

- **Separate `brain_type_metrics` module**: metric collection for brain type
  detection lives in `common/src/brain_type_metrics/` rather than extending the
  `complexity_signal` module. The `complexity_signal` module provides per-line
  signal rasterization and smoothing for the bumpy road lint, whereas brain
  type metrics operate at the per-method aggregate level — a fundamentally
  different abstraction. Keeping them separate maintains single responsibility.
- **`MethodMetrics` stores pre-computed values**: `MethodMetrics` carries
  `cognitive_complexity: usize` and `lines_of_code: usize` as pre-computed
  values rather than computing cognitive complexity (CC) from source. The
  `common` crate has no `rustc_private` dependencies. The actual CC computation
  from HIR happens in the lint driver (6.2.2), which passes the pre-computed
  value into `MethodMetrics`. This follows the same pattern as
  `MethodInfoBuilder` (pure library stores and aggregates; HIR walker produces).
- **`TypeMetricsBuilder` for incremental construction**: follows the
  `MethodInfoBuilder` pattern from 6.1.2. The lint driver discovers methods
  incrementally during HIR traversal and calls `add_method()` for each. Brain
  method thresholds are provided at construction time so the builder identifies
  brain methods during `build()`. LCOM4 and foreign reach are set separately via
  `set_lcom4()` and `set_foreign_reach()`, defaulting to zero if not set.
- **`ForeignReferenceSet` with macro-span filtering**: `ForeignReferenceSet`
  accumulates distinct external module or type references using `BTreeSet` for
  deterministic iteration. Its `record_reference()` method accepts
  `is_from_expansion: bool`, mirroring the pattern in
  `MethodInfoBuilder::record_field_access()`. The HIR walker calls
  `record_reference(&path_string, span.from_expansion())`. Using plain `String`
  paths avoids coupling to `rustc_private` types.

### Implementation decisions (6.2.2)

- **Evaluation in `common`, not in the lint crate**: the threshold evaluation
  function `evaluate_brain_type()` and diagnostic formatting live in
  `common/src/brain_type_metrics/evaluation.rs`. This keeps the evaluation
  logic pure (no `rustc_private` dependency), independently testable, and
  reusable by future lints such as `brain_trait`.
- **`TypeMetrics` stores full brain method metrics**: changed from
  `Vec<String>` (names only) to `Vec<MethodMetrics>` so that diagnostic
  formatting can include per-method CC and LOC values (e.g.,
  `` `parse_all` (CC=31, LOC=140) ``). The `brain_method_names()` accessor is
  preserved with a `Vec<&str>` return type for backward compatibility.
- **`BrainTypeThresholds` uses a builder**: the struct has five threshold
  fields, exceeding the workspace Clippy `too_many_arguments` limit of four. A
  consuming-self builder (`BrainTypeThresholdsBuilder`) provides the
  construction path, following the `TypeMetricsBuilder` pattern from 6.2.1.
- **No serde in `common`**: the threshold struct does not derive `Deserialize`.
  The lint driver crate will deserialize from TOML configuration and convert
  into `BrainTypeThresholds`, following the `bumpy_road_function` Config →
  Settings conversion pattern.
- **Warn is AND-based, deny is OR-based**: the warn rule fires only when WMC,
  brain method presence, and LCOM4 all exceed their respective thresholds
  simultaneously. The deny rule fires when any single deny condition holds.
  Deny supersedes warn. This directly reflects the design document §
  `brain_type` rule set.
- **`BrainTypeDiagnostic` carries all measured values**: the diagnostic struct
  carries type name, disposition, WMC, LCOM4, foreign reach, and full brain
  method metrics. Formatting functions produce primary, note, and help strings
  matching the design document diagnostic format.

### Implementation decisions (6.2.3)

- **"Skip" strategy for macro-expanded nodes**: when `is_from_expansion`
  is `true`, the builder silently discards the increment. This follows the
  established pattern in `ForeignReferenceSet::record_reference()` and
  `MethodInfoBuilder::record_field_access()`, and aligns with Clippy issue
  #14417's guidance that macro invocations should be treated as atomic units
  akin to function calls (CC=0 contribution from expanded internals).
- **`CognitiveComplexityBuilder` in `common`**: the builder lives at
  `common/src/brain_type_metrics/cognitive_complexity.rs` with no
  `rustc_private` dependency. The HIR walker (in the future lint driver) maps
  each HIR expression to the appropriate builder call. *(Amended by 6.2.4.)*
  The boolean the walker passes is `whitaker_lint_core::is_generated(span)`, not
  `span.from_expansion()`. `from_expansion()` is true for compiler
  desugarings, so it would drop every authored `for` loop, `while` loop, and
  `?`; ADR 0013 (accepted later) forbids re-deriving provenance with it, and
  RFC 0010 §9 planned the switch.
- **Internal nesting depth tracking**: the builder maintains a stack
  recording whether each nesting level originates from a macro expansion.
  Effective depth (used for nesting increments) counts only non-expansion
  levels. This prevents macro-generated control flow from inflating the nesting
  penalty of subsequent real code.
- **API by increment category**: the builder exposes
  `record_structural_increment`, `record_nesting_increment`, and
  `record_fundamental_increment` rather than per-expression-type methods. This
  keeps the builder decoupled from Rust HIR node types.
- **Consuming `build()` with balance assertion**: `build()` panics if
  the nesting stack is not empty, catching mismatched `push_nesting` /
  `pop_nesting` calls at the point of use.

### Implementation decisions (6.2.4)

Roadmap item 6.2.4 added the Dylint lint crate at `crates/brain_type/`. These
are the decisions it settled, each recorded with the alternative it rejected.

- **One lint, `Warn`-level, with an escalation note.** `evaluate_brain_type`
  returns `Pass`, `Warn`, or `Deny`, but a Dylint lint has one level, which the
  user controls, and `TyCtxt::emit_node_span_lint` cannot override it per
  finding. A second lint name would double the opt-in and configuration
  surface. A `Deny` finding therefore adds one note naming each escalation
  condition that fired with its configured value, and keeps its disposition as
  a value so roadmap item 6.5.1 can map it to SARIF `error`. A user who wants
  escalation to fail the build sets the lint to `deny` in the normal way.
- **`?` is a branch.** Sonar charges nothing for early exits; the maintainer
  ruled on 15 November 2026 that `?` is a branch, and ADR 0016 applies that to
  `bumpy_road_function`. This lint charges `?` as the early-return `if` it
  abbreviates: one structural increment plus the current nesting increment,
  without raising the nesting level. The charge sits behind
  `whitaker_lint_core::brain_trust::QUESTION_MARK_CHARGE`, so roadmap items
  15.6.1 and 15.6.2 can revisit it in one place.
- **Low cohesion alone does not create a finding.** `LCOM4 >= lcom4_deny`
  alone is common in ordinary code: a handful of small, unrelated helpers on a
  data type. The lint reports a subject when the warn rule holds, or when
  `WMC >= wmc_deny`, or when `brain methods >= brain_method_deny_count`;
  `LCOM4 >= lcom4_deny` only escalates a subject that is already reportable.
  This is applied in the lint's policy layer; `evaluate_brain_type` in the
  published `whitaker-common` is unchanged.
- **`[brain_type]` is read from `dylint.toml`.** Every shipped Whitaker lint
  reads its table through `dylint_linting::config`, and roadmap item 6.6.1 maps
  a `whitaker.toml` section onto this same table rather than inventing a second
  schema.
- **Provenance is `is_generated`, never `from_expansion`.** ADR 0015 capture
  rule 6 says the driver passes `span.from_expansion()` to the builders. ADR
  0013 (accepted later) forbids that in any lint, because `from_expansion()` is
  true for desugarings and would drop every `for` loop and `?`. Because
  `brain_type` has never shipped, it adopted `is_generated` from the start; ADR
  0015 carries a dated amendment.
- **Four helpers are shared, not copied.** `PathExclusions`, the crate-anchored
  def path, `is_cfg_test_attribute`, and `async_fn_body` moved into
  `whitaker_lint_core`, and their former private copies were deleted.
- **The capture core is compiler-free and lives in
  `whitaker_lint_core::brain_trust`.** ADR 0015 capture rule 4 asks for one
  dispatch type owning all four builders. `brain_trait` (roadmap 6.3.3) and the
  Sonar model (15.6.1) are concrete second and third consumers, and item 16.4.1
  requires a brain method's complexity to equal the function-level score, which
  one shared mapping guarantees and two would not. The HIR-to-event classifier
  is `whitaker_lint_core::hir::sonar`, behind `dylint-driver`.
- **The gate is a pure function of configuration and the method count.** See
  the gate theorem below.
- **Line count is measured once, in phase one.** It is the number of physical
  lines from the method's `fn` keyword through its closing brace, computed from
  `SourceMap::lookup_char_pos` on the span's ends. Phase two reuses it, so the
  gate's input and the evaluation's cannot drift.
- **Generated methods are not members of a subject.** Phase one skips an impl
  whose item span is generated, an impl carrying `#[automatically_derived]`,
  and an associated function whose identifier span is generated. Checking the
  identifier rather than the whole item keeps methods re-emitted by attribute
  macros such as `#[async_trait]`, whose identifiers stay authored. Inside an
  authored method, generated nodes are descended into but charge nothing, raise
  no nesting, and record no field access, call, foreign reference, or local
  type.
- **Foreign reach and external domains share one definition.** A reference is
  foreign when a resolved path's `DefId` is not local. Its key is the
  crate-anchored def path of the item for types and traits, and of its parent
  module otherwise. The external domain is the key's first two segments, or its
  single segment when it has one.
- **Signature and local types are lowered to a compiler-free `TypeShape`.**
  The adapter lowers a written `hir::Ty` into `TypeShape` and the pure
  `flatten` records the last segment of every named node.
  `FnRetTy::DefaultReturn` records nothing. Local types use written annotations
  only, so the profile never depends on typeck results.
- **Associated functions without a receiver are not LCOM4 nodes.** They
  contribute to WMC but not to the cohesion graph, which is the usual treatment
  of static methods in LCOM. Any other use of `self` — passing it, matching on
  it, dereferencing it — is recorded as an access to the synthetic field
  `self`, so methods that inspect the whole value cohere with each other.
- **`cfg(test)` methods are excluded.** An impl or associated function carrying
  a `cfg(test)` trace is skipped in phase one, so library and `--test` builds
  measure the same subject.
- **`max_methods_for_advice` bounds clustering.** Advice is computed only for a
  reportable subject, and only while its method count stays at or below the
  configured cap; zero disables advice. Clustering is quadratic in edges and
  runs label propagation for up to `2n` passes, so an unbounded type would
  otherwise dominate a run.
- **The gate is proved, not merely tested.** `verus/brain_type_gate/mod.rs`
  proves soundness (an excluded subject is never reportable) and leastness (no
  sound gate over phase-one scalars excludes more). Leastness holds *within the
  proof's model and its consistency relation*: it is the formal form of ADR
  0015's claim that no phase-one scalar bounds WMC, because per-method
  complexity is unbounded, so a subject with one method can always turn out to
  be reportable. It is a statement about the model's gate, not a guarantee that
  a particular adapter run captures the modelled deep result; that
  correspondence rests on the bridge tests.
- **The work is delivered as one pull request.** The compiler-free helpers,
  policy, proof and capture core ship together with the compiler adapter,
  fixtures, registration and documentation. The split into two stacked pull
  requests was considered and accepted as an evidential exception: the
  compiler-free half cannot be exercised without the adapter that drives it, so
  the two were reviewed together. The roadmap item is not split.

The Sonar mapping the HIR classifier implements:

| HIR construct (authored)                          | Event                                               |
| ------------------------------------------------- | --------------------------------------------------- |
| `ExprKind::If` outside scaffolding (`if let` too) | `StructuralNested` (+1 + depth), branches nest      |
| `else if` branch                                  | `Hybrid` (+1), nests                                |
| `else` branch                                     | `Hybrid` (+1), nests                                |
| `ExprKind::Match`, `MatchSource::Normal`          | `StructuralNested`, arms nest                       |
| `ExprKind::Loop`, `LoopSource::ForLoop`/`While`   | `StructuralNested`, body nests; scaffolding skipped |
| `ExprKind::Loop`, `LoopSource::Loop`, no desugar  | `StructuralNested`, body nests                      |
| `.await` (`DesugaringKind::Await` scaffolding)    | transparent, no charge                              |
| `?` (`MatchSource::TryDesugar`)                   | `QUESTION_MARK_CHARGE`, no nesting                  |
| `let … else`                                      | `StructuralNested`, else block nests                |
| connected `&&` / `\|\|` run, flattened in order   | `Fundamental` (+1, then +1 per operator change)     |
| labelled `break` or `continue`                    | `Fundamental` (+1)                                  |
| authored closure or `async` block                 | `NestingOnly`                                       |
| `async fn` body wrapper (`async_fn_body`)         | transparent                                         |
| generated node (any)                              | no charge, no depth; children visited               |
| recursion, early `return`                         | no charge                                           |

*Table 1: Mapping of HIR constructs to Sonar increments.*

### Implementation decisions (6.3.1)

- **Separate `brain_trait_metrics` module**: trait metric collection lives in
  `common/src/brain_trait_metrics/mod.rs`, separate from `brain_type_metrics`.
  The two lints share conceptual ground, but their signals differ enough to
  keep modules focused and avoid overloading one API.
- **Explicit trait item taxonomy**: interface-size counting uses
  `TraitItemKind` with four variants: `RequiredMethod`, `DefaultMethod`,
  `AssociatedType`, and `AssociatedConst`. This makes counting rules explicit
  and testable.
- **Implementor burden definition**: `implementor_burden` is defined as
  exactly the required-method count. Default methods and associated items do
  not increase burden.
- **Macro filtering for default method CC**: `TraitMetricsBuilder` accepts
  `add_default_method(name, cc, is_from_expansion)`. When `is_from_expansion` is
  `true`, the entry is discarded and contributes to neither item counts nor
  complexity, matching existing macro-filtering semantics in `common`.
- **Single item struct with optional CC**: `TraitItemMetrics` stores
  `default_method_cc: Option<usize>` rather than splitting default and
  non-default items into separate structs. This keeps helper functions simple
  while preserving exact default-method complexity data.

### Implementation decisions (6.3.2)

- **"Methods" threshold counts methods only, not all items**: the "at least 20
  methods" threshold uses `required_method_count() + default_method_count()`
  and explicitly excludes associated types and associated consts. The
  `total_item_count()` accessor includes non-method items and is not used for
  threshold comparison. This aligns with the design document's use of "methods"
  rather than "items".
- **Evaluation in `common`, not in the lint crate**: the threshold evaluation
  function `evaluate_brain_trait()` and diagnostic formatting live in
  `common/src/brain_trait_metrics/evaluation.rs` and
  `common/src/brain_trait_metrics/diagnostic.rs`. This keeps the evaluation
  logic pure (no `rustc_private` dependency), independently testable, and
  reusable, following the pattern established by `brain_type` in 6.2.2.
- **Warn is AND-based, deny is OR-based**: the warn rule fires only when total
  method count >= `methods_warn` AND default method CC sum >= `default_cc_warn`
  simultaneously. The deny rule fires when total method count >=
  `methods_deny`, regardless of complexity. Deny supersedes warn.
- **`BrainTraitDiagnostic` carries all measured values**: the diagnostic struct
  carries trait name, disposition, required method count, default method count,
  default method CC sum, total item count, and implementor burden. Formatting
  functions produce primary, note, and help strings surfacing measured values.
- **`BrainTraitThresholds` uses a builder**: although only 3 fields (under the
  Clippy limit), a builder is used for consistency with `BrainTypeThresholds`
  and future extensibility.

### Implementation decisions (6.3.3)

- **Compiler-free policy mirrors `brain_type`.**
  `crates/brain_trait/src/policy/` holds `config`, `gate`, `order`, `port`,
  `accumulator`, `report`, `advice`, `render` and `finding`. The driver sits
  behind `dylint-driver` in `src/driver/`. The configuration table is
  `[brain_trait]` with `methods_warn` (20), `methods_deny` (30),
  `default_cc_warn` (40), `max_methods_for_advice` (128), `excluded_crates` and
  `excluded_paths`.
- **The gate skips on the method count only, because the warn rule is a
  conjunction.** `reportability` returns `None` unless
  `(m >= methods_warn && c >= default_cc_warn) || m >= methods_deny`; the
  gate's skip condition `m < methods_warn && m < methods_deny` therefore
  excludes no reportable trait. Deny supersedes warn and a denied finding
  carries an escalation note naming `methods_deny`. If a future rule fires on
  default-method complexity alone, the gate must admit every subject until the
  proof is revised. ADR 0015 carries a dated clarification of capture rule 3
  recording this.
- **The gate is proved in `verus/brain_trait_gate/mod.rs`.** The proof uses an
  independent model (no `#[path]` include) and establishes soundness
  (`lemma_skip_is_always_pass`), gated-equals-unconditional
  (`lemma_gated_equals_unconditional`), boundary lemmas for zero thresholds,
  equal thresholds, reversed thresholds, an admitted `Pass` and an admitted
  `Warn`, and a skip witness, plus seeded fault gates (`faulty_gate_drop_deny`,
  `faulty_gate_drop_warn`, `faulty_gate_strict_boundary`,
  `faulty_gate_admit_all`). `make verus-brain-trait` pins the verified count
  and runs in no-cheating mode; `make verus` repeats the pinned invocation.
- **The proof's scope is the gate predicate over the model.** Compiler
  enumeration, provenance, CC events, the shipped evaluator and rendering
  remain executable test obligations. `policy::gate::admits` mirrors the
  proof's executable specification; the `rstest` tables, property tests and
  boundary table in `crates/brain_trait` bridge the two. The representation
  boundary was checked: the shipped `TraitMetricsBuilder::build` counts from
  its item vector and adds CC values without truncation, and every count and
  sum is bounded by the HIR inventory the adapter reads, so no compiler-derived
  input can overflow; the policy never truncates a count to fit.
- **Required methods get profiles with zero complexity.** Phase two enumerates
  every method declaration from the trait's retained `HirId` so a required
  method reaches the profile sink and the deep-capture port; the policy fixes
  its complexity contribution at zero, so only provided methods contribute to
  `default_method_cc_sum`. Generated items are excluded from interface size,
  default complexity and burden; generated default methods pass through
  `TraitMetricsBuilder::add_default_method` with the generated flag so the
  builder owns the shared provenance decision.
- **Exclusions and `cfg(test)` are checked before capture.** Phase one skips
  `ItemKind::Trait` under an excluded crate name or path, a `cfg(test)` trace,
  or a generated declaration, so an excluded trait never reaches the
  accumulator or the capture port.
- **The renderer adds the numbers the shipped formatters omit.** The shipped
  primary omits zero default-method complexity and total items; the shipped
  note omits the burden when it is zero. `policy::render` keeps the shipped
  primary, note and help (through the Fluent loader), and adds a numeric
  summary note naming total items, implementor burden including zero and the
  zero CC when omitted, the decomposition advice or the reason it is absent,
  and the `methods_deny` escalation note for denied findings.
- **Deterministic order and one finalization.** Findings are ordered by
  definition path, trait name, source position and local definition index. The
  accumulator is consumed by finalization and cleared at the start of each
  crate by the adapter.

### Implementation decisions (6.4.1)

- **Shared `decomposition_advice` module in `common`**: decomposition analysis
  lives in `common/src/decomposition_advice/` rather than under
  `brain_type_metrics` or `brain_trait_metrics`. The API is compiler-
  independent and reuses the same pure-library split established by roadmap
  6.2.1 and 6.3.1.
- **Integer-weighted sparse feature vectors**: `MethodProfile` records accessed
  fields, signature types, local types, and external domains as `BTreeSet`
  values. Feature vectors are sparse `BTreeMap<String, u64>` collections with
  category-prefixed keys and integer weights: field = 6, domain = 5, signature
  type = 4, local type = 3, keyword = 2. Integer weights were chosen to avoid
  workspace `float_arithmetic` lint friction while keeping deterministic
  scoring.
- **Cosine threshold by integer cross-multiplication**: the similarity graph
  uses cosine similarity with a threshold of 0.20, represented as `1 / 25`.
  Rather than computing floating-point square roots, the implementation
  compares squared dot products using integer cross-multiplication.
- **Deterministic weighted label propagation**: the clustering step uses a
  deterministic weighted label-propagation pass instead of Louvain or Leiden.
  Nodes are visited in lexical method-name order, neighbouring labels are
  scored by summed edge weight, and ties break lexically. This satisfies the
  community-detection requirement without adding a graph dependency.
- **Keyword extraction and stop-word policy**: method names are split across
  snake_case, camelCase, and punctuation boundaries, lowercased, and filtered
  through a fixed stop-word list: `build`, `create`, `do`, `get`, `handle`,
  `make`, `process`, `render`, `run`, `set`, and `update`. This keeps common
  orchestration verbs from dominating the communities.
- **Suggestion suppression for weak decompositions**: decomposition analysis
  returns no suggestions unless at least two non-singleton communities remain
  after clustering. Singleton noise methods are dropped, so diagnostics can
  later omit advice when no meaningful split exists.
- **Label and extraction-kind rules**: community labels prefer external domain
  features first, then fields, keywords, signature types, and local types.
  Suggested extraction kinds follow fixed rules: trait subjects produce
  `SubTrait`; type subjects with domain-led labels produce `Module`; all other
  type subjects produce `HelperStruct`.

## Implementation approach

### Metric collection

- **Cognitive complexity**: reuse an existing algorithm consistent with
  SonarSource rules, or integrate a suitable library. The `rust-code-analysis`
  crate provides CC metrics but may be heavy for lint
  execution.[^rust-code-analysis]
- **Line counts**: compute LOC from spans using `SourceMap`, similar to
  `module_max_lines`.[^module-max-lines]
- **Macro expansions**: avoid inflating CC with macro-generated HIR. When spans
  originate from macros, skip or cap complexity counts, following Clippy
  guidance.[^clippy-issue]

### Performance considerations

Deep analysis is only performed after lightweight thresholds are crossed (for
example, when a type exceeds a minimum method count). This avoids paying the
full analysis cost for trivial types.

That saving depends on the threshold being sound for every enabled rule. When a
rule can escalate on a signal the lightweight pass does not record, no cheap
threshold can exclude a subject that rule could flag, because the excluded
subject is never reached by the rule at all. `WMC` is such a signal: it is a
sum of per-method cognitive complexity, so a type with many moderately complex
methods crosses `WMC >= 100` without crossing any method or line count. While
that escalation is enabled — it is in the defaults above — every subject is
admitted to the deep analysis, and the saving applies to what the lightweight
pass retains rather than to the traversal itself.
[ADR 0015](adrs/adr-0015-brain-trust-lint-driver-interfaces.md) records the
decision and its alternatives.

### Graph construction

Whitaker does not maintain a global call graph for lints. We build a local
graph per type using `rustc_hir` and discard it after computing metrics, which
keeps the analysis scoped and performant. The approach aligns with existing
Whitaker lints that perform local HIR traversal.[^whitaker-design]

## Diagnostic output and developer guidance

Diagnostics include quantified metrics and clear explanations. For example:

```plaintext
brain_type: `Foo` has WMC=118, LCOM4=3, and a brain method `parse_all`
(CC=31, LOC=140).
```

Notes explain why the metrics matter and how they map to the brain class smell.
Messages are localized via Fluent entries, using the existing Whitaker tone.

### Decomposition advice

When a brain type or trait is detected, the lint produces decomposition advice
based on method clustering implemented in `common/src/decomposition_advice/`.
The analysis uses one integer-weighted sparse feature vector per method,
represented as `BTreeMap<String, u64>` with category-prefixed keys:

- `field:*` with weight `6`
- `domain:*` with weight `5`
- `sig:*` with weight `4`
- `local:*` with weight `3`
- `keyword:*` with weight `2`

The method metadata comes from accessed fields, signature types, local types,
external domains, and method-name keywords. Keyword extraction lowercases
tokens split from `snake_case`, `camelCase`, acronyms, and punctuation, then
removes the fixed stop-word list: `build`, `create`, `do`, `get`, `handle`,
`make`, `process`, `render`, `run`, `set`, and `update`.

The shipped clustering pipeline is:

- Build a similarity graph by comparing feature vectors with cosine similarity
  using integer cross-multiplication against threshold `1/25`. The
  implementation avoids floating-point square roots and floating-point vector
  weights entirely.
- Apply deterministic weighted label-propagation to group related methods.
  Nodes are visited in lexical method-name order, neighbouring labels are
  scored by summed edge weight, and ties break lexically.
- Drop singleton communities and suppress suggestions unless at least two
  non-singleton communities remain.
- Label each surviving community using the strongest shared feature with this
  precedence: external domain -> field -> keyword -> signature type -> local
  type.
- Map communities to extraction kinds with fixed rules: trait subjects produce
  `SubTrait`, domain-led type communities produce `Module`, and all other type
  communities produce `HelperStruct`.

Example note output:

```plaintext
Potential decomposition for `Foo`:
- [grammar] helper struct for `parse_nodes`, `parse_tokens`
- [serde::json] module for `decode_json`, `encode_json`
- [std::fs] module for `load_from_disk`, `save_to_disk`
```

Advice is concise and only emitted when clustering yields meaningful groups. If
the type is extremely large, the lint may cap advice length and report that
further decomposition analysis was omitted.

### Implementation decisions (6.4.2)

- **Dedicated note channel**: decomposition guidance is rendered as a separate
  diagnostic note instead of being folded into the existing metric note or help
  text. This keeps the previously shipped metric explanations stable while
  making cluster-based advice easy to spot.
- **Shared renderer in `common::decomposition_advice`**: both `brain_type` and
  `brain_trait` call the same `format_diagnostic_note()` helper, then expose
  thin per-lint wrappers. This avoids wording drift between the two lints and
  keeps the renderer free of `rustc_private`.
- **English-only multi-line template**: the current note format is
  `Potential decomposition for \`subject\`:` followed by one bullet per
  suggestion. Wording remains English-only until the later localization work
  moves it behind Fluent messages.
- **Hard caps for readability**: diagnostic notes show at most 3 suggestion
  areas and at most 3 method names per area. Hidden method names are reported
  inline as `+N more methods`, and hidden suggestion areas are reported on a
  trailing line as `N more areas omitted`.
- **Emit only for non-empty suggestions**: the renderer returns no note when
  clustering yields no surviving decomposition suggestions, so diagnostics stay
  quiet for weakly related subjects.

### Implementation decisions (6.4.3)

- **Verus proof workflow lives in a sidecar**: roadmap 6.4.3 adds
  `verus/decomposition_cosine_threshold.rs` plus shell wrappers at
  `scripts/install-verus.sh` and `scripts/run-verus.sh`. The `Makefile` exposes
  this as `make verus`, keeping proof tooling outside the Cargo workspace build
  path.
- **Pinned Verus release for reproducibility**: the install script currently
  pins Verus release `0.2026.03.17.a96bad0` and downloads the host-specific
  binary release into `${XDG_CACHE_HOME:-$HOME/.cache}/whitaker/verus`. On
  2026-03-22, that release required Rust toolchain
  `1.94.0-x86_64-unknown-linux-gnu` on Linux; the script lets Verus report the
  required toolchain, replays Verus's suggested `rustup install ...` command,
  falls back to the bare semantic version when the host-qualified name is not
  accepted by local `rustup`, and then reruns the proof.
- **Squared threshold constants made explicit in runtime code**: the
  decomposition runtime now shares `MIN_COSINE_THRESHOLD_NUMERATOR_SQUARED = 1`
  and `MIN_COSINE_THRESHOLD_DENOMINATOR_SQUARED = 25` from
  `common/src/decomposition_advice/vector.rs`. These names make the shipped
  mathematics harder to misread than the prior generic similarity names.
- **`1 / 25` means squared cosine, not raw cosine**: the runtime comparison
  `25 * dot^2 >= left_norm * right_norm` is the squared-denominator form of
  `cosine >= 0.20` for non-zero norms. The proof models the cosine predicate
  via positive real vector lengths whose squares are `left_norm` and
  `right_norm`, then uses Verus nonlinear reasoning to prove the equivalence.
- **Zero norms are handled by control flow, not denominator arithmetic**: the
  proof and runtime both model zero-norm safety as an early return to `false`
  before any denominator-bearing reasoning is needed. This keeps the executable
  code free of division and clarifies why divide-by-zero cannot occur.
- **Behaviour tests use a narrow test-support seam**: integration tests call
  `common::test_support::decomposition::methods_meet_cosine_threshold()` rather
  than exposing `MethodFeatureVector` or `cosine_threshold_met` publicly. The
  helper builds feature vectors internally and follows the same threshold path
  as production code.

### Implementation decisions (6.4.4)

- **Verus models sparse vectors as aligned non-negative sequences**: the new
  proof file `verus/decomposition_vector_algebra.rs` treats absent sparse-map
  entries as `0` in aligned `Seq<nat>` values. This keeps the proof close to
  the shipped `u64` runtime semantics while avoiding proof-only dependence on
  `BTreeMap<String, u64>`.
- **The sparse-map model is connected to the positional theorems by an explicit
  refinement bridge**: `verus/decomposition_vector_algebra_refinement.rs` adds
  the abstraction function `to_seq`, which lifts a `Map<nat, nat>` into a
  `Seq<nat>` aligned with a feature universe, plus `sum_matching_keys`, which
  specifies the runtime key-intersection loop over that universe. The universe
  is a proof-model choice, not a runtime object: the shipped `dot_product`
  builds none and simply iterates the smaller map, so the model's universe is
  the list of keys it chooses to visit. `lemma_dot_product_refinement` proves
  that the positional `dot_product` of two lifted maps equals
  `sum_matching_keys` whenever the universe is duplicate-free and contains
  every key of both maps, and `lemma_norm_squared_refinement` derives the same
  correspondence for `norm_squared`. Coverage stops a term being lost and
  duplicate-freedom stops it being counted twice; order is irrelevant, so a
  canonical sorted universe is one admissible choice among many. Feature
  strings are modelled as `nat` keys through an assumed bijection, taken over
  the canonical keys the encoder emits, that the proof does not discharge. The
  equality itself is proved by an unconditional core lemma, because the
  coverage precondition is not preserved across universe tails; the
  preconditioned lemma is the statement clients apply, and its coverage
  postcondition records that no contributing key lies outside the universe.
- **`make verus` now runs an explicit proof list**: `scripts/run-verus.sh`
  executes `verus/decomposition_cosine_threshold.rs`,
  `verus/decomposition_vector_algebra.rs`, and
  `verus/decomposition_vector_algebra_refinement.rs` in deterministic order.
  Once the repository had multiple proof files, a single-file default was no
  longer a trustworthy quality gate.
- **"No overlapping positive features" means positive-weight intersection is
  empty**: the zero-dot-product theorem is stated as "for every feature index,
  not both weights are positive". Shared zero-weight entries therefore remain
  valid inputs for the theorem, matching the roadmap wording more closely than
  a strict "no shared keys" rule.
- **Runtime behaviour stays private; tests observe a report seam**:
  behavioural coverage uses
  `common::test_support::decomposition::method_vector_algebra()` and its
  `MethodVectorAlgebraReport` instead of exposing `MethodFeatureVector`,
  `dot_product`, or `norm_squared` publicly. The helper computes the shipped
  runtime values and returns only the numeric observations needed by BDD
  assertions.
- **Unit coverage includes explicit zero-weight edge cases**: internal tests
  use `test_feature_vector(...)` to exercise shared-key inputs where one side
  carries weight `0`. Production builders currently emit only positive weights,
  but the roadmap theorem is about positive overlap, so the edge case is tested
  directly.

### Implementation decisions (6.4.5)

- **Kani sidecar workflow mirrors the existing Verus pattern**:
  `scripts/install-kani.sh` pins Kani 0.67.0 and downloads the pre-built
  tarball into `${XDG_CACHE_HOME:-$HOME/.cache}/whitaker/kani`.
  `scripts/run-kani.sh` invokes the pinned `cargo-kani` binary against the
  `common` crate; passing a harness name as an argument filters to that
  specific harness. The default decomposition run attempts only
  `verify_propagate_labels_zero_iterations_keeps_initial_labels`, because the
  other three propagation harnesses exhaust CBMC's budget without discharging
  their assertions (see 6.4.6). The run prints an `INCONCLUSIVE` line for each
  omitted harness and a "proved 1 of 4" summary, so a green `make kani` does
  not read as full propagation coverage. `make kani` exposes the workflow as a
  top-level quality gate.
- **Generated graph tests cover adjacency invariants**: the Proptest calls the
  production `build_adjacency` function and checks row count, sorted rows,
  exact directed edge tuples, symmetry, bounds, edge preservation, and the
  absence of spurious entries. Exact tuple-set equality against valid input
  endpoints plus the output-entry count catches missing and duplicate entries.
- **Kani does not model `build_adjacency` output invariants**: the row-count,
  edge-preservation, and bounds harnesses each exhausted the fixed 8 GiB
  process-tree cap. CBMC generated 16,317, 25,092, and 19,611 verification
  conditions respectively; Kissat also exhausted the cap on the bounds proof.
  No-spurious and symmetry properties had already moved to Proptest after the
  same failure, and Kani sorting had previously timed out unwinding Rust's
  stable-sort internals. Kani still verifies label-propagation properties.
- **Generated adjacency inputs follow the edge contract**:
  `build_similarity_edges` guarantees `left < right < node_count`,
  `weight > 0`, and no duplicate unordered pairs. The generated test creates
  unique, in-range endpoints and derives its oracle from those edges.
  `build_adjacency_rows_unordered` is private to `community` and is called only
  by the ordered production wrapper; sorting is checked through
  `build_adjacency` itself. Propagation proofs use arbitrary neighbour order
  because score aggregation and tie-breaking do not depend on that order.
- **`build_adjacency` promoted to `pub(crate)`**: the function was private;
  promoting it to `pub(crate)` aligns with `build_similarity_edges` and allows
  unit tests and the `test_support::decomposition` adjacency report helper to
  call it directly without widening the public crate API.
- **Behavioural coverage observes adjacency through an `AdjacencyReport`
  seam**: integration tests use
  `common::test_support::decomposition::adjacency_report()` which validates
  declarative edge input, delegates to the shipped `build_adjacency`, and
  returns an `AdjacencyReport` with convenience predicates (`is_symmetric`,
  `all_indices_in_bounds`, `is_sorted`, `neighbours_of`). The report is the
  only public interface; raw adjacency vectors remain crate-internal.
- **One unhappy-path behaviour-driven development (BDD) scenario validates
  test-support input rejection**: a scenario with `left >= right` is rejected
  by the `adjacency_report` helper before reaching `build_adjacency`, covering
  the edge-contract validation without changing production semantics.
- **`cfg(kani)` registered in `common/Cargo.toml`**: adding
  `check-cfg = ['cfg(kani)']` under `[lints.rust]` silences the
  `unexpected_cfgs` warning without requiring a build script.
- **Stale `rstest-bdd` version comment corrected**: the `common/Cargo.toml`
  dev-dependency comment now reads `0.5.x` instead of the outdated `0.2.x`.

### Implementation decisions (6.4.6, complete)

- **Label propagation now has a crate-visible report seam**:
  `common::decomposition_advice::community::propagate_labels_report()` returns
  the final labels and the number of propagation passes actually executed. The
  public API stays unchanged, and behavioural tests observe the runtime through
  `common::test_support::decomposition::label_propagation_report()`, which
  derives `has_active_nodes` in the test-support seam.
- **Unit and BDD coverage now pin the observable runtime contract**:
  unit tests cover output length, in-range labels, isolated nodes, zero
  iterations, lexical tie-breaking, and bounded non-convergence. Behaviour
  tests cover disconnected communities, isolated graphs, zero-iteration input,
  deterministic tie-breaking, and malformed-edge rejection through test support.
- **Tie-breaking is now `method_name()` first, label index second**: the
  previous full `MethodFeatureVector` ordering was deterministic but expensive
  for Kani because it pulled `BTreeMap` comparison into the proof path. The
  shipped runtime now breaks equal-score ties by lexical method name, with the
  label index as a deterministic fallback when names match.
- **The Kani proof files are scoped by concern**:
  `community_kani/propagate_labels.rs` holds the label-propagation harnesses;
  `community_kani/shared.rs` provides their bounded iteration model. Adjacency
  invariants are covered through the generated production-builder property test
  because CBMC exceeded the configured memory cap on the Vec models.
- **The Kani install sidecar had a warm-cache trap bug**:
  `scripts/install-kani.sh` originally exited with status `1` after printing
  the cached install directory because the `trap` cleanup function returned the
  status of `[ -n "${tmp_dir}" ]`. The cleanup now uses an explicit `if` so
  cached installs no longer poison `make kani`.
- **The current propagation proof blocker is CBMC state explosion in runtime
  containers, not in the property logic**: after three modelling iterations,
  including a fixed three-node propagation harness with symbolic edge
  presence/weights, CBMC still spends its budget in `Vec` growth, `find_map`,
  and `memcmp` rather than discharging the label-index and bounded-return
  assertions. Roadmap item 6.4.6 is complete modulo this documented CBMC
  state-explosion blocker; follow-up work can simplify the proof model or make
  the runtime path more Kani-friendly without changing behaviour.
- **The propagation blocker is per harness, so splitting the group cannot fix
  it**: measured on 2026-11-05 against a warm cache, the three harnesses that
  enter the propagation loop each timed out at a 300 s cap, peaking at 3.7-4.0
  GiB, while `verify_propagate_labels_zero_iterations_keeps_initial_labels` —
  the one that returns before the loop — proved in 43 s at 1.5 GiB. The longest
  single harness consumed 578 s of a 600 s cap and was still climbing in
  memory, so neither a larger time budget nor a per-harness scope produces a
  verdict. Consequently `make kani` runs only the provable harness by default
  and the three intractable ones stay addressable by name, so a timeout is
  never reported as a pass.
- **`propagate_labels` wrapper removed**: the thin `propagate_labels`
  convenience wrapper introduced in this iteration was subsequently removed
  after zero genuine callers were identified. All production code
  (`detect_communities`), unit tests, and Kani harnesses call
  `propagate_labels_report` directly. The `#[expect(dead_code)]` annotation was
  therefore unjustified and the function was deleted.

### Review hardening

- **Community detection keeps its implementation modules private to
  decomposition advice**: `community.rs` coordinates detection and retains the
  checked adjacency constructor used by the generated property tests;
  `community/propagation.rs` owns pass limits and convergence; and
  `community/selection.rs` owns neighbour scoring and deterministic
  tie-breaking. The private `PropagationPlan` groups the active-node set and
  iteration bound for one propagation call; it is constructed and consumed
  within `community/propagation.rs`. These modules are internal to
  decomposition advice. Other lints should use the decomposition API rather
  than reuse graph internals.
- **Similarity-edge construction stays private to decomposition advice**:
  `decomposition_advice::graph` owns vector-pair scoring and weighted edge
  creation. This boundary keeps the graph representation and its propagation
  rules local to the diagnostic that consumes them.
- **Malformed intermediate state fails closed**: adjacency construction,
  propagation, and suggestion rendering return typed internal errors. The
  fallible `suggest_decomposition` boundary reports those errors to its caller,
  so callers cannot publish a partial decomposition as valid output.
  Observability belongs to the diagnostic adapters that consume the query,
  keeping the domain free of logging and metrics side effects.

## SARIF output

The lints can optionally emit SARIF 2.1.0 (Static Analysis Results Interchange
Format) for IDE and continuous integration (CI) tooling. The output is opt-in
via configuration or environment variables.

Planned approach:

- Collect diagnostics in a shared module when SARIF output is enabled.
- Serialize results using `serde`, including rule metadata, locations, and
  messages.
- Keep messages in English for consistent tool ingestion.
- Avoid overhead when SARIF output is disabled.

### The driver boundary

The SARIF work is split across a three-crate boundary, decided in
[ADR 0015](adrs/adr-0015-brain-trust-lint-driver-interfaces.md):

- **`whitaker_sarif`** — implemented. A pure SARIF 2.1.0 model, builder, and
  merge layer. It depends on `serde`, `serde_json`, `thiserror`, and `camino`,
  and on nothing that knows about `rustc` or about localization.
- **`whitaker-common`** — implemented, though two of the types named below are
  not yet. It carries the values that cross the seam. The planned
  `whitaker_common::path::FindingLocation` pairs a planned `RepoRelativePath`
  with a `SourceSpan`; the span type exists today and the other two are
  specified in ADR 0015 but not yet implemented. All three are plain data, so
  the adapter that produces them can be tested without a compiler session. The
  adapter consumes a `FindingLocation` rather than building one, which is what
  keeps the path and span types on the common side of the seam.
- **`whitaker_brain_trust_sarif`** — planned, not yet implemented. The mapping
  adapter, which turns a lint's collected findings into `whitaker_sarif`
  results. It legitimately depends on `whitaker-common`, and must not name the
  localization stack.

The direction matters because `whitaker-common` embeds `i18n`, which cannot be
feature-gated out. A `whitaker_sarif` that depended on it would pull Fluent
into every consumer of the SARIF model, including ones with no compiler in the
build. So `whitaker_sarif` must not acquire `whitaker-common`, and
`whitaker-common` must not acquire `whitaker_sarif`.

The rule is enforced rather than documented:
`crates/whitaker_sarif/tests/architecture_boundary.rs` parses the real
manifests and fails if a forbidden edge appears in any shape, including behind
a rename, a target selector, or a `{ workspace = true }` inheritance. The
mapping-crate half is dormant until that crate exists, then activates on its
own. See the
[developer's guide](developers-guide.md#brain-trust-lint-driver-boundary) for
how the guard works and how to extend it.

The compiler-coupled side is also where an unresolved subject location is
recorded. A lint that cannot resolve a finding's span still emits the finding,
and the degradation is visible in the emitted run rather than in a log: `log`
and `tracing` are both inert inside a Dylint lint library, whose `log` statics
are statically linked and loaded under `RTLD_LOCAL`. ADR 0015 records the probe
that established this.

## Configuration, localization, and testing

- **Localization**: add Fluent entries for `brain_type` and `brain_trait` in
  line with existing lint tone.
- **Configuration**: add `brain_type` and `brain_trait` sections to
  `whitaker.toml`.
- **Testing**: add UI tests under `crates/brain_type/ui/` and
  `crates/brain_trait/ui/` for positive and negative cases.
- **Documentation**: update `docs/users-guide.md` with lint descriptions,
  configuration keys, and SARIF usage.

Example configuration:

*(Amended by 6.2.4.)* The `[brain_type]` table is read from `dylint.toml` by
the lint crate itself; roadmap item 6.6.1 maps a `whitaker.toml` section onto
the same schema rather than inventing a second one. The `foreign_types_warn`
key is removed: foreign reach has no threshold in `evaluate_brain_type`, so a
key promising one could not take effect. The full accepted schema is `wmc_warn`,
`wmc_deny`, `lcom4_warn`, `lcom4_deny`, `brain_method_deny_count`,
`brain_method_min_cc`, `brain_method_min_lines`, `max_methods_for_advice`,
`excluded_crates`, and `excluded_paths`.

```toml
[brain_type]
wmc_warn = 60
wmc_deny = 100
lcom4_warn = 2
lcom4_deny = 3
brain_method_deny_count = 2
brain_method_min_cc = 25
brain_method_min_lines = 80
max_methods_for_advice = 128
excluded_crates = []
excluded_paths = []

[brain_trait]
methods_warn = 20
methods_deny = 30
default_cc_warn = 40
max_methods_for_advice = 128
excluded_crates = []
excluded_paths = []
```

## Conclusion

`brain_type` and `brain_trait` will help teams spot overgrown types and traits
before they become maintenance risks. The shared cohesion analysis provides a
foundation for future lints, and the decomposition advice aligns with
Whitaker's actionable guidance philosophy. Optional SARIF output extends the
lints to CI-integrated reporting without affecting default workflows.

## References

[^brain-class]: M. Lanza and R. Marinescu, *Object-Oriented Metrics in
                Practice*,
  chapter on brain classes.
[^codescene]: CodeScene documentation on code health and brain class metrics:
  <https://docs.codescene.io/>.
[^clippy-cognitive]: Rust Clippy lint list (cognitive complexity):
  <https://rust-lang.github.io/rust-clippy/master/>.
[^clippy-issue]: Rust Clippy issue on macro expansion and complexity:
  <https://github.com/rust-lang/rust-clippy/issues/14417>.
[^rust-code-analysis]: `rust-code-analysis` metrics documentation:
  <https://github.com/mozilla/rust-code-analysis>.
[^whitaker-design]: Whitaker Dylint suite design:
  [whitaker-dylint-suite-design.md](whitaker-dylint-suite-design.md).
[^module-max-lines]: `module_max_lines` implementation:
  [crates/module_max_lines/src/driver.rs](../crates/module_max_lines/src/driver.rs).
