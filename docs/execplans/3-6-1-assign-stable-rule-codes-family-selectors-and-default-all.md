# 3.6.1 Assign stable rule codes and define core lint selectors

Status: DRAFT. Awaiting explicit owner approval before implementation.

## Purpose / big picture

Give callers one way to ask which Whitaker rules a token denotes. For example,
`PAN001` and `no_expect_outside_tests` must identify the same lint. With only
`missing_docs_in_test_functions` opted in, `DOC` should return four rules and
explicit `DEFAULT` should still return nine. The observable result of this item
is a tested, compiler-independent Rust interface and a documented code
allocation. Command-line flags remain future work.

## Conformance basis

Use [roadmap 3.6.1](../roadmap.md#36-rule-selection-and-configuration-model) and
[selectors](../whitaker-cli-design.md#rule-identifiers-and-selection-model) at
`14dd18ec71ae67d2e777edc340713e17482953d7`. Apply
[ADR 0014](../adrs/adr-0014-per-lint-experimental-opt-in.md) for per-lint
opt-in. There is no separate task-specific terms of reference.

The prerequisite 3.5.1 is complete. Preserve the shipped default check path
(3.5.2), packaging (3.5.3) and OrthoConfig foundation (3.6.3). The historical
3.5.2 plan's dependency discussion predates the split. Leave selection across
sources, list composition, replacement, extension, ignore and experimental
precedence to 3.6.2. Leave command wiring to 3.5.4, presentation to 3.6.4 and
rule listing to its own follow-up. Check the live roadmap and descriptors at
resumption. If work has landed, reconcile the remaining gap before editing.

## Context and orientation

Start with [contents](../contents.md) and
[repository layout](../repository-layout.md). The root
`src/cli/check/targets.rs` selects Cargo targets. The `whitaker-cli` settings
package validates configuration. Neither owns the meaning of a rule. The suite's
`suite/src/lints.rs` describes its inventory in `SUITE_LINTS`. In
`suite/src/driver.rs`, `register_suite_lints` declares lints and registers
passes. A pass is compiler logic that examines source. Declaring a lint does
not show that its pass ran.

Read [the suite design](../whitaker-dylint-suite-design.md) for pass phases and
[the developers' guide](../developers-guide.md)
for lint lifecycle, configuration boundaries and test warm-up. Check the
[users' guide](../users-guide.md) for actual lint behaviour. The
[clone detector design](../whitaker-clone-detector-design.md) and
[test hygiene proposals](../lints-for-rstest-fixtures-and-test-hygiene.md)
describe candidates. Do not assign codes to planned lints such as
`clone_detected` (7.5.1), proposal headings, aliases or standalone libraries.

The [3.5.3 plan](3-5-3-publish-whitaker-release-artefacts.md) records growth
from 40 files and 2,200 net code lines to 76 and 5,903 after review tests and
file splits. It records 3.5.2 growing from 30 files and 2,500 code lines to 73
and 9,001 after five rounds. Neither is a comparable selector-only change.
Budget for the independent oracle, behaviour tests and compiler evidence now.

## Constraints

Keep canonical rustc names, lint levels, localization, diagnostics, opt-in
validation, pass wiring and installer behaviour unchanged. No new flags,
environment keys, configuration schema, scanning, releases, new lints,
promotion, rewrites or runtime filtering. Preserve both meanings of `--all` in
legacy forwarding and Cargo workspace selection. Neither is the rule token
`ALL`. Never manufacture eligibility from a selector.

Use CodeGraph Model Context Protocol (MCP) for exploration. Load `execplans`,
`rust-router`, `hexagonal-architecture`, `rust-verification`, `kani` and
`verus` for their respective decisions. Use `firecrawl-mcp` for external gaps.
All requested skills were available during planning. Follow `AGENTS.md` and the
[style guide](../documentation-style-guide.md).
Keep code files within 400 lines, document modules and functions, and give
assertions useful failures.

## Verification plan

### Abstract model and proposed allocation

Let R be the finite set of canonical suite names, X the experimental names, D
the curated default subset of R outside X, and E any validated subset of X. A
code identifies exactly one name and vice versa. A family is the complete
letter stem of a code. The following is the proposed independent test oracle.
The first eight assignments preserve the CLI design table. The other six close
its inventory gap and require approval with this plan.

| Code     | Canonical name                   | Membership   |
| -------- | -------------------------------- | ------------ |
| DOC001   | function_attrs_follow_docs       | Default      |
| DOC002   | module_must_have_inner_docs      | Default      |
| DOC003   | test_must_not_have_example       | Default      |
| MOD001   | module_max_lines                 | Default      |
| COND001  | conditional_max_n_branches       | Default      |
| PAN001   | no_expect_outside_tests          | Default      |
| PAN002   | no_unwrap_or_else_panic          | Default      |
| MAINT001 | bumpy_road_function              | Default      |
| FS001    | no_std_fs_operations             | Default      |
| MAINT002 | brain_type                       | Experimental |
| MAINT003 | macro_aware_cognitive_complexity | Experimental |
| DOC004   | missing_docs_in_test_functions   | Experimental |
| TEST001  | rstest_helper_should_be_fixture  | Experimental |
| STYLE001 | string_continuation_style        | Experimental |

Codes and names are case-sensitive, locale-independent literals. Allocate
uppercase ASCII letters and three ASCII digits, with leading zeroes retained.
Reserve `DEFAULT` and `ALL`. Accept only complete registered stems, complete
codes and exact lowercase snake-case names. No partial prefixes, aliases, case
folding, trimming, wildcards or comma splitting at this boundary. Treat empty,
malformed, wrongly cased and unknown tokens as typed errors, retaining the bad
token for the caller to identify its source. No partial success or fallback.
Never recycle a code, including after retirement. Record retired assignments in
the design ledger when that first occurs.

### Invariants and provisional lemmas

Define raw meaning independently of eligibility. A name or code denotes its
singleton, a family all rows with that stem, `DEFAULT` denotes D and `ALL`
denotes R. Eligible names are (R minus X) union E. Explicit selection is the
intersection of raw meaning and eligibility. Absence of an explicit selection
starts with D union E. A known but disabled rule yields a successful empty
result. An explicit empty string is invalid. An empty list belongs to 3.6.2.

Show the following from the catalogue constraints and set operations.

- Distinct codes and distinct names, with full coverage of R, give inverse
  lookups. Disjoint token classes and reserved stems make parsing unambiguous.
  Every row belongs to exactly one family, so their disjoint union covers R.
- For each row, inclusion requires both a raw match and eligibility. Conversely
  every such row must appear once. Iterating unique rows in ascending ASCII
  code order gives deterministic output independent of input opt-in order.
- Since D and X are disjoint, explicit `DEFAULT` is unchanged for every E.
  Enlarging E can only add matching experimental rows to an explicit result.
  With E equal to X, `ALL` covers R. A future stable non-default row belongs to
  `ALL` but never enters D automatically. Test that counterexample with a
  synthetic catalogue or the same production membership predicate.

### Methods and proof boundary

Exhaust the finite relation in executable tests. There are 14 codes, 14 names,
eight families, two keywords and absence, each under 32 subsets. Require 1,248
comparisons, including empty results. Guard the counts and recompute them
deliberately on inventory changes. Use property tests for the open string
domain. The trusted inputs are the reviewed allocations and actual suite
lifecycle data. Compiler behaviour needs independent fixtures.

No Kani or Verus milestone is warranted for a fixed lookup table and one
membership decision per row. Concrete enumeration covers every valid pair.
Generated invalid strings give sampled evidence only. No unbounded sequence
algorithm is introduced. If a later revision requires such a guarantee, stop
and rescope around a production-linked Verus proof with an independent
specification and a named acceptance command. Existing `make verus` and
`make kani` sidecars prove no selector property. No assumptions, admissions,
trusted bodies or speculative solver scaffolding.

## Interfaces and dependencies

After approval, repeat the CodeGraph search for rule metadata, selection and
lifecycle consumers. Extend an equivalent pure interface if one exists.
Otherwise add `whitaker_common::rules` in `common/src/rules.rs` beside
`experimental`. Reuse the workspace test dependencies in `Cargo.toml` via
dev-dependencies where missing. Preserve the configuration package's Rust
1.89.0 boundary. Keep compiler, file, process, serialization and configuration
types out of the model. No new crate, adapter trait or production dependency.

Expose immutable catalogue rows with validated code, canonical name and
explicit default membership. Derive family from the stem and stage from
`experimental::EXPERIMENTAL_LINTS`. Propose a parsed `RuleSelector` with
fallible construction, a raw row predicate, and a pure expansion operation
taking an optional parsed selector and a borrowed `ExperimentalSelection`.
Return ordered unique rows. Keep absence separate from parsing. A future caller
can compose raw predicates before applying eligibility once. Reuse
`experimental::resolve` for opt-in names, including its unknown-name errors and
redundant promotion notices. Never feed codes into that validator.

Keep the production allocation in one place. Suite tests join on canonical
name, without introducing a common-to-suite dependency. Use
[refactoring](../complexity-antipatterns-and-refactoring-strategies.md) to
separate lookup, membership and eligibility. Avoid a branch per rule.

## Plan of work and milestone acceptance

Run the common gate sequence below at **each** milestone. Start with the
existing relevant tests. For each new contract, add the smallest failing test,
observe the intended mismatch, implement the minimum and rerun after cleanup. A
missing tool, build error or zero selected tests is insufficient red or green
evidence. For a new interface, first exercise a compiling, deliberately
incomplete implementation locally. Never commit that intermediate state.

### EP-M1 — Freeze rule identity and inventory

Add an independent literal allocation fixture under `common/tests/` and
`common/tests/rule_catalogue.rs`. Use `rstest` for every pair and invalid
catalogue examples. Check uniqueness before set conversion, reserved names,
code shape, stem derivation, exact inverse lookup, order, and default and stage
sets. Demonstrate that swapping two valid codes fails even with equal counts.
Add a suite-side comparison in `suite/tests/registration.rs` or its sibling
test module. Compare all descriptor names and stages both ways, reject
duplicate descriptors and verify every experimental name is covered. Keep the
existing pass identity and phase assertions.

Run `cargo test --locked -p whitaker-common --test rule_catalogue` and inspect
the registration cases in `make test`. Expect 14 distinct matches, nine
defaults and five experimental rows. Record the approved ledger, permanence,
promotion policy and stale examples in `docs/whitaker-cli-design.md`. Follow
the style guide for a linked architectural decision record (ADR) if approval
introduces a substantive lifecycle or compatibility decision. Preserve ADR
0014. This checkpoint supplies identity without selector evaluation.

### EP-M2 — Resolve one selector and prove coverage by enumeration

Add `common/tests/rule_selection.rs` and bind
`common/tests/features/rule_selection.feature` from that test target with
`rstest-bdd`. Use the [scenario guide](../rstest-bdd-users-guide.md) and
[fixture guide](../rust-testing-with-rstest-fixtures.md). Exercise the public
interface end to end, from token and names to ordered canonical results.

Build all subsets through `resolve`, compare `none()` and `all()` to their
named equivalents and check duplicates and reordered opt-ins. Derive expected
lists from the independent fixture, never from production predicates. Compare
exact lists with `pretty_assertions` and assert typed outcomes and cardinality
with `googletest`. Require every comparison in the verification plan.

Bind scenarios for implicit selection with one opt-in (ten), explicit `DEFAULT`
with all (nine), `ALL` with none and all (nine and fourteen), `DOC` with only
`DOC004` eligible among experiments (four), `PAN` with all (two), and `TEST` and
`TEST001` without opt-in (empty). Selecting `MAINT001` always returns the
stable rule. Reject `all`, `Doc001`, `D`, `DOC0`, `DOC999`, `PAN01`,
`DOC００１`, `DOC`, `PAN,DOC`, the empty string, `Module_max_lines` and
`complexity_bumpy_road`. Test an unknown opt-in name separately. Use `proptest`
over arbitrary strings and mutations of valid tokens against the literal
vocabulary. Preserve minimized failures.

Run `cargo test --locked -p whitaker-common --test rule_selection`. Confirm
that substituting `ALL` for `DEFAULT` fails with an eligible experiment,
restore and rerun. Document the pure interface and reuse by future selectors in
`docs/whitaker-dylint-suite-design.md`. This checkpoint ends at one token.

### EP-M3 — Check compiler behaviour and document the boundary

Use `make test` to check registration and the nested suite smoke test. Verify
opted-out declarations keep `#[allow]` quiet, and selected passes match their
descriptors, including early and pre-expansion phases. Keep the combined stable
late pass intact. Check a selected experimental name from EP-M2 against the
actual registration fixture with that same opt-in. Do not infer execution from
declarations or pretend the CLI accepts codes.

For independent compiler evidence reuse the ignored `integration_exclusion`
target in `crates/no_std_fs_operations/tests/`. Join the emitted native name to
`FS001` through the public catalogue in a test. Exercise late, resolved
high-level intermediate representation paths in the generated flat crate and
`guarded::reader` fixtures. Empty exclusions must produce a failing child and a
`no_std_fs_operations` diagnostic with a primary span on the offending
`std::fs` path in `src/lib.rs`. Assert file, line and highlighted columns
against the source, plus operation and capability-based help. The same usage
under matching crate or ancestor path exclusion must succeed with zero such
diagnostics. Assert the fixture contains the offending usage in both runs.
Retain the normalized `insta` diagnostic snapshot alongside semantic checks. No
automatic fix or new output format is promised. Review any snapshot drift
before accepting it. No CLI snapshot or new compile-fail framework is needed.

Run the host procedure below before and after the integration change.
Synchronize `docs/users-guide.md` and maintained translations on membership,
opt-in and which spellings work today. Correct the four-rule summary. Update
`docs/developers-guide.md` with allocation, retirement, test and reuse rules.
Use [the doctest guide](../rust-doctest-dry-guide.md) for a compiling example.
Record any representation constraints in the design. Only after all evidence
passes, mark 3.6.1 alone complete in `docs/roadmap.md`, rerun the gates on the
final candidate and reconcile this plan. Leave dependent tasks open.

## Concrete steps, validation and evidence

From the repository root in Bash, with the clean Git environment specified in
`AGENTS.md`, use this logging pattern for focused and full checks. Choose a
unique action for each attempt. Record revision, command, status, test counts
and log paths in the implementation pull request. Stop on failure.

```bash
set -euo pipefail
suffix="$(get-project)-$(git branch --show-current | tr / -)"
run_logged() {
    local action="$1"
    shift
    "$@" 2>&1 | tee "/tmp/$action-$suffix.out"
}
run_logged catalogue cargo test --locked -p whitaker-common --test rule_catalogue
```

For EP-M1 through EP-M3, delegate the following sequence to `scrutineer` once
per candidate. Inspect formatter changes before proceeding.

```bash
run_logged fmt make fmt
run_logged check-fmt make check-fmt
run_logged typecheck make typecheck
run_logged lint make lint
run_logged test make test
run_logged test-doc make test-doc
run_logged markdownlint make markdownlint
run_logged nixie make nixie
git diff --check
```

Require exit zero throughout. Formatting covers Rust, Markdown and Python. Type
checking runs locked workspace Cargo checks for all targets and features. Lint
covers docstrings, skills, Python, rustdoc, Clippy and Whitaker. Tests warm
builds before nextest, include separate core, driver and root passes, and omit
slow installer binaries by default. Doctests run separately. Markdown lint
includes spelling. Nixie validates diagrams. For this plan-only change run
formatting, format checking, Markdown lint and Nixie only.

### Host-only compiler evidence

On a prepared Dylint host follow the developers' guide for pinned tools, driver
and shared caches. Run sequentially with the logging helper above.

```bash
make dylint-env | tee "/tmp/driver-env-$suffix.out"
while IFS='=' read -r name value; do
    case "$name" in
        DYLINT_CLIPPY_REPO|DYLINT_DRIVER_PATH) export "$name=$value" ;;
        *) exit 1 ;;
    esac
done < "/tmp/driver-env-$suffix.out"
run_logged fetch make fetch
run_logged warm make warm-test-builds
run_logged exclusions env CARGO_NET_OFFLINE=true cargo test --frozen \
    -p no_std_fs_operations --test integration_exclusion -- --ignored
```

Import only the documented environment assignments from standard output. Keep
diagnostics separate if emitted. Require the ignored cases to run and the
parent harness to pass. Prepare any missing nested dependencies with matching
flags before timing. No downloads during tests or cold-build retries. No
owner-only host run or release is required. Record unavailable host evidence as
pending.

## Tolerances (exception triggers)

Proposed implementation ceilings count net additions minus deletions from the
approved starting commit, excluding all ExecPlans. Stage intended files, then
run `git diff --cached --numstat -M "$base" -- . ':!docs/execplans/**'` with
`base` set to that commit. Count whole files once by purpose, including
generated changes. No borrowing between categories.

- Code up to 1,600 lines. Allow 400 for catalogue and selection, 800 for
  fixtures, properties and behaviour, 250 for integration and 150 for splits.
  Count executable scripts, test data and snapshots here.
- Configuration up to 120 lines for dev-dependencies and lockfile, including
  40 lines of contingency.
- Documentation up to 500 lines for design, guides, translations and roadmap,
  including 150 for decision history.

Stop before exceeding a limit, changing a public spelling, adding production
dependencies, changing registration or broadening the approved task. Set status
to BLOCKED, record measurements, options and impacts in the decision log and
obtain explicit owner direction. Only the owner can approve this plan, the six
proposed allocations and these limits. The action “Approve the 3.6.1 ExecPlan
including its allocation table and tolerances” permits EP-M1 to begin. Silence
or a draft pull request grants no approval.

## Risks

Guide counts and illustrative examples can lag promotions. Fail on any
unexplained inventory mismatch. Never silently assign a new code. A family may
contain both stages. Test with unrelated opt-ins to expose leakage. An
apparently successful compiler run may load no pass. Check both the positive
diagnostic and the suppressed control.

## Idempotence and recovery

At each milestone compare the full diff and evidence against its stated
contract. Commit and push gated checkpoints following the repository CI marker
policy. Omit the marker at milestone completion. Keep work on the named branch.
If a check fails, preserve the log, repair the cause and repeat affected checks
sequentially. Revert published changes with `git revert <commit>` in reverse
dependency order, preserving unrelated work. Reopen the roadmap item if its
evidence no longer holds. Never reassign published codes. Reconcile any
published contract change with the owner.

## Progress

- [x] 2027-01-01 22:32 UTC — Confirmed task, clean session base and branch.
- [x] 2027-01-01 22:40 UTC — Incorporated inventory, fixture, domain and
  verification review into the draft.
- [ ] Owner approval.
- [ ] EP-M1 catalogue and registration parity.
- [ ] EP-M2 selection and exhaustive comparisons.
- [ ] EP-M3 compiler evidence, documentation and roadmap closure.

## Surprises & discoveries

The users' guide summary omits `brain_type` despite its own detailed entry. The
CLI example treats `MAINT001` as experimental despite its standard
registration. Correct both during implementation. CodeGraph supplied suite and
fixture locations through Wyvern, but workspace reindexing timed out. Reconfirm
symbols and inventory through CodeGraph before implementation.

## Decision log

- 2027-01-01 — Keep the eight proposed codes and extend coverage to the
  documented suite. Preserve native diagnostics. Use the existing lifecycle
  validator to avoid a second experimental policy.
- 2027-01-01 — [Ruff's selection guidance](https://docs.astral.sh/ruff/linter/)
  explains why upgrades can expand `ALL`. Follow Whitaker's explicit opt-in and
  curated default rules. Domain review separated raw membership from
  eligibility. Verification review added an independent oracle and every
  subset, including the distinction between absent and explicit defaults.

## Outcomes & retrospective

Planning only. The roadmap remains unchecked. No implementation, proof or
compiler result is claimed. Record actual counts, deviations, evidence and
lessons here as each milestone completes.

## Revision note

Initial draft incorporates specialist review and separates future flag handling
from the independently testable rule vocabulary.
