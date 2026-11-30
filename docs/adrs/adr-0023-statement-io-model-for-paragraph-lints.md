# Architectural decision record (ADR) 0023: statement I/O model for paragraph lints

## Status

Accepted (2026-11-30). Roadmap item 8.3.1 created the model, its HIR adapter,
and the Verus sidecar that proves the paragraph algebra.

## Date

2026-11-30.

## Context and problem statement

Lint B, `SINGLE_BINDING_PARAGRAPH`, must decide whether a contiguous run of
statements computes one binding and could be extracted into a helper. Lint C,
`RSTEST_PARAGRAPH_SHOULD_BE_FIXTURE`, must reuse the same candidate generation
to find repeated setup paragraphs across tests. Both need the same facts about
each statement: which locals it introduces, overwrites whole, reads, and
modifies in place, and whether it contains control flow or macro-only spans
that make extraction unsafe.

Whitaker lints run as separate `cdylib` crates loaded into a rustc driver, and
`AGENTS.md` forbids one lint crate depending on another. The facts must
therefore live somewhere both lints can reach, be testable without a compiler,
and still be derivable from real `rustc_hir` bodies. A naive model placed in
`whitaker_common` would pull `rustc_private` into a crate that also builds
without the driver, and a per-crate copy would drift between the two lints.

The model also needs an algebra: a way to compose per-statement facts over a
range of statements so the backward slicer can stop at the first
non-contributing statement and so Lint C can compare paragraphs.

## Decision drivers

- Lint C must consume Lint B's candidate generation without depending on the
  Lint B crate.
- The model must be exercised by cheap unit and property tests.
- The algebra must be provable for unbounded sequences.
- `whitaker_common` must not gain a `rustc_private` dependency.
- Mutation facts must account for adjustments, overloaded `IndexMut`,
  `ref mut` patterns, and closure captures, which a syntactic visitor would
  have to rediscover.

## Requirements

### Functional requirements

- Record `defs`, `kills`, `uses`, and kind-tagged in-place modifications for
  each statement.
- Record guards for control flow, closures, async blocks, `let ... else`,
  `.await`, and macro-generated statements.
- Compose statement facts over a contiguous range, tracking external inputs,
  external modifications, and external overwrites.
- Keep every fact deterministic for stable diagnostics.

### Technical requirements

- The generic model lives in `whitaker_common::paragraph` and is generic over
  the local-identifier type.
- The HIR adapter lives in the lint crate and is keyed on
  `rustc_hir::ItemLocalId`.
- Mutation facts come from `rustc_hir_typeck::expr_use_visitor`.
- The paragraph algebra has a machine-checked Verus proof.
- Every deviation from the design document is recorded in the design document.

## Options considered

### Option A: put the compiler-aware model in `whitaker_common`

The model would use `rustc_hir::HirId` and live beside the existing `rstest`
helpers. This is the shortest path but forces every consumer of
`whitaker-common` to build with `rustc_private`, including feature-free test
passes and the installer's dependency graph.

### Option B: a generic model plus a HIR adapter in the lint crate

`whitaker_common::paragraph` holds the compiler-free facts and algebra, generic
over the identifier type. `crates/single_binding_paragraph/src/stmt_io` lowers
HIR into the model. Tests instantiate the model with `u8`; the Verus sidecar
mirrors it with `Set<int>`.

### Option C: one model per lint crate

Each lint would carry its own copy. This avoids a shared crate but duplicates
the definition of every fact and every algebra rule, and the two copies would
diverge exactly where the lints need to agree.

| Topic                     | Option A | Option B | Option C   |
| ------------------------- | -------- | -------- | ---------- |
| Compiler-free testing     | No       | Yes      | No         |
| Reuse by Lint C           | Yes      | Yes      | No         |
| `rustc_private` in common | Yes      | No       | No         |
| Single source of truth    | Yes      | Yes      | No         |
| Provenance of the algebra | One copy | One copy | Two copies |

*Table 1: Comparison of model placements.*

## Decision outcome

Option B. The delivered shape is:

- `whitaker_common::paragraph` provides `GuardKind`, `GuardSet`,
  `StmtForm`, `MutationKind`, `MutationKinds`, `StmtIo`, `StmtIoBuilder`,
  `StmtIoError`, and `ParagraphIo`. The module is not re-exported at the crate
  root, so `paragraph::StmtForm` cannot be confused with `rstest::StmtShape`.
- Writes are split into `kills` (a whole-value overwrite that does not read
  the old value) and `muts` (a modification that keeps part of it). A plain
  `x = e` is a kill; `x += e`, `x.f = e`, `x[i] = e`, `&mut x`, `ref mut`
  bindings, and auto-referenced `&mut self` receivers are modifications and
  also reads. Both sets are needed: `treat_mutating_method_calls_as_defs` must
  be computable from the mutation kinds, and counting an overwrite as a read
  would make an uninitialised local a paragraph input.
- Guards are a `GuardSet` bitset so policy masks are one `is_disjoint` test.
- The paragraph algebra is `followed_by`, `preceded_by`, and `summarize`, with
  production (`defs ∪ kills`) subtracted from the later paragraph's inputs.
- `crates/single_binding_paragraph/src/stmt_io` lowers HIR bodies: it lists
  blocks whose spans recover to `UserEditableSpan::Direct`, skips `super let`
  and non-`Normal` `LocalSource` statements, records reads from resolved
  `Res::Local` paths, and attributes `ExprUseVisitor` events with one bounded
  parent walk.
- A new `rustc_hir_typeck` proxy crate exposes `ExprUseVisitor::for_clippy`.
  `PlaceBase::Upvar` is mapped to its variable's `ItemLocalId`, and
  `BorrowKind::Mutable` and `BorrowKind::UniqueImmutable` both count as
  modifications.
- The lint honours `allow` at the body before lowering. `ExprUseVisitor` can
  raise an internal compiler error that `catch_unwind` cannot contain, so the
  lint level is the kill switch until the crate is registered in 8.5.1.
- The algebra is proved in `verus/paragraph_io_summary.rs` and its modules:
  identity, associativity, fold agreement with the declarative specification,
  the backward construction, the slicer update rule, and preservation of
  well-formedness, plus non-vacuity witnesses and counterexamples.

## Consequences

- The lint crate is coupled to the pinned toolchain's `Delegate` trait and
  `ExprUseVisitor` API. A toolchain bump must re-check both.
- The adapter's correspondence with rustc is evidenced by a reviewed snapshot
  over a fixture, not proved. The model's own algebra is proved.
- Aliasing through references and interior mutability are not modelled. The
  backward slice stops at the first non-contributing statement, so these limits
  cause missed candidates rather than unsafe suggestions.
- By-value moves and significant drops are deferred to later roadmap items.
- `whitaker_common::paragraph` is an internal interface. Permitted call sites
  are the Lint B and Lint C drivers and their tests, and changing `followed_by`
  requires changing the Verus sidecar.

## References

- [Roadmap](../roadmap.md) item 8.3.1.
- [Lint B design](../lints-for-rstest-fixtures-and-test-hygiene.md#lint-b-single-binding-paragraph-detection).
- [ADR-0003](adr-0003-formal-proof-strategy-for-the-clone-detector-pipeline.md).
- [ADR-0006](adr-0006-directory-based-module-layout.md).
