# Architectural decision record (ADR) 0025: async-trait family index representation

## Status

Accepted (2026-12-01).

## Date

2026-12-01.

## Context and problem statement

Roadmap item 10.1.1 opens the async-trait architecture hygiene work. Eight
planned lints reason about async interface families: a dyn-facing trait that
returns boxed futures, an optional `Native*` sibling returning
`impl Future + Send`, and a blanket adapter bridging them, following Axinite
ADR 0006. All eight are to query one shared, crate-local analysis so the
reasoning is done once and verified once.

The design document
(`docs/async-trait-architecture-hygiene-dylint-suite-design-for-whitaker.md`)
specifies that index in terms of `DefId`, `Symbol`, and `Span`, and places it
in the root `whitaker` crate behind a `dylint-driver` feature. Three facts on
the pinned toolchain (`nightly-2026-05-28`) and in the repository make that
specification unbuildable as written:

- `DefId` and `LocalDefId` deliberately implement neither `Ord` nor `PartialOrd`
  (rust-lang/rust#90317), so no `BTreeMap<DefId, _>` or `BTreeSet<DefId>` can
  exist. `DefIndex` is `#[orderable]`; `Span` implements `Ord`.
- `Symbol`'s `Ord` compares interner indices rather than text, so keying method
  shapes by `(DefId, Symbol)` would make output depend on interning order.
- ADR 0012 moved every compiler-private helper out of the root `whitaker`
  package into `crates/whitaker_lint_core` behind its `dylint-driver` feature,
  and `make test` runs that crate only without features. Logic placed there is
  not exercised by the commit gate.

The question is where the analysis lives, how its keys and sites are
represented, and which parts of it are facts supplied by a caller and which are
derived.

## Decision drivers

- Every lint must agree about the same family, so the derivation must be shared
  and deterministic.
- The shared logic must run under the ordinary test and property suites, which
  means it must not be behind `dylint-driver`.
- Compiler-private dependencies must not reach the published `whitaker-common`
  crate or the root `whitaker` package.
- Every state that compiling Rust can produce must be representable, because
  the lints exist to report questionable designs; only caller defects may fail
  a build.
- Iteration order must depend only on the facts, never on insertion or hash
  order.
- The closure property must be verified once, for all graphs, rather than
  re-argued by each lint.

## Requirements

### Functional requirements

- Record local traits, dyn uses, supertrait edges, boxed-future aliases, trait
  method shapes, and impls.
- Derive the dyn-required closure, native siblings and their reverse map,
  blanket adapters, impl counts, and naming anomalies.
- Reject duplicate keys, a key recorded under two item kinds, and references to
  unrecorded keys.
- Expose the result through borrowed, key-ordered queries.

### Technical requirements

- No `Ord`-less type may appear in a key position.
- No compiler dependency may appear in `whitaker-common`.
- Proof obligations must be dischargeable by Verus over a model of the closure
  kernel, and the kernel must be checked against an independent oracle.
- The generic model must stay usable with plain `u32` keys and sites in unit
  tests.

## Options considered

### Option A: `DefPathHash` keys

Use the stable `DefPathHash` as the key. It is ordered and stable across
sessions, but it is assigned by the incremental-compilation hash machinery and
is opaque: a diagnostic path would still need a side table, and the hash would
make the model depend on an implementation detail that the lints never use.

### Option B: `(CrateNum, DefIndex)` keys

Key every item by crate and index. This is the most general key, but it makes
"unrecorded" and "foreign" indistinguishable: a dangling key and a legitimately
foreign trait would look the same, and the local-restriction lemma loses its
subject. It also invites cross-crate analysis the design explicitly excludes.

### Option C: hold everything in `whitaker_lint_core` behind `dylint-driver`

Place the model and its tests beside the HIR helpers. This keeps the published
API unchanged, but the commit gate never runs that code, so the derivations
would ship untested.

### Option D: a separate unpublished pure crate

Create `crates/whitaker_async_trait_core`, following
`whitaker_string_literals`. This avoids growing a published API, but adds a
crate, a proofs path-filter entry, and a Dylint package-list entry for one
module.

### Option E: accept siblings and adapters as facts, with coherence errors

Take the derived fields as supplied facts and reject incoherent combinations.
This makes states such as "blanket adapter but no sibling" unrepresentable —
which are exactly the states `async_dyn_family_requires_native_sibling` and
`async_dyn_family_requires_blanket_adapter` must report.

| Topic                     | A: `DefPathHash` | B: `(CrateNum, DefIndex)` | C: driver-only | D: new crate | E: supplied facts |
| ------------------------- | ---------------- | ------------------------- | -------------- | ------------ | ----------------- |
| Gate exercises the logic  | No               | No                        | No             | Yes          | Yes               |
| Local/foreign distinction | Weak             | None                      | Yes            | Yes          | Yes               |
| New crate or path filter  | No               | No                        | No             | Yes          | No                |
| Reports the lint states   | Yes              | Yes                       | Yes            | Yes          | No                |

*Table 1: Comparison of the representation options.*

## Decision outcome / proposed direction

Adopt a **generic model in `whitaker_common::async_trait_hygiene`, keyed by `K`
and recording sites as `S`, with a compiler-bound adapter in
`whitaker_lint_core::async_trait_hygiene` behind `dylint-driver`**. The adapter
supplies `LocalItemKey`, a `#[derive(Ord)]` newtype over `DefIndex`, and
`rustc_span::Span`. Item spans come from `tcx.def_span`.

Callers supply only syntactic facts. `build_with(policy)` derives the
dyn-required closure, native siblings and their reverse, blanket adapters, impl
counts, and naming anomalies, so the index's invariants hold by construction
and questionable family states become queryable anomalies rather than errors.

Supertraits are stored as `BTreeSet<K>`, dyn-use sites as `BTreeSet<S>`, method
shapes as `BTreeMap<MethodKey<K>, _>`, impls as `BTreeMap<K, ImplInfo<K>>`, and
diagnostic paths are folded into each item's `def_path`. Boxed-future alias
references are `AliasRef<K>::{Local(K), Foreign { def_path }}`, so a foreign
alias such as `futures::future::BoxFuture` is representable.

The closure is stated and proved as the least closed superset of the dyn-used
traits: it contains every dyn-used trait, is closed under supertrait edges, and
is a subset of every set with those two properties. For a finite graph exactly
one set has those properties, the reachable nodes, so the statement is the
design's `dyn_required = dyn_used ∪ supertraits_transitive(dyn_used)`. The
step-indexed existential form was rejected because Verus cannot introduce the
witness it needs and because the least-fixpoint form is the property every lint
consumes.

Errors report caller defects only, deterministically: checks run in a fixed
order over sorted structures and each reports the least offending key. A lint
that receives an error must treat it as a Whitaker defect, log it, emit no
diagnostics, and never panic.

## Goals and non-goals

- Goals:
  - One shared, deterministic, compiler-independent family analysis.
  - Proofs for the closure and for local restriction.
  - Plain-key unit, property, and behavioural tests under `make test`.
- Non-goals:
  - HIR extraction, syntactic classification, and filtering to local items
    (roadmap item 10.1.2).
  - Configuration loading (roadmap item 10.1.3).
  - Any lint behaviour (roadmap items 10.2 onwards).
  - Cross-crate analysis.

## Migration plan

1. Land the proofs: `verus/async_trait_family_closure.rs`,
   `verus/async_trait_family_closure_witness.rs`,
   `verus/async_trait_family_restrict.rs`, a `verus-async-trait` make target,
   and the kernel mirror tripwire.
2. Land the pure model and its tests in `common/`.
3. Land the gated adapter in `crates/whitaker_lint_core/`.
4. Update the design document, the developers' guide, the repository layout,
   `docs/contents.md`, and the roadmap.

## Known risks and limitations

- The Verus sidecar is a handwritten model, so the two could drift; the mirror
  tripwire and the exhaustive and property oracle checks bound that risk.
- Ordering by `DefIndex` assumes the upstream axiom that local `DefIndex`
  values are unique and deterministically assigned within one compilation
  session. The index is built and consumed inside one lint pass and is never
  persisted.
- Every lint `cdylib` builds its own index, so the suite builds it eight times
  per crate. The build is linear in facts plus one graph traversal.
- The published `whitaker-common` API grows; re-exports are narrowed to four
  types at the crate root and every other type stays under the module path.

## Outstanding decisions

- Whether a later suite-level cache should share one index across lints
  (roadmap item 10.4.1) depends on measurements.
- Whether impl-method shapes are needed for
  `async_trait_signature_markers_present` depends on roadmap item 10.2.1.

## Architectural rationale

The split follows the repository's established convention that pure policy
lives in `whitaker-common` and compiler-bound adapters live behind
`dylint-driver`, as the span-recovery helpers already do. It keeps the
published crate free of `rustc` dependencies, keeps the root package a
command-line interface per ADR 0012, and puts every derivable decision where
the commit gate can exercise it. The least-fixpoint statement is the shape the
lints consume, and it is the shape Verus can prove for every graph rather than
for sampled ones.
