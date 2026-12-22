# Publish `whitaker` release artefacts with `cargo-binstall` metadata (3.5.3)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: APPROVED 2026-12-16. Implementation complete for `EP-M0` to `EP-M4` at
branch head `3-5-3-publish-whitaker-release-artefacts`. Hosted CI was green on
`5793ae7d0`; the post-assessment SemVer-validation repair is re-verified by the
same hosted workflows on the pushed repair head before merge. `INV-PUBLISHED`
remains a post-release obligation after the 0.4.0 release. The expert review is
applied; D-4, D-5, D-11 and the D-12 API break were accepted by the user on
2026-12-03, and pinned-binstall, naming, and workflow parity were verified on
2026-12-03.

Branch: `3-5-3-publish-whitaker-release-artefacts`

Roadmap item: 3.5.3 in `docs/roadmap.md` ("Publish `whitaker` release artefacts
with `cargo-binstall` metadata that mirror the existing installer packaging
flow"). Requires 3.5.1, 4.2.1, and 4.3.1, all of which are done.

## Purpose / big picture

Whitaker ships two user-facing executables. `whitaker-installer` is the legacy
installer. `whitaker` is the root command-line interface (CLI) that roadmap
item 3.5.1 added, and its `whitaker check` subcommand (3.5.2) is now the
default linting path. The design's headline workflow is:

```console
cargo binstall whitaker
whitaker check
```

`cargo binstall` (from the `cargo-binstall` project) installs a Rust binary by
downloading a prebuilt archive instead of compiling the crate. It downloads the
requested version's crate from crates.io and reads the
`[package.metadata.binstall]` table in that version's `Cargo.toml`. The table
holds templates: `pkg-url` says where the archive lives, and `bin-dir` says
where the binary sits inside it. Binstall fills their placeholders (`{name}`,
`{version}`, `{target}`, `{bin}`, `{binary-ext}`) by literal substitution.

Today the second half of that workflow works, but the first half does not do
what it says. The root `Cargo.toml` already carries a binstall table for
`whitaker`, and `whitaker` 0.3.0 is on crates.io, but no release has ever
published the archive that table names. The v0.3.0 GitHub release carries
`whitaker-installer-<target>-v0.3.0.{tgz,zip}` for five targets and no
`whitaker-*` archive. `cargo binstall whitaker` therefore requests a
`whitaker-x86_64-unknown-linux-gnu-v0.3.0.tgz` under the v0.3.0 release and
gets a 404. It then silently falls back to compiling the crate from source.
That costs several minutes of build time, and it is a hard failure for anyone
running binstall with `--disable-strategies compile`.

After this change, every `v<version>` release built by `release.yml` from 0.4.0
onwards also publishes, for each of the five supported targets, a
`whitaker-<target>-v<version>.tgz` archive (`.zip` on Windows) and its
`.sha256` sidecar. The `whitaker` archives use the same packager, runners,
glibc baseline, and verification gates as the installer's. The release workflow
publishes `whitaker-common`, `whitaker-installer`, and `whitaker` to crates.io
with one verified, re-runnable multi-package publish. A post-publication job
proves on Linux, macOS, and Windows that the following installs the released
archive's binary rather than building from source:

```console
cargo binstall --no-confirm --disable-strategies compile,quick-install whitaker@<version>
whitaker --version
```

Before any release exists, a new pull-request check runs the real
`cargo-binstall` against archives that the real packager produced, served from
a local HTTPS server, with the real binstall tables. A naming or layout
regression is caught before a tag is pushed.

Preserved behaviour:

- Every `whitaker-installer` asset name, archive layout, binstall table, and
  verification step stays the same.
- The installer binary is built exactly as today, by a `cargo build` that
  names only `whitaker-installer`, so its resolved feature set does not change.
- No user-facing command, flag, or diagnostic of either executable changes.

Deliberately changed behaviour:

- The release-only helper `whitaker-package-installer` gains a required
  `--package` argument naming the executable it packages. It also rejects a
  version string outside the SemVer character set.
- The public `whitaker_installer::installer_packaging` module is renamed and
  generalized. This is a source-breaking change to a published 0.x library, so
  it is recorded in the 0.4.0 migration guide.
- The root, installer, and common crates inherit their version from
  `[workspace.package]`.
- A failed crates.io publication can now be completed by re-running the job.

This item closes the "no `whitaker` GitHub release archives until 3.5.3"
limitation. That limitation is recorded in
`docs/adrs/adr-0012-whitaker-cli-boundary.md` (§Decision outcome and §Known
risks and limitations), in `docs/users-guide.md` (§The shortest path and §Root
CLI), and in `docs/publishing.md`.

## Definitions

- **Release artefact.** A file attached to a GitHub release, here an archive
  and its `.sha256` sidecar.
- **Release asset namespace.** The flat set of file names attached to one
  GitHub release. Two assets cannot share a name. The release workflow's
  re-dispatch path uses `gh release upload --clobber`, which silently replaces
  an asset of the same name.
- **Packager.** The release-only binary `whitaker-package-installer`
  (`installer/src/bin/package_installer_bin.rs`). It is a thin wrapper around
  the packaging library.
- **Supported target.** One of the five triples in `SUPPORTED_TARGETS`
  (`installer/src/artefact/target.rs:15`), validated by `TargetTriple`.
- **Release leg.** One matrix entry of the `build-installer` job in
  `.github/workflows/release.yml`, which builds one target on one native runner.
- **Lockstep version.** The rule in `docs/publishing.md` that
  `whitaker-common`, `whitaker-installer`, and `whitaker` share one version,
  and that the release tag is `v` followed by it.
- **First CLI-archive version.** The first version whose release carries
  `whitaker-*` archives: 0.4.0, the next release. A release below it is not
  expected to carry them.
- **Feature unification.** Cargo's resolver 2 merges the features that every
  package in one build command requests for a shared dependency. Building two
  packages together can therefore compile one of them differently from building
  it alone.

## Constraints

1. Implementation begins only after the user explicitly approves this plan.
2. `whitaker-installer` release behaviour must not change. This covers its
   asset names, its archive layout
   (`whitaker-installer-<target>-v<version>/whitaker-installer`, or `.exe`), its
   `[package.metadata.binstall]` table in `installer/Cargo.toml`, its checksum
   format, and every existing verification step. It also covers the resolved
   dependency feature set of the installer binary: the installer is built by a
   `cargo build` that names only `-p whitaker-installer`, never together with
   `-p whitaker`. On `main` at `6dfc244e` a combined build adds `clap` and
   `clap_builder` `env` and `string`, `num-traits` `default`, `serde_spanned`
   `default`, and `toml_edit` `serde` (`Artefacts and notes`). Archive bytes
   are not reproducible today (D-7), so the constraint is about names, layout,
   and feature set, not checksums. The `ci.yml` pin
   `WHITAKER_INSTALLER_VERSION` and the lint jobs that binstall it are out of
   scope.
3. The root binstall table stays identical to the installer's apart from the
   package name, as `tests/behaviour_binstall.rs` already pins. Binstall reads
   the table from the manifest of the version it resolves, so each release
   publishes its own table. The reason for keeping it identical is the
   mirroring requirement, not compatibility with 0.3.0. Changing it needs a
   `Decision log` entry and a matching change to `INV-NAME`.
4. Supported targets and runners are exactly those of `build-installer` today
   (`release.yml:30-39`). Adding or dropping a target is out of scope.
5. x86_64 Linux release binaries must not require a glibc symbol newer than
   `GLIBC_2.35` (ADR 0001; `docs/publishing.md`). The `whitaker` binary joins
   the existing `scripts/check_glibc_baseline.py` check.
6. No new runtime dependency. The authorized dev-dependency additions for the
   `whitaker-installer` package are `googletest` and `pretty_assertions`, both
   already declared in `[workspace.dependencies]`. Python scripts follow
   `docs/scripting-standards.md` (`uv run --script`, Python 3.13), with one
   restriction: every new script uses the standard library only
   (`dependencies = []`, `argparse`). Release-path siblings such as
   `scripts/generate_checksums.py` already do this, so a release never
   downloads a Python package. Every new or changed Python file must also pass
   Ruff 0.17.6 under the checked-in `ruff.toml`, which `make lint`
   (`lint-python`) and `make check-fmt` (`ruff format --check`) now enforce:
   numpy docstrings (`D`), annotations (`ANN`), 88 columns, no `assert` outside
   tests (`S101`), and at most five parameters (`PLR0913`, `PLR0917`).
7. Interfaces that may change, with every caller updated in the same commit
   and no compatibility shim:
   - The public `whitaker_installer::installer_packaging` module, its types,
     and its functions. It is renamed and generalized (D-12). The release
     must be 0.4.0, which the existing `docs/migrations/0.4.0.md` already
     targets, and the break is listed there.
   - The packager's command line, which is behind `release-tools` and
     excluded from `cargo install` and `cargo binstall`.
   - The `release-installer-dry-run` recipe's outputs.

   No other public API of `whitaker-installer` or `whitaker` changes.
8. Identifiers visible outside Rust keep their "installer" names: the
   packager binary `whitaker-package-installer`, the `build-installer` job, the
   `installer-<target>` workflow artefact, and the `release-installer-dry-run`
   target. Their documentation is widened. A tracked issue owns the renames
   (D-2).
9. No file under `docs/execplans/` other than this one may be edited;
   completed plans are historical. Accepted ADR decisions are not rewritten.
   ADR 0012 gains an entry in its existing `## Implementation note` section.
10. Code files stay under 400 lines (`AGENTS.md`). Renamed test modules that
    would grow past the limit are split.
11. Tests do not mutate the process environment (`AGENTS.md` §Testing).
12. Every Rust module begins with a `//!` comment, and every function carries
    a `///` comment. Every `assert!`-family call carries a diagnostic message.
    Python definitions carry numpy-style docstrings (the `interrogate` gate
    inside `make lint`).
13. Nothing in implementation pushes a tag, creates a release, or publishes a
    crate. Release-time behaviour is evidenced by contract tests, harness runs
    of the new scripts, the Makefile dry run, local multi-package packaging,
    and the local binstall check. The first real evidence of the
    post-publication job for `whitaker` arrives with the 0.4.0 release (see
    `Risks`).

## Tolerances (exception triggers)

Comparison base: `git merge-base origin/main HEAD` at the start of
implementation (expected `6dfc244e`, the `main` this branch was rebased onto on
2026-12-03, unless `main` advances again). This ExecPlan file is excluded from
every count. Count with rename detection, so a moved file counts only its
edited lines:

```sh
base=$(git merge-base origin/main HEAD)
git diff -M --numstat "$base"..HEAD -- . ':(exclude)docs/execplans/**'
```

Classification uses a whole-file rule:

- Code: `*.rs`, `*.py`, `*.sh`, `*.feature`, `Makefile`, and
  `.github/workflows/*.yml`. The workflow additions are mostly embedded shell,
  so the whole file counts as code.
- Configuration: `Cargo.toml` files, `Cargo.lock`, and `.config/nextest.toml`.
- Documentation: `*.md` outside `docs/execplans/`.

Limits measure net lines (additions minus deletions) per category and are
enforced independently:

- Files: more than 40 changed non-ExecPlan files.
- Code: more than 2,200 net lines.
- Configuration: more than 60 net lines.
- Documentation: more than 500 net lines.
- Interface: any public API change beyond Constraint 7; any change to a
  user-facing command or flag of `whitaker` or `whitaker-installer`; or any
  change to either binstall table.
- Dependencies: any dependency beyond Constraint 6.
- Architecture: building the installer together with `whitaker`, using a
  separate packager for `whitaker`, changing the target matrix, or changing
  asset names.
- CI cost: the `windows-compat` job's wall time growing by more than 10
  minutes, or `linux-full`'s by more than 8 minutes, against the median of the
  three most recent green `main` runs. The new `verify-binstall-local` job is
  limited to 30 minutes by `timeout-minutes`.
- Iterations: a gate still failing after three fix attempts for the same
  cause.
- Time: a milestone taking more than one working day of elapsed effort.
- Ambiguity: any point where `docs/whitaker-cli-design.md`, ADR 0012, and
  this plan disagree in a way that changes behaviour.

Budget survey. The estimate traces each affected file. Production Rust (two new
modules, the renamed packaging module, and the packager CLI) comes to about 220
lines. Rust tests (unit, behaviour-driven, property, packager CLI, and root
naming and namespace) come to about 600. Three standard-library Python scripts
(`release_assets.py`, `publish_crates.py`, and `verify_binstall_local.py`) come
to about 450, and their contract and harness tests to about 450. Workflow and
Makefile changes come to about 250. That totals roughly 1,970, leaving about
10% contingency inside 2,200. Configuration is three `version.workspace` lines
and two dev-dependency lines. Documentation covers nine files at about 350
lines.

Budget escalation (2026-12-18, review round 02): the measured rename-aware diff
against `335b0a8a4` (excluding this ExecPlan) is 76 files and 5,903 net code
lines, above the 40-file and 2,200-line limits. The review added verification
scope and required splitting four over-400 files into sibling modules; the
escalation is recorded in `Artefacts and notes`. Configuration (+4) and
documentation (+291) remain within their limits, and no changed code file
exceeds 400 lines.

Historical evidence.

- `4-2-1-add-cargo-binstall-metadata.md` set 10 files and finished at 9, with
  no revision.
- `4-3-1-release-workflow-for-whitaker-installer.md` set 15 files and 800 net
  lines and records no revision. Later work grew that workflow considerably
  outside the plan.
- `3-5-1-root-whitaker-binary.md` broke its 70-file budget and raised its
  net-line ceiling to 7,000 (D-12). It finished at 186 files and +13,009/−1,222.
- `3-5-2-whitaker-check-as-the-default-linting-path.md` set 30 files and
  2,500 net lines for code. It finished at 73 files and 9,001 net lines after
  five review rounds.

In both overruns most of the growth was test and verification scope added
during review, which is missed scope, not production code. This plan therefore
states the full verification scope before approval, and the expert review that
preceded approval has already been folded in (D-13). A later review round that
adds obligations must re-estimate against these limits and escalate before
breaching them.

## Risks

- Risk (retired 2026-12-03): `cargo-binstall` 1.16.6 (the version CI pins)
  might lack `--root-certificates` or treat a synthesized manifest differently
  from 1.22.0. The verification run on 2026-12-03 showed 1.16.6 installing
  every case over local HTTPS, so the local check uses the same pin as
  `verify-binstall`.
- Risk: the first real proof that `cargo binstall whitaker` resolves a
  published archive arrives only with the 0.4.0 tag, after merge. Severity:
  medium. Likelihood: low. Mitigation: the local HTTPS check runs the real
  binstall against the real tables and the real packager output, and checks the
  exact URL binstall requests. The remaining difference is the URL origin and
  GitHub's asset hosting, which the installer's identical, already verified
  pattern covers. Roadmap 3.5.3 is marked done with `INV-PUBLISHED` stated as
  post-release evidence.
- Risk: today's partial-release policy is fail-closed rather than partial.
  At the base, `release-compatibility` downloaded the x86_64 installer artefact
  only when the whole `build-installer` matrix succeeded (`release.yml:253`),
  so a failed leg normally failed compatibility. Review round 02 found the
  exception: when both build matrices failed, compatibility downloaded nothing,
  took its old early-skip path, and succeeded, while `check-complete` accepted
  wholly absent targets and let `publish` upload the surviving legs. Severity:
  medium. Likelihood: low. Mitigation (2026-12-18): `release-compatibility` now
  starts with `Require successful build matrices`, which exits 1 unless both
  producer matrices report success, and the `publish` condition requires both
  producer results and compatibility to be `success`. Assessment
  `3-5-3-20261219-03` closed the remaining route: `publish`'s build-artefact
  downloads no longer use `continue-on-error`, and `check-complete` requires
  all five supported targets (the dry run passes `--host-target`). The silent
  early skip is gone. The guards, downloads, and target requirement are pinned
  by `release_fail_closed_contract_test.py` and `release_assets_test.py`;
  `REQ-ARCHIVES` and `docs/publishing.md` state this behaviour. The earlier
  follow-up issue for the download condition is superseded by this repair.
- Risk: a crates.io publication fails part-way. Severity: high. Likelihood:
  low. Mitigation: `scripts/publish_crates.py` (D-4) skips every package whose
  version is already in the registry. It then publishes the remainder with one
  `cargo publish -p … -p …`, which packages and verifies every named crate
  against a local staging registry before uploading any. A re-run therefore
  completes a partial publication.
- Risk: the root crate's full verification has so far happened only at
  publish time (`make package-root-cli` uses `--no-verify`). Severity: medium.
  Likelihood: medium. Mitigation: D-11 makes pull requests run a verified
  multi-package `cargo package` for the three crates.
- Risk: the `whitaker` release build lengthens each release leg and the
  Windows dry run. Severity: low. Likelihood: high. Mitigation: the CI-cost
  tolerance. Record leg and job durations before and after in
  `Artefacts and notes`.
- Risk: the `tests/workflows` suite is opt-in and never runs in CI, so a
  structural guard placed there is not a guard. Severity: medium. Likelihood:
  medium. Mitigation: every new invariant is pinned in
  `tests/workflow_contracts`, which `make test-workflow-contracts` runs in
  `linux-full`. Existing `tests/workflows` files are updated only to stay
  correct.

## Progress

- [x] (2026-11-27T22:10Z) Branch renamed and Lody session titled.
- [x] (2026-11-27T22:30Z) Wyvern reconnaissance of the release workflow,
  root CLI and design, and test and verification infrastructure.
- [x] (2026-11-27T22:40Z) crates.io and GitHub release state confirmed;
  binstall HTTPS feasibility probe and negative control run with 1.22.0.
- [x] (2026-11-27T23:00Z) Initial draft written and committed.
- [x] (2026-11-28T00:10Z) Community-of-experts design review run as four
  independent reviewers. Feature unification confirmed locally with
  `cargo tree`. Findings applied (D-13).
- [x] (2026-12-03T02:20Z) User accepted D-4, D-5, D-11, and the D-12 API
  break.
- [x] (2026-12-03T02:25Z) Branch rebased onto `main` at `6dfc244e`; release
  surfaces (`release.yml`, `verify-binstall.yml`, packaging code, installer
  manifest, `check-release-published.sh`) unchanged since `755c1f2c`. Feature
  unification re-measured on the new tree.
- [x] (2026-12-03T02:45Z) Verification of pinned `cargo-binstall` 1.16.6,
  artefact naming, and release-workflow parity (`Artefacts and notes`).
  Discharges `EP-M0` question 1 and the `AXIOM-BINSTALL-*` observations.
- [x] (2026-12-16) Plan approved; implementation authorized. Branch rebased
  onto `main` at `9df74365` (12 commits ahead of the `6dfc244e` inspection
  base). None of those commits changes the packaging modules, the binstall
  tables, or the release-job structure the plan cites; they repin the shared
  actions, route `cargo-binstall` through the shared `install-binstall` action,
  and move `ortho_config` to 0.12.
- [x] (2026-12-16) `EP-M0` remainder. `cargo run -p whitaker -- --version`
  prints `whitaker 0.3.0` on the pinned nightly, so the release comparison
  `whitaker <version>` is correct. The timed multi-package `cargo package` is
  deferred to the committed tree (`EP-M2`), because `cargo package` refuses a
  dirty working tree and the implementation edits are in flight.
- [x] (2026-12-18) `EP-M1` the packaging library and packager package either
  executable. Code, focused packaging tests (38/38), and the installer snapshot
  pass.
- [x] (2026-12-16) `EP-M2` code and `EP-M3` code written, with
  `make test-workflow-contracts` green (1,188 passed, including the new
  `release_assets_test`, `publish_crates_test`, `verify_binstall_local_test`,
  and `release_cli_artefacts_contract_test` refusal cases). `make check-fmt`,
  `make markdownlint` (including `make spelling`), and `make interrogate`
  (100%) pass.
- [x] (2026-12-16) Focused Rust tests pass: installer behaviour 17/17,
  packaging 38/38, `release_version`/`release_binary` 25/25, root naming
  (including the 256-case proptest) and `behaviour_binstall` 10/10, installer
  lib 949/950. The one lib failure is
  `clippy_snapshot::tests::installs_a_bundle_named_by_a_relative_path`, which
  trips its "must not climb six levels" guard only because the run used a deep
  `CARGO_TARGET_DIR`; it is unrelated to this change and passes in the
  repository's own `target/`. `behaviour_binstall` needed the same inherited
  version read as the workflow (D-3a).
- [x] (2026-12-16) `make test-doc` for `whitaker-installer` (124 doctests),
  and a real `cargo clippy --all-targets --all-features -D warnings` pass,
  which found and drove fixes for `doc_markdown`, `missing_const_for_fn`, and
  `shadow_reuse`.
- [x] (2026-12-16) `verify_binstall_local.py` run end-to-end locally against
  real packager output and the real `cargo-binstall`: both packages install at
  0.3.0 and 0.4.0-rc.1 with matching hashes, and the negative control passes.
- [x] (2026-12-16) Implementation committed and pushed
  (`d2f37e8d9`, `742de5f01`, `4a356e474`). Hosted CI on the branch drives the
  remaining gates (`linux-full`'s spelling/lint/test/doc, `windows-compat`),
  hand-off to `pr-babysitting`.
- [x] (2026-12-17) Hosted `verify-binstall-local`, all four
  `verify-binstall-manifest` cells (ubuntu + macOS, both packages), and
  `Kani and Verus` are green on the pushed head. A `shadow_unrelated` Clippy
  denial in `tests/behaviour_binstall.rs` (the closure `package` shadowing the
  outer binding) failed `linux-full`'s `Lint`; fixed by renaming the closure
  binding.
- [x] (2026-12-18) Hosted `linux-full`'s Clippy and `windows-compat`'s
  dry-run failures repaired: the test helpers avoid `expect` outside `#[test]`
  and the other Clippy findings, and `release_assets.py` reads
  `ZipInfo.filename` for `.zip` members. The `verify_binstall_local.py` Low
  Cohesion and file length findings were cleared by splitting it into the CLI
  script plus `verify_binstall_artefacts.py` and `verify_binstall_server.py`,
  and the flagged Rust test cases now group their inputs in case structs.
- [x] (2026-12-18) Rebased onto `335b0a8a4` and pushed head `4c2e1ff36`. Hosted
  `verify-binstall*`, `Kani and Verus`, `coverage-check`, and the CodeScene
  check are green; `linux-full`'s `Lint` found one further Clippy issue,
  `unnecessary_wraps` on `params_from_fixture`, now repaired.
- [x] (2026-12-18) Hosted `linux-full` on `0b8500df0` passed `Lint`;
  `test-workflow-contracts` then failed collecting `release_assets_test.py`
  because `release_assets.py`'s `@dataclass(frozen=True)` looks its module up in
  `sys.modules` while `_load_release_assets` had not registered it. The loader
  now registers the module before `exec_module`, matching the
  `nextest_split_benchmark` test loader.
- [x] (2026-12-18) Hosted `linux-full`, `windows-compat`, `coverage-check`, the
  CodeScene check, `Kani and Verus`, and all `verify-binstall*` jobs are green
  on head `53c585e82`. CodeRabbit's pre-merge Developer Documentation check
  found the retroactive edit of ADR-0012's §Decision outcome and the stale
  `EP-M1` progress item; the decision text is restored and the 2026-12-16
  implementation note remains the addendum.
- [x] (2026-12-18) Review round 02 findings repaired and validated locally:
  fail-closed producer guard; strict single-member archive checker; all-ten
  process packager cases; all-five-target local binstall packaging; real
  dependency manifest namespace prefixes with four separate 256-case
  version-class properties; `workflow_dispatch` `verify` input; and all
  over-400 code files split. The manual seeded-fault runs are explicitly
  revised to permanent rejection tests in `Artefacts and notes`. Local
  validation on this repair: `make check-fmt`, `make markdownlint`,
  `make test-workflow-contracts` (1,205 passed), focused Ruff checks, and the
  Python contract suites pass; root `release_naming_properties` 10/10 and
  `nextest_slow_filter` 28/28 pass. The real local binstall check also passed
  offline against freshly packaged archives for both packages and both versions
  across all five targets (including Windows `.zip`/`.exe`), as did its
  all-target negative control. Installer packaging behaviour tests pass 15/15
  (all ten package/target cases plus the trimmed packaging cases). Focused
  Clippy (`--all-features -- -D warnings`) passes for
  `release_naming_properties`, `nextest_slow_filter`,
  `behaviour_release_packaging_cli`, and `behaviour_packaging_cli`; local
  `cs check` reports 10.00 on every changed/new code file; hosted CI follows in
  the next entry.
- [x] (2026-12-19) Hosted `linux-full` on `1e6f6cad7` failed `lint-whitaker`:
  `bumpy_road_function` flagged `fixed_versions_render_expected_names`. The
  fixed-version assertions were split into small helpers; focused Whitaker
  (`-p whitaker --test release_naming_properties --all-features`), focused
  Clippy (`--all-features -- -D warnings`), and the `release_naming_properties`
  tests (10/10) pass on the repair.
- [x] (2026-12-19) Hosted CI on `6035c4491` is green: `linux-full` 17m53s,
  `windows-compat` 1h45m58s, `coverage-check` 49m17s, `Kani and Verus` SUCCESS,
  `verify-binstall-local` 2m03s (run 50425204206), and CodeScene SUCCESS.
- [x] (2026-12-19) Assessment `3-5-3-20261219-03` findings repaired:
  `check-complete` requires all five targets by default and accepts
  `--host-target HOST_TRIPLE` for the dry run; `publish` no longer tolerates
  build-artefact download errors and no longer warns on missing targets;
  build-metadata versions are rejected at every release boundary; the negative
  control requires the selected archive's 200, exit 94, and the corrupted
  `absent-dir` path; and the plan's remaining manual seeded-fault statements
  now point to the permanent rejection tests. Local validation: focused
  workflow contracts 92 passed; full `make test-workflow-contracts` 1,219
  passed; `make check-fmt`, `make lint-python`, `make markdownlint`,
  `make interrogate` (100%), and `actionlint` pass; real local binstall
  positive and negative controls pass for both packages at `0.3.0` and
  `0.4.0-rc.1` across all five targets; local `cs check` reports 10.00 on every
  changed/new Python file.
- [x] (2026-12-19) Hosted CI on `8d17bcd08` is green: `linux-full`,
  `windows-compat`, `coverage-check`, `Kani and Verus`, `Verify binstall`
  (`verify-binstall-local` plus the manifest jobs), CodeScene, and Gecko all
  succeed; `mergeStateStatus` is CLEAN.
- [x] (2026-12-19) Assessment `3-5-3-20261219-04` findings repaired:
  manifest-version tests use controlled fixtures or an independently parsed
  workspace version instead of the live `0.3.0` literal; the negative control
  requires the complete `absent-dir/<binary>[.exe]` path and rejects separated
  fragments; the local job and verifier deduplicate versions so a workspace at
  `0.4.0-rc.1` installs once; the release build leg requires a `v`-prefixed
  tag. Local validation: focused workflow contracts 47 passed; full
  `make test-workflow-contracts` 1,223 passed; `make fmt`, `make check-fmt`,
  `make lint-python`, `make markdownlint`, `make interrogate` (100%), and
  `actionlint` pass; the real all-target negative control passes with the
  complete-path check; local `cs check` reports 10.00 on every changed Python
  file.
- [x] (2026-12-19) Hosted CI on `0086f3916` is green: `linux-full` 17m17s,
  `windows-compat` 1h9m27s, `coverage-check` 41m12s, `Kani and Verus`,
  `Verify binstall` (`verify-binstall-local` plus the four manifest jobs),
  CodeScene, and Gecko all succeed; `mergeStateStatus` is CLEAN.
- [x] (2026-12-19) Assessment `3-5-3-20261219-05` findings repaired:
  `verify_binstall_local_test.py` is split into it and
  `verify_binstall_runner_test.py` (263 and 178 lines); the EP-M3 focused
  commands and acceptance text now distinguish host-only dry-run verification
  from the all-target, two-version CI check. Local validation: focused workflow
  contracts 47 passed; full `make test-workflow-contracts` 1,223 passed;
  `make fmt`, `make check-fmt`, `make lint-python`, `make markdownlint`,
  `make interrogate` (100%), and `actionlint` pass; local `cs check` reports
  10.00 on both split test files.
- [x] (2026-12-20) Formal review repairs (CodeRabbit reviews `6424986229`,
  `6424992575`, `6424997855`; Codex review `6424940735`) addressed all 55
  inline findings and the three pre-merge warnings in CodeRabbit summary
  `7229836696`. Changes include historical-tag script checkouts using
  `github.sha`; `ReleaseBinary` freed of CLI and binstall concerns with a
  CLI-only `PackageArg` and `binstall_metadata::release_for`; a compile-pass
  and compile-fail UI fixture for `ReleasePackagingError`'s `#[non_exhaustive]`
  contract; `cap_std`/`camino` filesystem access throughout packaging and
  tests; assertion messages and function docs on all added test/helper code;
  structural pattern matching and `pathlib` archive-path handling in Python;
  streaming and missing-member handling in binstall extraction; request
  recording before body streaming; stronger SemVer, registry, selector, and
  producer-guard tests; split `release_cli_selectors_test.py`; and a split
  Cargo stub for CodeScene. Local validation: `make check-fmt`, `make lint`
  (interrogate 100%, Ruff, rustdoc, Clippy, Whitaker Dylint suite),
  `make lint-python`, `make test-workflow-contracts` (1,242 passed),
  `make test-doc`, focused `release_packaging_error_is_non_exhaustive` UI test
  (1/1), installer release/archive lib tests (76/76), installer behaviour and
  packager CLI tests (43/43), and root `release_naming_properties` (11/11) all
  pass; local `cs check` reports 10.00 on every changed code file. A full
  `make test` run reached the background command's 2-hour limit during its
  compile-contract warmup under the shared compiler-admission queue; the
  affected suites were run directly. Hosted CI follows in the next entry.
- [x] (2026-12-20) Follow-up repairs for the formal-review confirmations and
  the hosted `windows-compat` failure: `release_packaging_archive_tests.rs`
  gates its `cap_std` imports with `#[cfg(unix)]`; `docs/migrations/0.4.0.md`
  separates the historical and current examples and constructs a valid
  `TargetTriple`; `release_version.rs` gives `is_admissible` an imperative
  summary; `release_version_tests.rs` gives `prop_assert_eq!` a diagnostic;
  `tests/release_naming_properties.rs` states the exact generator bounds and
  character sets; `docs/publishing.md` and `docs/developers-guide.md` align the
  dry-run prerequisites with the Makefile (`CARGO`, `awk`, `jq`, `mktemp`,
  `rustc`, `uv`; empty-or-absent `RELEASE_DIST_DIR`); and
  `tests/workflow_contracts/release_assets_test.py` pins that agreement. Local
  validation: `make lint` (interrogate 100%, Ruff, rustdoc, Clippy, Whitaker
  Dylint suite), `make check-fmt`, `make markdownlint` (including spelling),
  `make lint-python`, focused installer release/archive lib tests 76/76, root
  `release_naming_properties` 11/11, and
  `tests/workflow_contracts/release_assets_test.py` 28 passed; host dry run and
  pinned `cargo-binstall` 1.16.6 positive and negative controls pass; local
  `cs check` reports 10.00 on every changed code file. Assessment-06 evidence
  records and standalone packaging time are in `Artefacts and notes`. Hosted CI
  follows on the pushed head.
- [x] (2026-12-20) Follow-ups from resolved review threads: removed the ambient
  `output.archive_path.exists()` check in `release_packaging_archive_tests.rs`;
  made the `tests/release_naming_properties.rs` generator summaries complete
  single-line imperative sentences; replaced dictionary class patterns with
  mapping patterns in `verify_binstall_artefacts.py` and added focused
  missing-table, scalar, and recursive-override rendering tests; and validated
  SemVer pre-release identifiers in `release_asset_versions.py` with positive
  and negative tests including `1.0.0-.` and `1.0.0-01`. Local validation:
  focused workflow contracts 40 passed and full `make test-workflow-contracts`
  1,254 passed; installer `release_packaging` lib tests 38/38; root
  `release_naming_properties` 11/11; `make lint`, `make check-fmt` pass; local
  `cs check` reports 10.00 on changed code files. Hosted CI follows on the
  pushed head.
- [x] (2026-12-20) Assessment `3-5-3-20261220-07` found that `parse_semver`
  accepted malformed SemVer core and build metadata, so `cli-archives-expected`
  could exit 0 with `expected=false` for invalid versions such as `0.3.00` and
  `0.3.0+!`. `parse_semver` now requires ASCII core numbers without leading
  zeroes and validates nonempty dot-separated build identifiers before
  excluding build metadata from precedence; the tests cover malformed core,
  Unicode digits, empty, invalid, and multiple-plus build metadata, valid
  numeric build metadata, and the CLI exit-1 path for malformed below-floor
  versions. Local validation: focused version tests 40 passed,
  `make test-workflow-contracts` 1,271 passed, `make check-fmt`, `make lint`,
  `make markdownlint`, `make nixie`, `make test-doc`, and `cs check` 10.00 on
  changed code files. Hosted CI re-verifies the pushed repair head.
- [x] Hosted CI green on `5793ae7d0` (CI run 50582691308: `linux-full`,
  `windows-compat`, `coverage-check`; Proofs run 50582691358; Verify binstall
  run 50582691397; CodeScene; Gecko); the post-assessment repair head is
  re-verified through the same hosted workflows before merge.
- [ ] Merge (owned by `pr-babysitting`).
- [x] (2026-12-16) `EP-M4` documentation, migration guide, ADR note, and
  roadmap closure written; follow-up issues #745–#748 opened and linked from
  the design document (#747 later closed as superseded by the fail-closed
  repair).

## Surprises & discoveries

- Observation: the root package already carries binstall metadata, and
  `whitaker` 0.3.0 was published to crates.io by hand on 2026-11-16.
  `release.yml` publishes only `whitaker-common` and `whitaker-installer`.
  Evidence: `Cargo.toml:135-142`; the crates.io API reports `max_version` 0.3.0
  for `whitaker`; `release.yml:520-527`. Impact: 3.5.3 is about producing the
  archives and automating the publication, not about writing metadata.
- Observation: the v0.3.0 release exists but has no `whitaker-*` asset.
  Evidence: `gh release view v0.3.0 --json assets`. Impact: release-level
  probes cannot tell "not yet expected" from "missing". The first CLI-archive
  version decides this (D-6).
- Observation: `cargo-binstall` refuses plain `http://` package URLs
  (`reqwest` `BadScheme`). It accepts `https://127.0.0.1` with a self-signed
  certificate passed through `--root-certificates`. Evidence: planning probe,
  `Artefacts and notes`. Impact: the local end-to-end check uses HTTPS.
- Observation: building `-p whitaker-installer -p whitaker` together changes
  the installer's dependency features. Evidence:
  `cargo tree --offline -e features` run with and without `-p whitaker`
  (`Artefacts and notes`). Impact: separate build commands (Constraint 2, D-1).
- Observation: `installer_packaging` and `dependency_packaging` duplicate the
  tar and zip writers. Only the dependency copy uses
  `tar::HeaderMode::Deterministic` and a fixed zip timestamp. Evidence:
  `installer/src/installer_packaging.rs:230-276`,
  `installer/src/dependency_packaging.rs:150-192`. Impact: D-7.
- Observation: `verify-binstall-manifest` reads the version with
  `sed … | head -n 1`. On the root `Cargo.toml` that finds the
  `[workspace.package]` version before `[package]`. Evidence:
  `verify-binstall.yml:185`, `Cargo.toml:15` and `:91`. Impact: D-3a makes the
  two values one, and the job reads it through
  `release_assets.py manifest-version`.
- Observation: the `4-2-1` and `4-3-1` plans diverged from what shipped
  (literal `.tgz` instead of `{archive-format}`, native ARM runners, later
  gates), and record none of it. Impact: this plan describes the current
  workflow from source, not from those plans.

- Observation: the BDD feature renames two Gherkin `Given`/`When` phrasings
  (for example "a fake installer binary exists" and "a fake binary exists"),
  and stacking `#[given]` attributes on one function is not an established
  pattern in this repository. Each phrase is its own step function delegating
  to a shared helper, so the macro's generated wrappers stay one per function.
- Observation: running the real `cargo-binstall` locally against packager
  output exposed two further defects, both invisible to the unit tests. First,
  binstall strips SemVer build metadata, so `whitaker@0.4.0-rc.1+b.5` requests
  `...-v0.4.0-rc.1.tgz` and 404s; the pre-release case is now `0.4.0-rc.1`
  (hyphen only), which binstall preserves. Second, binstall refuses to
  overwrite an installed binary (`os error 17`), so the check now gives each
  version its own install root and synthesized manifest; sharing one root
  across versions collided. After both fixes the local positive run installs
  both packages at `0.3.0` and `0.4.0-rc.1` with matching hashes, and the
  negative control passes.
- Observation: the hosted `verify-binstall-local` job failed on its first run
  because `verify_dist` required all five targets' archives, but the job
  packages only the host target (cross-target archives cannot be built on one
  Linux runner). That intermediate fix narrowed the job to the host triple.
  Review round 02 (finding 2) showed this contradicted the plan's all-target
  requirement: the check now packages the host-built bytes under all five
  target triples and runs the real binstall against every one, so the Windows
  `.zip` override and `.exe` member are exercised before release without
  executing cross-target binaries. The check still accepts `--target` for
  focused runs, but the job passes none and uses the default set.
- Observation: a second real Clippy pass caught `shadow_reuse` on the
  `let params = ReleasePackageParams { binary, ..params };` test pattern (three
  sites). The fix threads `binary` into `params_from_fixture` instead of
  shadowing. `shadow_reuse` is a Cargo.toml `deny`, invisible to `rustc` and to
  the tests themselves, so only Clippy reports it — the `make test` green state
  did not imply a green `make lint`.
- Observation: `clippy -D warnings` caught five findings in
  `release_version.rs` that a read-through missed: three `doc_markdown`
  backtick cases (`SemVer`) and two `missing_const_for_fn` cases
  (`is_admissible`, `disallowed_reason`). All fixed. This is exactly why the
  local Clippy gate matters; it was green after the fix.
- Observation: the first hosted `linux-full` on `76efb9b72` failed at its
  `Lint` step, which runs rustdoc and Clippy with warnings denied. The
  CodeScene-refactor commit (`35aaccd94`) is the likely cause; the local
  `make lint-clippy` run reproduces it to name the exact lint, because the
  hosted job log is only downloadable once the whole CI run (still running
  `windows-compat`) completes. `Lint` is a required gate via `linux-full`.
- Observation: CodeScene advisory findings were reduced but not eliminated.
  Refactors removed the duplication in `behaviour_packaging_cli.rs` (merged
  into one `rstest` table) and `release_packaging_tests.rs` (merged
  `binary_filename_*`), and the `render` argument count in
  `release_naming_properties.rs`. The remainder are accepted trade-offs, not
  metric-gamed: the "Excess Number of Function Arguments" rows are `rstest`
  case functions whose five `#[case]` parameters *are* the test table, "String
  Heavy Function Arguments" measures test-module ratios over package, target,
  and version names (the domain is strings), and `verify_binstall_local.py`'s
  length/low-cohesion is the single-file `uv run --script` shape the existing
  994-line `nextest_split_benchmark.py` shares. CodeScene is advisory here; the
  required checks are `linux-full` and `windows-compat`.
- Observation: CodeScene's *delta* review flags health on changed files. The
  required checks are only `linux-full` and `windows-compat`
  (`main-required-checks` ruleset), so CodeScene is advisory. The substantive
  finding, `run_case` complexity 11 in `verify_binstall_local.py`, was
  refactored into `_check_negative_control` and `_check_positive_case`, and
  `release_assets.py`'s `check_complete`/`manifest_version` were split
  (`_verified_for_target`, `_require_inherited_version`,
  `_resolve_ancestor_version`). Remaining are advisory: single-file length and
  low cohesion on the standalone scripts (the same shape as the existing
  994-line `nextest_split_benchmark.py`), and test-fixture duplication in test
  modules that assert distinct facts on purpose.
- Observation: `scripts/publish_crates.py --dry-run` was run against the real
  crates.io API: `whitaker@0.3.0` reports "all … published" (skipped) and an
  unpublished `0.99.99` reports the exact `cargo publish --locked -p whitaker`
  it would run. This exercises the real registry query and User-Agent path that
  the offline harness stubs, not only the unit tests.
- Observation: `verify_binstall_local.py` was 927 lines and
  `release_assets.py` 620, above the 400-line guidance in `AGENTS.md`. The
  earlier position was that standalone `uv run --script` entry points could not
  easily split their shebang-bearing entry file. Review round 02 rejected that
  and required every changed code file under 400 lines. Both scripts and the
  other over-limit files were split into entry points plus standard-library
  sibling modules: `release_assets.py` (198) with `release_asset_layout.py`
  (364) and `release_asset_versions.py` (232); `verify_binstall_local.py` (235)
  with `verify_binstall_runner.py` (307) alongside the existing
  `verify_binstall_artefacts.py` and `verify_binstall_server.py`;
  `tests/release_naming_properties.rs` (284) with
  `tests/release_naming_support/mod.rs` (249);
  `tests/workflow_contracts/release_assets_test.py` (297) with
  `release_archive_members_test.py` (150) and `release_asset_versions_test.py`
  (189); and the process-level packager cases in
  `installer/tests/behaviour_release_packaging_cli.rs` (287). No changed code
  file now exceeds 400 lines (measured 2026-12-19).
- Observation: assessment `3-5-3-20261219-05` found
  `tests/workflow_contracts/verify_binstall_local_test.py` at 402 lines after
  the assessment-04 additions. It is split into `verify_binstall_local_test.py`
  (263) and `verify_binstall_runner_test.py` (178), restoring the
  under-400-line invariant. The same assessment found the EP-M3 focused
  commands passed no `--target` to the verifier after a host-only dry run, and
  the acceptance text attributed both versions to that dry run; both now
  distinguish the host-only dry run from the CI all-target, two-version
  packaging.
- Observation: the first compile of the focused test set surfaced four Rust
  errors the reviewer's eye missed: two missing `ReleaseBinary` arguments and
  one dropped-temporary borrow in `release_packaging_tests.rs`, and a missing
  lifetime on `pkg_url_for` in `release_naming_properties.rs` (both branches
  borrow from `facts`). After the fixes,
  `cargo nextest run -p whitaker-installer --lib --all-features` reports
  949/950, and the installer behaviour tests 17/17. The single lib failure is
  `clippy_snapshot::tests::installs_a_bundle_named_by_a_relative_path`, which
  asserts a relative path does not climb six levels; the run used
  `CARGO_TARGET_DIR=/tmp/whitaker-353-target`, deep enough to climb eight, so
  the failure is the target directory's depth, not this change. It passes in
  the worktree's own `target/`. Evidence: the assertion text and the scratch
  path. Impact: none for the milestone, but the clean signal wants the default
  target.
- Observation: `ruff format` 0.17.6 (the pinned formatter) rewrites a bare
  `except (A, B):` to the invalid `except A, B:` in a `.py` file. `make fmt`
  therefore corrupts any file that uses the bare tuple form, and
  `make check-fmt` then passes because the corrupt result is what the formatter
  wants; only importing the module reveals the syntax error. The
  `except (A, B) as e:` form is left alone. `verify_binstall_local.py` now uses
  two separate `except` clauses, so the file survives `make fmt`. Evidence: a
  three-line reproducer, `ruff format` versus `ruff format --check`, and
  `python3 -m py_compile` before and after `make fmt`. Impact: any new script
  must use the `as`-bound tuple form or separate clauses, and every script edit
  should be followed by `py_compile`.
- Observation: `scripts/verify_binstall_local.py` reached the built tree with
  its `except (BrokenPipeError, ConnectionResetError):` written as
  `except BrokenPipeError, ConnectionResetError:`, which is a Python 3 syntax
  error. It compiled cleanly under a later `py_compile` after the fix, so the
  corruption happened in an intermediate edit, not in the initial write. The
  lesson: after every script edit, run `python3 -m py_compile` on it, not only
  the pytest suite (which imports the module and would also have caught it, but
  only once the full suite ran). Impact: a broken script would fail the
  `verify-binstall-local` job on its first pull request.
- Observation: a member manifest cannot derive its own inherited version. When
  the package sets `version.workspace = true` and carries no version of its own,
  `release_assets.py manifest-version installer/Cargo.toml` initially failed,
  because the member has no `[workspace.package]` table; the version lives in
  the workspace root. `manifest_version` now walks parent directories for the
  nearest manifest that declares the workspace version, which is how a normal
  checkout resolves it, and the workflow's installer cell reads it that way.
  Evidence: the smoke test of the script's shebang against the real manifests.
  Impact: without the fix, `verify-binstall-manifest`'s `whitaker-installer`
  cell would fail on every pull request.
- Observation: the shared `target/` build lock in this worktree is held for
  long stretches by the editor's `rust-analyzer` `cargo check --workspace`, and
  the shared compile-admission pool stayed saturated (three to four hundred
  queued compiler groups) through the session. A warm-tree `cargo test` in the
  shared `target/` therefore spent most of its time waiting for that lock. The
  milestone Rust gates were run in an isolated `CARGO_TARGET_DIR` under `/tmp`
  so verification did not depend on the editor's check finishing; the cost is
  one from-scratch build. Evidence: `build-limits-status` and
  `lsof target/debug/.cargo-lock` during the run. Impact: Rust gate wall time,
  not correctness.
- Observation: hosted `linux-full` on `2fdddbdb2` failed at `lint-clippy` with
  15 findings in `tests/release_naming_properties.rs`: `clippy::expect_used` in
  the free helpers `manifest_facts`, `pairs` and `version_free_prefix`
  (`allow-expect-in-tests` recognizes `#[test]`/`#[cfg(test)]` scopes, not
  module-scope integration-test helpers), plus `filter_map_next`,
  `shadow_unrelated` on the `pre` binding, `needless_borrow` and
  `map_unwrap_or`. The helpers now use `let-else` panics and `find_map`, the
  closure binding is renamed, and the borrow and suffix handling are fixed;
  `#[test]` functions keep their `expect` calls. Impact: the earlier
  `#[expect(no_expect_outside_tests)]` annotations on two helpers were removed
  because no helper still calls `expect`.
- Observation: hosted `windows-compat` on `2fdddbdb2` failed in
  `make release-installer-dry-run` at `scripts/release_assets.py`
  `check_archive` with
  `AttributeError: 'ZipInfo' object has no attribute 'name'`. `TarInfo` exposes
  `.name`, but `ZipInfo` exposes `.filename`, and no test had passed a `.zip` to
  `check_archive`. `member_path` now branches on the member type, and two
  tests cover the zip path directly and through `check_archive`.
- Observation: the CodeScene delta check failed on `verify_binstall_local.py`
  (low cohesion, file length, new-code health 8.28) and on advisory test
  findings. Splitting the 989-line script into the CLI script plus
  `verify_binstall_artefacts.py` (naming and manifest rewriting) and
  `verify_binstall_server.py` (TLS server and request log) raised all three
  modules to 10.00. Grouping rstest case parameters into named case structs,
  making `packaging_fixture` carry the parsed `TargetTriple`, typing
  `has_tgz_suffix` on `&Path`, and reducing string-typed helper parameters
  raised all four flagged test files to 10.00 as well. The result is genuine
  decomposition, not a threshold override; `.codescene/code-health-rules.json`
  is unchanged.

## Decision log

- D-1. Decision: build and package `whitaker` inside the existing
  `build-installer` release leg, in steps that follow the installer's unchanged
  steps. The leg runs `cargo build --locked -p whitaker-installer` first and
  packages the installer, then runs `cargo build --locked -p whitaker` and
  packages the CLI. Both archives go into `dist/` and upload as the leg's single
  `installer-<target>` artefact. Rationale: this mirrors the installer flow on
  the same runner, toolchain, packager, checksum step, and glibc check.
  Separate commands keep the installer's feature set unchanged (Constraint 2),
  and the second build reuses most of the first's compiled dependencies. The
  alternative was a separate `build-whitaker` job. It duplicates about 100
  lines of YAML, doubles runner start-up, and protects nothing, because the
  compatibility job now guards both build matrices explicitly and `publish`
  requires both producers and compatibility to succeed (`Risks`; repair of
  2026-12-18). Separate per-package workflow artefacts were also considered and
  rejected for the same reason. Date/Author: 2026-11-28, plan author, revised
  after review.
- D-2. Decision: keep the identifiers visible outside Rust (Constraint 8)
  and widen their documentation. Open a tracked GitHub issue in `EP-M4` that
  owns their renames, linked from the design document. Rust-internal names are
  renamed now (D-12). Rationale: renaming the packager binary, job, artefact,
  and Makefile target touches release, CI, harness, and documentation files for
  no behaviour gain. Roadmap 3.9.3 covers user-facing installer-first
  references and does not clearly own internal tooling names, so an explicit
  issue is needed to keep the renames from being lost. Date/Author: 2026-11-28,
  plan author, revised after review.
- D-3. Decision: the executable is a closed enum,
  `ReleaseBinary { Whitaker, WhitakerInstaller }`, in a new module
  `whitaker_installer::release_binary`. It provides `ALL`, `package_name()`,
  `bin_name()`, and a conversion to `binstall_metadata::BinstallRelease`. The
  packager exposes it as a required `--package <whitaker|whitaker-installer>`
  (`clap::ValueEnum`; `clap` is already an unconditional library dependency,
  `installer/Cargo.toml:80`). Rationale: a closed set makes the asset namespace
  finite and checkable, and catches typos at parse time. A separate module gives
  `binstall_metadata` and the packaging module one shared identity without a
  dependency cycle. Keeping `bin_name()` apart from `package_name()` lets tests
  compare each against the real `[package].name` and `[[bin]].name`. A required
  argument avoids a silent default that would mislabel an archive. The rejected
  alternative was a free-form `--name` string. Date/Author: 2026-11-28, plan
  author, revised after review.
- D-3a. Decision: make lockstep structural. `Cargo.toml` (root `[package]`),
  `installer/Cargo.toml`, and `common/Cargo.toml` set
  `version.workspace = true`. The release checks that the tag equals the
  version of each of the three packages, read through `cargo metadata`.
  Rationale: a structural rule cannot drift, and `cli/Cargo.toml` already
  inherits. The planned standalone version-check script is dropped. The
  `[workspace.dependencies]` path entries still name a version, and Cargo
  rejects a mismatch at resolution. Date/Author: 2026-11-28, plan author, from
  review.
- D-4. Decision: `release.yml` publishes `whitaker-common`,
  `whitaker-installer`, and `whitaker` through `scripts/publish_crates.py`. The
  script queries crates.io for each `<name>/<version>`: HTTP 200 means
  published and is skipped; 404 means unpublished; anything else fails. It then
  runs one `cargo publish --locked -p <each unpublished>`, under the existing
  `CARGO_REGISTRY_TOKEN` gate. Rationale: binstall reads `whitaker@<version>`
  from crates.io, so an archive without the matching crate version is
  unreachable, and the installer flow being mirrored already publishes its
  crate. Multi-package publication (stable since Cargo 1.90; the pinned nightly
  is 1.98) verifies all named packages before uploading any. Skipping published
  versions makes the step safe to re-run. This is an outward-facing change that
  takes effect on the next tag, so it is called out for approval. The
  alternative was to keep the manual root publication in `docs/publishing.md`.
  That leaves a window in which archives exist that binstall cannot see.
  Date/Author: 2026-11-28, plan author; accepted by the user 2026-12-03.
- D-5. Decision: do not backfill v0.3.0. The first release carrying
  `whitaker-*` archives is 0.4.0. Rationale: the only automated route is a
  re-dispatch, which rebuilds and `--clobber`s every published v0.3.0 asset,
  changing the bytes under existing checksums. A non-clobbering backfill needs
  either a new "upload missing assets only" mode, or binaries for five targets
  built by hand from the v0.3.0 tag; macOS and Windows cannot be built on this
  host. 0.4.0 is the next release, so the value of a backfill is small. Users
  of 0.3.0 keep the documented source-build fallback. The user may override
  this at approval, in which case the backfill becomes an explicitly authorized
  post-merge action with its own plan. Date/Author: 2026-11-28, plan author,
  rationale corrected after review.
- D-6. Decision: the first CLI-archive version, 0.4.0, is a named constant in
  one place, `scripts/release_assets.py`, exposed as the
  `cli-archives-expected VERSION` subcommand. Both binstall verification jobs
  ask it before handling `whitaker`. Below 0.4.0 they skip with a notice. At or
  above it, a missing `whitaker` archive fails the job. Rationale: a skip
  whenever the asset is absent would hide every future incomplete release,
  which is the regression these jobs exist to catch. A version floor allows
  only the known historical gap. Date/Author: 2026-11-28, plan author, revised
  after review.
- D-7. Decision: do not merge the duplicated tar and zip writers, and do not
  change the installer archives' header mode, in this item. Open a follow-up
  issue. Rationale: merging would change installer archive bytes (header mode
  and timestamps), which is a separate behaviour change. The new `whitaker`
  archives use the installer writer, so the two executables' archives stay
  identical in construction. Date/Author: 2026-11-27, plan author.
- D-8. Decision: no Verus proof and no Kani harness. Verification uses:
  exhaustive tables over the finite package-by-target domain; a prefix-freeness
  check that, through the lemma `L-PREFIX`, settles collision-freedom for every
  version; `proptest` over versions with an independent oracle; archive
  integration tests through the real packager; harness tests of the new
  scripts; and an end-to-end check against the real `cargo-binstall`. The
  reasoning is in `Verification plan` §Formal verification decision.
  Date/Author: 2026-11-28, plan author, rationale corrected after review.
- D-9. Decision: record the release-artefact design in a new "Release
  artefacts" subsection of `docs/whitaker-cli-design.md` §Compatibility and
  migration, and add an entry to ADR 0012's existing `## Implementation note`
  section. No new ADR. Rationale: the decisions apply ADR 0012 and the 4.2.1
  and 4.3.1 patterns. The documentation style guide reserves ADRs for decisions
  of their own, and D-4 extends the order already documented in
  `docs/publishing.md:173-175`. Date/Author: 2026-11-28, plan author, confirmed
  by review.
- D-10. Decision: versions are a validated newtype, `ReleaseVersion`. It can
  only be built through `TryFrom<&str>`, which accepts a non-empty string over
  ASCII alphanumerics, `.`, `-`, and `+`. The naming functions and parameters
  take `&ReleaseVersion`, so no unchecked version reaches a path. Rationale:
  the version is interpolated into an output path and an archive member path.
  This character set contains every SemVer 2.0.0 string and excludes path
  separators and whitespace. A version such as `..` is still admissible, but it
  is harmless, because every name puts a package and target prefix before it
  and a separator never follows it. The rejected alternatives were a free
  validation function, which callers could forget, and the `semver` crate,
  which is not a dependency of `whitaker-installer`. Date/Author: 2026-11-28,
  plan author, revised after review.
- D-11. Decision: change `make package-root-cli` from
  `cargo package -p whitaker --no-verify` plus `patch.crates-io` overrides to
  one verified
  `cargo package --locked -p whitaker-common -p whitaker-installer -p whitaker`.
  Multi-package packaging resolves the siblings through a local staging
  registry. Rationale: this is the same verification `cargo publish` performs
  at release time, moved to pull requests, so a packaging failure in the root
  crate cannot first appear during a release. The cost is a verified build of
  three packaged crates in `linux-full`, bounded by the CI-cost tolerance. If
  the tolerance is breached, fall back to running it only on pull requests that
  touch a manifest or `src/`, and record the decision. Date/Author: 2026-11-28,
  plan author, from review; accepted by the user 2026-12-03.
- D-12. Decision: rename the Rust packaging surface now, in the same commit
  that changes every caller:
  - the module `installer_packaging` becomes `release_packaging`;
  - `InstallerPackageParams` becomes `ReleasePackageParams`;
  - `InstallerPackageOutput` becomes `ReleasePackageOutput`;
  - `InstallerPackagingError` becomes `ReleasePackagingError`, now
    `#[non_exhaustive]`;
  - `package_installer` becomes `package_release_binary`.

  Rationale: every call site is already edited to pass `ReleaseBinary`, and the
  API break is already forced into 0.4.0. One break with precise names is
  better than two. `#[non_exhaustive]` lets later variants arrive without
  another break. The packager binary keeps its name (D-2). Date/Author:
  2026-11-28, plan author, from review.
- D-13. Decision: review disposition. Four independent reviewers covered
  structure and contracts, failure modes and a pre-mortem, alternatives and
  viability, and verification and cost.
  - Accepted and applied: separate builds; structural lockstep including
    `whitaker-common`; a re-runnable multi-package publication; a version
    floor in place of "skip if absent"; `cargo metadata` version reads;
    standard-library-only scripts; `ReleaseBinary` in its own module with
    `bin_name()`; `ReleaseVersion`; renamed Rust items and
    `#[non_exhaustive]`.
  - Also accepted and applied: an oracle that takes `{name}`, `{bin}`, and
    override keys from the manifests; `L-PREFIX` in place of the incorrect
    "shared version" argument; non-vacuity mechanisms that work in proptest
    and Hypothesis; and globs extracted from `release.yml` and checked in
    Python.
  - Further applied: harness tests for the new release scripts; a per-target
    completeness gate in `publish`; an end-to-end check that asserts requested
    paths and binary hashes and installs a pre-release version; a Linux-only,
    path-narrowed, time-limited local job; a separate post-publication CLI
    job; `--version` output comparison; root-level placement of the
    root-manifest tests; and the full `[[bin]]` and `[features]` copy in
    synthesized manifests.
  - Considered and rejected: a v0.3.0 backfill (D-5); renaming the externally
    visible identifiers now (D-2); `cargo-dist`, which is a migration rather
    than a mirror and would change asset names and the glibc and
    dependency-binary gates; one combined archive holding both binaries,
    which breaks Constraint 2; and dropping the local HTTPS check in favour of
    a real pre-release tag, which would need a mutating release action per
    change and would give no pull-request-time signal.
  - Deferred to follow-up issues: the `--clobber` re-dispatch semantics and
    the writer deduplication (D-7). The fail-closed download condition was
    implemented in the 2026-12-18 review repair instead.

  Date/Author: 2026-11-28, plan author.
- D-14. Decision: review round 02 reconciliation (2026-12-18). Release
  publication is fail-closed by an explicit producer-result guard in
  `release-compatibility` and both producer-result checks in `publish`; the
  local binstall job packages both packages and both versions under all five
  targets and runs the default all-target check; `check_archive` requires
  exactly one regular-file member and rejects extra tar entries and ZIP
  symlinks; the namespace oracle derives dependency prefixes from the real
  embedded manifest without hard-coded names; `workflow_dispatch` exposes the
  same `verify` input as `workflow_call`; and the real-binstall pre-release
  case is hyphen-only `0.4.0-rc.1` because binstall strips build metadata, with
  `+` rendering covered by the naming property. The manual seeded-fault
  obligations are revised to the permanent rejection tests recorded in
  `Artefacts and notes`. Date/Author: 2026-12-18, implementation agent from
  assessment `3-5-3-20261218-02`.
- D-15. Decision: assessment `3-5-3-20261219-03` reconciliation (2026-12-19).
  `check-complete` requires all five supported targets by default and exposes
  `--host-target` as the dry run's host-only mode; `publish`'s build-artefact
  downloads fail closed; build-metadata (`+`) versions are rejected at the
  release boundary (build leg, publish tag check, `check-complete`,
  `publish_crates.py`, the local verifier, and the dry run) because binstall
  strips them; and `--negative-control` requires the selected archive's 200,
  exit 94, and failure output naming the corrupted `bin-dir`. The plan's
  remaining manual seeded-fault statements now refer to the revised permanent
  rejection tests. Date/Author: 2026-12-19, implementation agent from assessment
  `3-5-3-20261219-03`.
- D-16. Decision: assessment `3-5-3-20261219-04` reconciliation (2026-12-19).
  Version-sensitive tests use controlled manifests or an independently parsed
  workspace version; the negative control requires the complete corrupted
  `absent-dir/<binary>[.exe]` path; the local job and verifier deduplicate
  versions so a pre-release workspace version is checked once; and the build
  leg independently requires a `v`-prefixed tag before building. Date/Author:
  2026-12-19, implementation agent from assessment `3-5-3-20261219-04`.
- D-17. Decision: assessment `3-5-3-20261219-05` reconciliation (2026-12-19).
  `verify_binstall_local_test.py` is split into it and
  `verify_binstall_runner_test.py` so both stay under 400 lines; the EP-M3
  focused commands pass `--target "$host_target"` and the acceptance text
  distinguishes the host-only dry-run check from the all-target, two-version
  `verify-binstall-local` CI job. Date/Author: 2026-12-19, implementation agent
  from assessment `3-5-3-20261219-05`.
- D-18. Decision: formal-review pre-merge reconciliation (2026-12-19).
  The Domain Architecture warning's boundary separation supersedes the
  CLI/metadata placement in D-3: `ReleaseBinary` no longer derives
  `clap::ValueEnum` or exposes `binstall_release()`, the packager binary owns
  its CLI-only `PackageArg` value enum, and `binstall_metadata::release_for`
  translates a `ReleaseBinary`, version, and target into `BinstallRelease`. The
  compile-time warning is addressed by trybuild compile-fail and pass fixtures
  for the `ReleasePackagingError` non-exhaustive contract and the public
  release modules; the Developer Documentation warning is addressed by
  documenting `openssl`, `cargo-binstall`, and `RELEASE_DIST_DIR` in the
  developers' guide. The formal review's 52 inline findings and Codex's three
  were then reconciled in the same repair: `release_packaging` takes
  `camino::Utf8PathBuf` paths and uses `cap_std::fs_utf8::Dir` capabilities;
  the binstall oracle reads each target's effective `pkg-url` and `bin-dir`
  overrides with independent top-level fallbacks; the compatibility-selector
  contract classifies selectors and expands `${package}` against the dependency
  manifest; the producer, tag-prefix, and build-metadata guards execute against
  stubbed inputs; and documentation, assertion diagnostics, and missing-member
  error paths were completed. Date/Author: 2026-12-19, implementation agent
  from CodeRabbit formal-review pre-merge checks and inline findings.
- D-19. Decision: waive two historical evidence requirements (2026-12-22):
  that each new test was seen to fail for its intended reason before
  implementation, and that the installer naming snapshots were committed
  separately before the refactor (`EP-M1`). Rationale: neither record can be
  created after the fact without rewriting history. The replay of 2026-12-21
  shows that all five snapshots match the original packaging API, and that the
  suites fail against the base. No functional defect is open. The waiver covers
  this evidence only; `INV-PUBLISHED` is still verified on Linux, macOS and
  Windows after the 0.4.0 release. Date/Author: 2026-12-22, SRE desk lead, to
  whom the user delegated the decision.

## Outcomes & retrospective

Complete (2026-12-20).

Delivered:

- The packager packages either executable (`EP-M1`), with the `release_binary`
  and `release_version` modules and the `release_packaging` rename.
- The release pipeline builds, checks, and publishes both executables and all
  three crates (`EP-M2`).
- binstall resolution is verified before publication (local HTTPS check with a
  negative control) and wired after publication (`EP-M3`).
- Documentation, the migration guide, the ADR note, the roadmap closure, and
  four follow-up issues (#745–#748) (`EP-M4`).

Verification (final repair head):

- `make fmt`, `make check-fmt`, `make markdownlint` (including spelling),
  `make nixie`, `make interrogate` (100%), `make lint` (Ruff, rustdoc, Clippy,
  Whitaker Dylint suite), `make test-doc`, and `make test-workflow-contracts`
  (1,271 passed) pass; focused version tests pass 40; installer
  `release_packaging` lib tests pass 38/38 and root `release_naming_properties`
  passes 11/11 in the default nextest profile; local `cs check` reports 10.00
  on changed code files.
- The final-head host dry run created both `.tgz` archives and sidecars,
  `release_assets.py` reported
  `complete (1 target(s), 2 archive(s), 2 checksum(s))`, and
  `whitaker --version` printed `whitaker 0.3.0`; the pinned `cargo-binstall`
  1.16.6 positive and negative-control verifier runs both exited 0.
- Hosted CI was green on `5793ae7d0`: CI run 50582691308 (`linux-full` 18m35s,
  `windows-compat` 1h29m13s, `coverage-check` 41m35s), Proofs run 50582691358
  (`Kani and Verus`), Verify binstall run 50582691397 (`verify-binstall-local`
  and four manifest jobs), CodeScene, and Gecko; `mergeStateStatus` was CLEAN.
  The post-assessment SemVer-validation repair is re-verified by the same
  hosted workflows on the pushed repair head before merge.

Retrospective observations:

- The `manifest-version` bug (a member cannot read its inherited version from
  its own file) was caught by smoke-testing the script's own shebang against
  the real manifests, not by a unit test. Running each new script once against
  the real tree, as the workflow will, is worth doing before the gates.
- Shared-host contention, not the candidate, dominates the Rust gate wall time
  (see `Surprises & discoveries`). Verification in an isolated target directory
  decouples the milestone from the editor's language-server builds.
- An earlier full `make test` run reached the two-hour background command
  limit in `warm-test-builds` while nested trybuild fixtures waited for
  compiler slots. A later run got past `warm-test-builds` (21 passed, 4,028
  tests started across 135 binaries) and reached the two-hour limit at
  4,013/4,028 reported cases with no failures observed; the last
  compile-fixture cases remained. The affected suites were run directly, hosted
  `coverage-check` runs `make coverage` under the default profile, and
  `windows-compat` runs `make test NEXTEST_PROFILE=ci`. The full uninstrumented
  default-profile `make test` was not completed locally.

Remaining: `INV-PUBLISHED` verification stays post-release after the 0.4.0
release; merge is owned by `pr-babysitting`.

## Context and orientation

Inspected base revision: `6dfc244e5a2e0c94b42edfa0f0ae4a8e96feb452` (`main`,
"Chore(deps): Bump the minor-and-patch group with 2 updates (#708)"). The plan
was first drafted against `755c1f2c`. Between the two, `release.yml`,
`verify-binstall.yml`, the packaging modules, `installer/Cargo.toml`, and
`scripts/check-release-published.sh` did not change. The root package gained a
`cargo_metadata` dependency, `common` gained `cap-std` and `fs2`, and Ruff
became a lint and format gate. Line numbers below refer to `6dfc244e`; relocate
symbols with `rg -n '<symbol>'`.

### Packages and executables

- Root package `whitaker` (`Cargo.toml:89-142`):
  - Its version is the literal `0.3.0`, and `[workspace.package]` also says
    `0.3.0` (`Cargo.toml:15`).
  - It has one binary, `whitaker`, from `src/main.rs`, with
    `autobins = false`.
  - It depends on the `whitaker-installer` library, `ortho_config` 0.11, and
    `cargo_metadata`, and carries binstall metadata at `Cargo.toml:135-142`.
  - It is published on crates.io as 0.3.0.
- `whitaker-installer` (`installer/Cargo.toml`):
  - Its version is the literal `0.3.0`.
  - It has the user binary `whitaker-installer` and four release-only helper
    binaries behind `required-features = ["release-tools"]`, among them the
    packager `whitaker-package-installer`.
  - Its binstall metadata is at `installer/Cargo.toml:121-128`.
  - Its self dev-dependency enables `test-support` and `release-tools`, so
    `CARGO_BIN_EXE_whitaker-package-installer` is available to its
    integration tests (`installer/tests/behaviour_packaging_cli.rs:54`).
- `whitaker-common` (`common/Cargo.toml`) has the literal version `0.3.0`.
- `whitaker-cli` (`cli/`) is `publish = false`, inherits the workspace
  version, and is not involved.

Both binstall tables are identical apart from the package name:

```toml
[package.metadata.binstall]
pkg-url = "https://github.com/leynos/whitaker/releases/download/v{version}/{name}-{target}-v{version}.tgz"
bin-dir = "{name}-{target}-v{version}/{bin}{binary-ext}"
pkg-fmt = "tgz"

[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]
pkg-url = "https://github.com/leynos/whitaker/releases/download/v{version}/{name}-{target}-v{version}.zip"
pkg-fmt = "zip"
```

### Packaging code

- `installer/src/installer_packaging.rs` (public module, `lib.rs:56`):
  - `CRATE_NAME` (line 31) is hard-coded to `"whitaker-installer"`.
  - Types: `ArchiveFormat`, `InstallerPackageParams` (whose `version` is a
    `Version`, an unvalidated `String` newtype from `installer/src/version.rs`),
    `InstallerPackageOutput`, and `InstallerPackagingError` (`Io`,
    `BinaryNotFound`, and `Zip`; not `#[non_exhaustive]`).
  - Pure naming functions: `archive_filename` (98), `inner_dir_name` (127),
    `binary_filename` (151), and `archive_format` (179).
  - The orchestrator `package_installer` (198), and the private writers
    `create_tgz_archive` (230) and `create_zip_archive` (253). The tgz writer
    uses `sparse(false)` so binstall sees a regular file.
  - Tests live in `installer_packaging_tests.rs` (329 lines) and
    `archive_entry_type_tests.rs`.
- `installer/src/bin/package_installer_bin.rs`. The packager CLI takes
  `--crate-version`, `--target`, `--binary-path`, and `--output-dir`, and prints
  `Created <path>`. Its tests are inline (lines 87-181), including a
  missing-argument table (lines 130-131) and `Cli` literals (lines 145 and 166).
- `installer/src/binstall_metadata.rs` (public) holds:
  - the template constants;
  - `BinstallRelease { package_name: &str, version: &str, target: &str }`;
  - `expand_pkg_url_for` and `expand_bin_dir_for`, plus the two-argument
    forms that hard-code `"whitaker-installer"` (lines 65-67 and 114-116);
  - the test-support loaders `load_cargo_toml_from` and
    `extract_binstall_table`.
- `installer/src/dependency_packaging.rs` re-exports only `ArchiveFormat` and
  `TargetTriple` from `installer_packaging` (line 16), and has its own naming
  and writers. It is not otherwise changed (D-7).
- Other references to update: `installer/tests/behaviour_installer_release.rs`
  and its feature file, `installer/tests/behaviour_packaging_cli.rs:241-252`,
  `tests/workflows/cargo_locked_stubs.py:47`,
  `tests/workflows/test_rolling_release_workflow.py:75-100`,
  `docs/whitaker-dylint-suite-design.md:1971`, and `docs/developers-guide.md`.
  Find any others with
  `rg -n 'installer_packaging|InstallerPackage|package_installer\b'`.

### Release workflow (`.github/workflows/release.yml`)

Triggers are `push` of `v*` tags and `workflow_dispatch` with a `tag` input.

- `build-installer` (lines 21-125): a five-target matrix on native runners.
  Each leg:
  - reads the installer version with `cargo metadata | jq`;
  - runs `cargo build -p whitaker-installer --release --target`;
  - builds the packager and packages into `dist/`;
  - checks the glibc baseline on x86_64 Linux;
  - runs `scripts/generate_checksums.py dist/`;
  - uploads the artefact `installer-<target>`.
- `build-dependency-binaries` (127-223) packages the Dylint tools.
- `release-compatibility` (225-309) runs only when the x86_64 artefacts were
  downloaded, and that download is conditioned on the whole matrix result. It
  extracts the archives, requires exactly one installer archive, checks glibc,
  and runs `--version`.
- `clippy-snapshot` (311-346).
- `publish` (348-527):
  - checks that the tag matches the installer version only (374-392);
  - downloads `installer-*` and `dependency-binaries-*`;
  - refuses an empty release and warns on missing targets;
  - uploads `dist/*.{tgz,zip,bundle,sha256,md}`, with `--clobber` on a
    re-run;
  - runs `cargo publish -p whitaker-common` and then `-p whitaker-installer`
    in one `set -e` block.
- `verify-binstall` (529-545) calls `.github/workflows/verify-binstall.yml`.
- `verify-published-bootstrap` (547-587).

`.github/workflows/verify-binstall.yml` has two jobs:

- `verify-binstall` runs after publication on three operating systems. It
  installs `whitaker-installer@<tag>` with `cargo-binstall` 1.16.6, with
  compile and quick-install disabled, then runs the bootstrap checks and uploads
  `installed-bootstrap-${{ matrix.os }}`.
- `verify-binstall-manifest` runs on pull requests that touch the metadata,
  on Linux and macOS, using `--manifest-path installer/Cargo.toml`.
  `scripts/check-release-published.sh` skips it when the release is absent.
  Neither job sets up Rust or `uv`.

`ci.yml` runs `make test-workflow-contracts`, `make package-root-cli`, and
`make publish-check` in `linux-full`, and `make install-smoke` and
`make release-installer-dry-run` in `windows-compat`. The dry run
(`Makefile:843-904`; `package-root-cli` is at `Makefile:952-955`) builds and
packages the installer for the host triple and checks that an archive and a
checksum exist.

### Tests and gates

- Rust test tools:
  - `rstest` 0.28 and `rstest-bdd` 0.6, with feature files under
    `installer/tests/features/`, including `installer_release.feature` and
    `binstall_metadata.feature`;
  - `proptest` 1 and `insta` 1;
  - `googletest` 0.14.3 and `pretty_assertions` 1.4.1, workspace
    dependencies already used by the root package and not yet by
    `whitaker-installer`.

  The root test `tests/behaviour_binstall.rs` checks the root table against the
  constants. New `installer/tests/*` binaries run under the nextest `default`
  profile, the coverage filter, and `ci`; the default profile skips only
  `behaviour_cli`, `behaviour_toolchain`, and examples.
- Python tests live in `tests/workflow_contracts/*_test.py`, run by
  `make test-workflow-contracts` in `linux-full` with `pytest`, `pyyaml`,
  `ruamel.yaml`, and `hypothesis`. Shared helpers:
  - `ubicloud_workflow_support.py` provides `load_workflow`, `load_job`, and
    `steps_by_name`;
  - `release_script_harness.py` runs real scripts under PATH stubs, records
    `calls.log`, and uses `FAKE_*` toggles.

  The release-relevant contract tests are `release_binstall_contract_test.py`,
  `check_release_published_test.py`, `root_package_contract_test.py`, and
  `helper_binaries_feature_test.py`.
- Gates:
  - `make check-fmt`;
  - `make lint`, which covers interrogate, skill manifests, rustdoc, Clippy,
    and the Whitaker suite;
  - `make test`, which runs nextest (CI uses `NEXTEST_PROFILE=ci`);
  - `make test-doc` and `make test-workflow-contracts`;
  - `make markdownlint`, which includes `make spelling`, and `make nixie`.

  Verus and Kani targets exist (`make verus`, `make kani`), but this plan adds
  no proofs (D-8).

### Signposts

Documentation:

- `docs/whitaker-cli-design.md`: §Public CLI surface, §`whitaker check`, and
  §Compatibility and migration.
- `docs/adrs/adr-0012-whitaker-cli-boundary.md`, and
  `docs/adrs/adr-0001-prebuilt-dylint-library-distribution.md` for the glibc
  baseline.
- `docs/publishing.md`, `docs/users-guide.md`, and `docs/migrations/0.4.0.md`.
- `docs/developers-guide.md`: helper binaries and `verify-binstall`.
- `docs/whitaker-dylint-suite-design.md`.
- `docs/rust-testing-with-rstest-fixtures.md`, `docs/rstest-bdd-users-guide.md`,
  `docs/rust-doctest-dry-guide.md`, and
  `docs/complexity-antipatterns-and-refactoring-strategies.md`.
- `docs/scripting-standards.md` and `docs/documentation-style-guide.md`.

`docs/whitaker-clone-detector-design.md` has no bearing on this item.

Skills: `rust-router`, then:

- `rust-unit-testing` for fixtures, tables, and `googletest`;
- `proptest`, `rust-types-and-apis` for the newtype and enum, and
  `rust-errors` for the renamed error;
- `domain-cli-and-daemons` for the packager CLI, and `nextest`;
- `python-testing` and `hypothesis` for the script tests;
- `pr-creation` and `commit-message`.

Use `codegraph-mcp` or `leta` for call-site discovery.

## Conformance basis

Upstream artefacts, at revision `755c1f2c`:

- `CLI-DESIGN`: `docs/whitaker-cli-design.md`.
  - §Public CLI surface: the root package owns the real executable, and
    `whitaker-installer` remains functional.
  - §`whitaker check`: the workflow is `cargo binstall whitaker`, then
    `whitaker check`.
  - §Compatibility and migration, step 1: copy the working binstall metadata
    pattern from `whitaker-installer` onto `whitaker`.
- `ADR-0012`: `docs/adrs/adr-0012-whitaker-cli-boundary.md`, accepted
  2026-10-17. §Decision outcome says GitHub release archives for the root
  executable are not published until 3.5.3, and §Known risks and limitations
  lists their absence.
- `ADR-0001`: the glibc 2.35 baseline for x86_64 Linux release binaries.
- `ROADMAP-3.5.3`, and its prerequisites 4.2.1 (binstall metadata) and 4.3.1
  (release workflow).
- No Terms of Reference document exists for this project; none is invented.

Requirements derived for this item:

- `REQ-ARCHIVES`: every release `v<V>` with `V ≥ 0.4.0` that `publish`
  uploads carries, for each target present, both
  `whitaker-installer-<target>-v<V>` and `whitaker-<target>-v<V>` archives
  (`.zip` for `x86_64-pc-windows-msvc`, otherwise `.tgz`), each with a
  `.sha256` sidecar. Each archive contains exactly one regular file,
  `whitaker-<target>-v<V>/whitaker` (`whitaker.exe` on Windows), and likewise
  for `whitaker-installer`. Both build matrices must succeed and the
  compatibility job must pass before publication; a failed leg or an incomplete
  x86_64 set blocks publication.
- `REQ-BINSTALL`:
  `cargo binstall --disable-strategies compile,quick-install whitaker@<V>`
  installs that binary on Linux, macOS, and Windows.
- `REQ-MIRROR`: the `whitaker` archives use the installer's targets,
  runners, packager, checksum step, glibc check, publication step, and
  verification gates.
- `REQ-LOCKSTEP`: the three crates share the workspace version, and a release
  proceeds only when the tag is `v` followed by it.
- `REQ-CRATES`: the release workflow publishes the three crates through a
  verified, re-runnable multi-package publication (D-4).
- `REQ-INSTALLER-UNCHANGED`: Constraint 2.
- `REQ-DOCS`: user, publishing, developer, design, migration, and ADR
  documentation describe the shipped state.

Observed gaps:

- `GAP-PACKAGER`: `CRATE_NAME` is hard-coded (`installer_packaging.rs:31`),
  and versions are unvalidated.
- `GAP-BUILD`: no workflow builds or packages `-p whitaker`.
- `GAP-COMPAT`: `release-compatibility` neither requires nor runs a
  `whitaker` archive, and `publish` checks no per-target completeness.
- `GAP-LOCKSTEP`: versions are literals, and `publish` checks only the
  installer's.
- `GAP-PUBLISH`: `release.yml` does not publish `whitaker`, and a partial
  publication cannot be completed by re-running.
- `GAP-PACKAGE-VERIFY`: the root crate is packaged with `--no-verify` on
  pull requests.
- `GAP-VERIFY`: neither binstall verification job covers `whitaker`.
- `GAP-DOCS`: `docs/users-guide.md:66-70` and `:316-322`,
  `docs/publishing.md:162-166`, and ADR 0012 (§Decision outcome, §Known risks
  and limitations) describe archives as pending.

Trace links:

```plaintext
CLI-DESIGN §whitaker check -> REQ-BINSTALL -> EP-M3
  -> verify_binstall_local.py (CI: verify-binstall-local) + verify-binstall-cli job
CLI-DESIGN §Compat step 1 -> REQ-MIRROR -> EP-M1, EP-M2
  -> release_cli_artefacts_contract_test.py + make release-installer-dry-run
ADR-0012 §Decision outcome -> REQ-ARCHIVES, GAP-BUILD, GAP-COMPAT -> EP-M2
  -> build-installer whitaker steps + release_assets.py check-complete + INV-NAME, INV-MEMBER
ADR-0001 glibc baseline -> REQ-MIRROR -> EP-M2 -> release-compatibility (whitaker glibc + --version)
publishing.md lockstep -> REQ-LOCKSTEP, GAP-LOCKSTEP -> EP-M2 -> INV-LOCKSTEP contract tests
D-4 -> REQ-CRATES, GAP-PUBLISH -> EP-M2 -> publish_crates.py harness tests
D-11 -> GAP-PACKAGE-VERIFY -> EP-M2 -> make package-root-cli (verified)
D-6 -> GAP-VERIFY -> EP-M3 -> release_assets.py cli-archives-expected tests
GAP-PACKAGER -> EP-M1 -> INV-NAME, INV-MEMBER, INV-NAMESPACE, INV-VERSION-SAFE
GAP-DOCS -> REQ-DOCS -> EP-M4 -> make markdownlint, make nixie, stale-claim search
```

## Verification plan

### Abstract model

The model uses these sets:

- `P = {whitaker, whitaker-installer}`, the release packages.
- `T`, the five supported targets, and `W ⊂ T`, the singleton
  `{x86_64-pc-windows-msvc}`.
- Admissible release versions: non-empty strings over `[0-9A-Za-z.+-]`.
- `D`, the dependency-binary packages from `installer/dependency-binaries.toml`
  (`cargo-dylint` and `dylint-link`). Their versions are their own, not the
  release version.

The functions are:

- `ext(t)`: `zip` if `t ∈ W`, else `tgz`.
- `exe(t)`: `.exe` if `t ∈ W`, else empty.
- `pre(p, t) = p ++ "-" ++ t ++ "-v"`, the version-free prefix.
- `asset(p, t, v) = pre(p, t) ++ v ++ "." ++ ext(t)`.
- `member(p, t, v) = pre(p, t) ++ v ++ "/" ++ p ++ exe(t)`.
- Dependency assets have the prefix `pre(d, t)` for `d ∈ D`. The Clippy
  snapshot bundle has the prefix `whitaker-clippy-snapshot-`.

The specification side is binstall's view. Write `R(s, n, b, t, v)` for the
result of literally substituting, in the template string `s`:

- `{name}` by `n`, the manifest's `[package].name`;
- `{bin}` by `b`, the manifest's `[[bin]].name`;
- `{version}` by `v` and `{target}` by `t`;
- `{binary-ext}` by `exe(t)`.

Write `url_m(t)` for manifest `m`'s `pkg-url`, using the override whose key
equals `t` when one exists, and `bindir_m` for its `bin-dir`. Binstall downloads
`R(url_m(t), …)` and expects `R(bindir_m, …)` inside it as a regular file.

The implementation side is the packager: `package(p, t, v, bytes)` writes one
archive named `archive_filename(p, v, t)`, containing one entry at
`inner_dir_name(p, v, t) ++ "/" ++ binary_filename(p, t)`.

A release under tag `g` proceeds only when `g = "v" ++ V`, where `V` is the
workspace version that all three crates inherit.

### Invariants and lemmas

- `INV-NAME` (naming correspondence; `REQ-ARCHIVES`, `REQ-BINSTALL`): for
  every `p ∈ P`, every `t ∈ T`, and every admissible `v`, with `m` the manifest
  paired with `p`:
  - `archive_filename(p, v, t)` equals the last path segment of
    `R(url_m(t), name_m, bin_m, t, v)`;
  - that URL's prefix is
    `https://github.com/leynos/whitaker/releases/download/v` followed by `v`
    and `/`;
  - the packaged entry path equals `R(bindir_m, name_m, bin_m, t, v)`;
  - `ReleaseBinary::package_name(p) = name_m` and
    `ReleaseBinary::bin_name(p) = bin_m`.
- `INV-MEMBER` (archive layout; `REQ-ARCHIVES`): every packaged archive holds
  exactly one entry. That entry is a regular file at `member(p, t, v)`, and its
  bytes equal the input binary's. On `tgz` it also keeps the input's executable
  mode bits.
- `L-PREFIX` (lemma): let `S` be a finite set of strings in which no element
  is a proper prefix of another. If `x ++ y = x' ++ y'` with `x, x' ∈ S`, then
  `x = x'` and `y = y'`.

  Proof sketch: one of `x` and `x'` is a prefix of the other, because both are
  prefixes of the same string. Prefix-freeness then forces equality, and
  cancelling the common prefix gives `y = y'`. The lemma is standard and short.
  It is stated here because it turns a finite check into a guarantee for all
  versions.
- `INV-NAMESPACE` (no clobbering; `REQ-ARCHIVES`, `REQ-INSTALLER-UNCHANGED`):
  the set of version-free prefixes is prefix-free. That set is
  `{pre(p, t) | p ∈ P, t ∈ T}`, together with `{pre(d, t) | d ∈ D, t ∈ T}` and
  the bundle prefix. By `L-PREFIX`, assets from different `(package, target)`
  pairs never collide, whatever versions they carry. Within one pair, the suffix
  `v ++ "." ++ ext(t)` determines `v`. Separately, every glob that
  `release.yml` uses to select one package's archive matches only that
  package's archive.
- `INV-INSTALLER-STABLE` (`REQ-INSTALLER-UNCHANGED`): for
  `p = whitaker-installer`, the naming functions return exactly what the
  pre-change functions returned. Separately, the release leg's installer build
  command names no package other than `whitaker-installer`.
- `INV-VERSION-SAFE` (D-10): `ReleaseVersion::try_from` accepts exactly the
  admissible strings. It accepts every SemVer 2.0.0 string and rejects every
  string that is empty or contains any other character. The release boundary
  rejects a version containing `+` because `cargo-binstall` strips SemVer build
  metadata before resolving the archive name.
- `INV-LOCKSTEP` (`REQ-LOCKSTEP`):
  - The three manifests inherit `version.workspace`.
  - The `publish` job and every build leg compare the tag with each of the
    three packages' `cargo metadata` versions, and fail on any difference or
    on a tag without a leading `v`.
- `INV-RELEASE-COMPLETE` (`REQ-ARCHIVES`, `REQ-MIRROR`):
  - `release_assets.py check-complete dist/ --version V` fails unless every
    supported target has both packages' archives and all their sidecars, and
    every sidecar verifies against its archive. The dry run passes
    `--host-target TRIPLE` so only its host target is required. A version
    carrying build metadata is rejected before any archive is checked.
  - `release_assets.py check-archive` requires exactly one member, a regular
    file (not a GNU sparse entry), at the expected path; extra tar members and
    ZIP symlinks are rejected.
  - `release-compatibility` explicitly fails unless both build matrices
    succeeded, and requires exactly one
    `whitaker-x86_64-unknown-linux-gnu-v*.tgz` whenever any x86_64 artefact
    is present. It checks that binary against `GLIBC_2.35`, and its
    `--version` output must equal `whitaker V`.
- `INV-PUBLISH-RERUN` (`REQ-CRATES`): `publish_crates.py` publishes exactly
  the named packages whose `<name>/<version>` the registry does not have. If
  every package is already published, it exits 0 without calling `cargo`. Any
  registry answer other than 200 or 404 fails the run without publishing.
- `INV-CLI-FLOOR` (D-6): `release_assets.py cli-archives-expected V` prints
  `expected=false` exactly when `V < 0.4.0` under SemVer precedence.
- `L-SUBST` (lemma connecting `INV-NAME` to `REQ-BINSTALL`): suppose the
  manifest's binstall strings are the ones `INV-NAME` renders, and binstall
  renders by literal substitution (`AXIOM-BINSTALL-SUBST`). Then binstall
  requests exactly `asset(p, t, v)` and looks for exactly `member(p, t, v)`.
  `INV-E2E` checks this against the real tool by recording the requested paths.
- `INV-E2E` (`REQ-BINSTALL`, before publication): the real `cargo-binstall`,
  at the `EP-M0` version, installs each `p ∈ P` for every `t ∈ T` when:
  - the archives were produced by the real packager from real builds;
  - each manifest is synthesized from the real one, with its `[package]`
    name, version, and `autobins`, all `[[bin]]` entries, `[features]`, and
    the binstall table copied verbatim, and only the URL origin
    `https://github.com/leynos/whitaker/releases/download/` replaced by a
    local HTTPS origin;
  - compile and quick-install are disabled.

  Every request the server logs must be for `/v<v>/asset(p, t, v)`, at least
  one must return 200, and the installed binary's SHA-256 must equal the
  packaged binary's. Binstall 1.16.6 issues two GETs per asset (a probe that it
  aborts, then the download), so the check must not require exactly one. The
  pull-request job packages host-built bytes under every `t ∈ T` and runs the
  check with no `--target` narrowing, so it resolves every target because
  binstall installs a cross-target binary from its archive without executing it.
- `INV-PUBLISHED` (`REQ-BINSTALL`, after publication): for tags at or above
  0.4.0, `verify-binstall-cli` installs `whitaker@<tag>` from GitHub and
  crates.io on Linux, macOS, and Windows. The installed `whitaker --version`
  must print `whitaker <V>`.

### Axioms (trusted, not verified here)

- `AXIOM-BINSTALL-SUBST`: binstall renders `pkg-url` and `bin-dir` by literal
  substitution of the placeholders above, and an exact-target override replaces
  the base keys for that target (`cargo-binstall` `SUPPORT.md`). Boundary: both
  manifests. `INV-E2E` exercises it against the real tool.
- `AXIOM-BINSTALL-VERSIONED`: without `--manifest-path`, binstall reads the
  binstall table from the crate manifest of the resolved version on crates.io.
  Boundary: D-4 and Constraint 3.
- `AXIOM-BINSTALL-REGULAR`: binstall skips tar entries that are neither
  regular files nor directories (#461). Boundary: the tgz writer.
- `AXIOM-BINSTALL-HTTPS`: binstall refuses `http://` package URLs and accepts
  `https://` with an extra trust root from `--root-certificates`. Observed with
  1.22.0 on 2026-11-27 and with the pinned 1.16.6 on 2026-12-03. Boundary:
  `scripts/verify_binstall_local.py`.
- `AXIOM-CARGO-MULTI`: `cargo publish` and `cargo package` with several `-p`
  flags package and verify every named crate against a local staging registry
  before uploading any, then upload in dependency order and wait for each to
  appear in the index. Stable since Cargo 1.90. Boundary: D-4 and D-11. `EP-M2`
  exercises the local packaging half.
- `AXIOM-CARGO-FEATURES`: resolver 2 unifies features across the packages
  named in one build command. This is observed (`Artefacts and notes`), and the
  reason behind Constraint 2.
- `AXIOM-GH-ASSETS`: a GitHub release's asset names form one flat namespace,
  and `gh release upload --clobber` replaces a same-named asset.
- `AXIOM-CRATES-API`: `GET https://crates.io/api/v1/crates/<name>/<version>`
  returns 200 for a published version and 404 for an unpublished one, and
  requires a `User-Agent` header.
- `AXIOM-RUNNER-GLIBC`: `ubuntu-22.04` provides glibc 2.35.

### Methods per obligation

#### `INV-NAME`

- Method: an exhaustive check over all ten `(p, t)` pairs, plus a `proptest`
  property over versions.
- Rationale: `P × T` is finite and closed, so enumerating it is complete. The
  version enters only by concatenation, and a broad generator with an
  independent oracle exercises that.
- Domain: `P × T` exhaustively. Each version class has its own `proptest!`
  test with `ProptestConfig::with_cases(256)`: plain `MAJOR.MINOR.PATCH` with
  components up to 99999, pre-release, build metadata, and both together. Fixed
  rows `0.0.0`, `0.4.0`, and `10.20.30-rc.1+build.5` are added.
- Oracle: a test-local renderer that reads, through `load_cargo_toml_from`:
  - `[package].name`, `pkg-url`, `bin-dir`, and the `overrides` keys from
    the real root and installer manifests;
  - the `[[bin]].name` of the one `[[bin]]` entry without
    `required-features`, which is the user-facing binary (the installer's
    four helper binaries all require `release-tools`);
  - then applies `str::replace` per `L-SUBST`.

  The test literals are the pairing between the manifest and the enum
  (`Whitaker ↔ Cargo.toml`, `WhitakerInstaller ↔ installer/Cargo.toml`) and the
  `exe(t)` table. The oracle never calls `ReleaseBinary::package_name`,
  `expand_*`, or the packager.
- Artefact: `tests/release_naming_properties.rs`, a new file in the root
  package next to `tests/behaviour_binstall.rs`, so no installer test reads
  `../Cargo.toml`.
- Evidence: `cargo nextest run -p whitaker --test release_naming_properties`.
  Red: it does not compile until `ReleaseBinary` and `ReleaseVersion` exist.
  Green: the fixed rows cover all ten pairs for each of three versions, and
  each of the four version classes runs 256 property cases. The manifest oracle
  and helpers live in `tests/release_naming_support/mod.rs`.
- Non-vacuity: every class arm is its own `proptest!` test, so no class can
  go unexercised. The four failure modes listed for the plan's original
  seeded-fault runs are covered by permanent assertions instead: mapping
  `Whitaker` to `"whitaker-cli"` or restoring a hard-coded
  `"whitaker-installer"` fails the fixed CLI rows and the manifest oracle;
  dropping `.exe` or swapping the Windows extension fails the fixed Windows
  rows. The seeded-fault obligation is explicitly revised in
  `Artefacts and notes`.

#### `INV-MEMBER`

- Method: integration tests through the real packager binary
  (`CARGO_BIN_EXE_whitaker-package-installer`) for all ten pairs, plus
  `rstest-bdd` scenarios.
- Artefacts:
  - all ten `package × target` process cases live in
    `installer/tests/behaviour_release_packaging_cli.rs`, a sibling of
    `installer/tests/behaviour_packaging_cli.rs` that keeps both under 400
    lines;
  - new scenarios in `installer/tests/features/installer_release.feature`,
    with steps in `installer/tests/behaviour_installer_release.rs`;
  - `installer/src/archive_entry_type_tests.rs`, parametrized over `p`.
- Evidence: red until `--package` exists (clap rejects the unknown argument
  with exit 2). Green: each archive has exactly one entry, a regular file with
  the expected path and bytes, asserted with standard equality checks on the
  member path; the `.tgz` cases also assert Unix mode `0o755`. Refusing a
  path-escaping version is a process case there too.
- Non-vacuity: the fake binary has distinctive content and mode `0o755`. A
  wrong package directory fails the exact member path assertion, and
  re-enabling sparse entries fails `archive_entry_type_tests` for both
  packages. The seeded-fault obligation is explicitly revised in
  `Artefacts and notes`.

#### `INV-NAMESPACE`

- Method: an exhaustive prefix-freeness check in Rust, and a glob check in
  Python.
- Rust artefact: `tests/release_naming_properties.rs` with helpers in
  `tests/release_naming_support/mod.rs`. It computes every `pre(p, t)` by
  stripping `v ++ "." ++ ext(t)` from `archive_filename` at a fixed version,
  after first asserting the name ends with that suffix. For every dependency in
  the real embedded manifest it derives `pre(d, t)` by stripping
  `v ++ dependency.version ++ "." ++ ext(t)` from
  `dependency_binaries::archive_filename`, without hard-coding dependency
  names, adds the bundle prefix, and asserts that no element is a proper prefix
  of another and that all are distinct.
- Python artefact:
  `tests/workflow_contracts/release_cli_artefacts_contract_test.py`. It
  extracts every `dist/...` glob from `release.yml` through `load_workflow`.
  Using `fnmatch.fnmatchcase`, it asserts that each matches exactly the
  intended package's names for all five targets, at version `0.4.0` and at
  `0.4.0-rc.1+b.5`.
- Non-vacuity:
  - Positive control: the prefix check must reject the set
    `{"whitaker-", "whitaker-installer-"}`, which is not prefix-free.
  - The glob check must report that the naive glob
    `whitaker-*-x86_64-unknown-linux-gnu-v*.tgz` matches both packages.
  - Permanent rejection test: a target string starting with `installer-` must
    fail the prefix check; this replaces the manual seeded-fault run (see
    `Artefacts and notes`).

#### `INV-INSTALLER-STABLE`

- Method: the existing tests in `installer_packaging_tests.rs` (renamed with
  the module), `binstall_metadata_tests.rs`,
  `installer/tests/behaviour_binstall.rs`, and `installer_release.feature` stay
  green, with call sites changed only to pass
  `ReleaseBinary::WhitakerInstaller`.
- Extra snapshot: an `insta` snapshot taken on the unmodified tree in the red
  step records the tuple
  `(archive_filename, inner_dir_name, binary_filename, archive_format)` for
  `whitaker-installer` across the five targets at `0.3.0`, and is asserted
  after the refactor.
- Contract test: `release_cli_artefacts_contract_test.py` asserts that the
  build leg's installer `cargo build` command names only
  `-p whitaker-installer`. A refusal case injects `-p whitaker` and expects a
  named violation.
- Non-vacuity: the snapshot exists before the change, so any change to an
  installer name fails it.

#### `INV-VERSION-SAFE`

- Method: `proptest`, plus an `rstest` table with one row per rejection
  class.
- Properties: generated SemVer strings (the `INV-NAME` arms) are accepted.
  For rejection, one `proptest!` test per bad class inserts a character from
  that class at a random position in a valid version: `/`, `\`, ASCII
  whitespace, ASCII punctuation outside `.+-`, and non-ASCII.
- Table: `""`, `"../0.4.0"`, `"0.4.0/x"`, `"0.4.0\\x"`, and `"0.4.0 "` are
  rejected, and `".."` is accepted (D-10).
- Artefact: `installer/src/release_version_tests.rs`, beside the new
  `installer/src/release_version.rs`.
- CLI evidence: `--crate-version ../0.4.0` exits 1 with
  `error: invalid release version "../0.4.0": …`, and the output directory
  stays empty.

#### `INV-LOCKSTEP`

- Method: Python contract tests.
- Checks:
  - parse the three manifests with `tomllib` and require
    `version = { workspace = true }`;
  - require that `publish`'s tag check and every build leg's version step
    name all three packages, and that the build leg rejects a tag without a
    leading `v` before its matrix runs;
  - refusal cases drop one package from the check, and restore a literal
    version in a copied manifest.
- Artefacts: `release_cli_artefacts_contract_test.py` and
  `release_fail_closed_contract_test.py`.

#### `INV-RELEASE-COMPLETE` and `INV-CLI-FLOOR`

- Method: `pytest` over `scripts/release_assets.py`'s pure functions, plus
  subprocess runs against a scratch `dist/` with fake archives and sidecars.
- `check-complete` cases:
  - a complete set passes;
  - a missing `whitaker` archive, a missing sidecar, and a sidecar whose
    digest does not match its archive each fail with a named reason;
  - a missing supported target fails; the host-only mode accepts a single
    host target; a build-metadata version fails before archive checks.
- `cli-archives-expected` cases: `0.3.0`, `0.3.9`, and `0.4.0-rc.1` give
  `false`; `0.4.0`, `0.4.0+build.5`, `0.4.1`, and `1.0.0` give `true`.
- Hypothesis property: generated SemVer pairs agree with a reference
  comparator written in the test from the SemVer precedence rules.
- `release-compatibility` glob logic: covered by `INV-NAMESPACE`'s extraction
  test. The step itself calls `release_assets.py check-archive` for the
  `whitaker` archive's single member.
- Strict member cases: an extra tar directory member, an extra tar symlink, a
  lone tar directory, a GNU sparse tar entry, a ZIP symlink, a ZIP directory
  mode, and a DOS directory attribute are each refused; ZIP entries without
  Unix type bits and with `S_IFREG` are accepted.
- Artefacts: `scripts/release_assets.py` with `release_asset_layout.py` and
  `release_asset_versions.py`, plus `release_assets_test.py`,
  `release_archive_members_test.py`, and `release_asset_versions_test.py`.
- Non-vacuity: a Hypothesis strategy draws `equal = st.booleans()` and builds
  equal or unequal pairs from it. `@example` pins one of each.

#### `INV-PUBLISH-RERUN`

- Method: harness tests of `scripts/publish_crates.py`. They follow
  `release_script_harness.py`'s pattern, with stub `cargo` and a local HTTP
  server standing in for the crates.io API, whose URL is overridden by a
  `--registry-api` option that defaults to crates.io.
- Cases:
  - none published: one `cargo publish --locked -p whitaker-common -p
    whitaker-installer -p whitaker`;
  - `whitaker-common` published: `cargo` is called with the other two;
  - all published: no `cargo` call, exit 0;
  - a 500 or a network error: exit 1, no `cargo` call;
  - a missing `User-Agent`: the stub server answers 403, which also fails.
- Artefact: `tests/workflow_contracts/publish_crates_test.py`.
- Non-vacuity: `calls.log` must contain exactly the expected argument vector,
  checked in order.

#### `INV-E2E`

- Method: `scripts/verify_binstall_local.py`, standard library only, run in a
  new `verify-binstall-local` job.
- What the script does:
  - takes `--dist`, the two manifest paths, repeatable `--version` and
    `--target`, and optional `--binstall`; both selectors default to their full
    set;
  - refuses a `--dist` that does not contain every expected archive and
    sidecar for the selected versions and targets;
  - synthesizes the manifests as described in `INV-E2E`;
  - starts a threaded `http.server` on `127.0.0.1:0` (an ephemeral port),
    wrapped in TLS with a throwaway certificate (`openssl req -x509` with
    `subjectAltName=IP:127.0.0.1` and `basicConstraints=critical,CA:FALSE`),
    serving `dist/` under `v<version>/` and logging every request path;
  - runs `cargo binstall` with `--no-confirm`, `--no-track`,
    `--disable-strategies compile,quick-install`,
    `--root-certificates <cert>`, `--manifest-path <synth>`, `--root <tmp>`,
    `--install-path <tmp>/bin`, and `--targets <t>` for `<p>@<v>`;
  - asserts the request log (every path expected, at least one 200) and the
    binary hash.

  The request handler swallows the `BrokenPipeError` that binstall's aborted
  probe GET raises, so the job log stays readable.

  A `try`/`finally` removes the temporary directory and key.
- The job packages the host-built bytes for both packages under all five
  target triples at the release version and at the hyphen-only pre-release
  `0.4.0-rc.1`, then invokes the script with no `--target`, so every pair is
  resolved at both versions. When the workspace version already equals the
  pre-release, the job and the verifier each deduplicate the version list, so
  each distinct version is packaged and installed once instead of colliding in
  the same install root. It asserts install success, the requested path, and
  the installed bytes, not `--version`.
- Build metadata (`+b.5`) is not passed through binstall: the real tool strips
  it, so a `0.4.0-rc.1+b.5` run requests `v0.4.0-rc.1`. That rendering is
  covered by the naming property's fixed row `10.20.30-rc.1+build.5` and its
  build-metadata property; the local tool check does not repeat it. The release
  boundary (build leg, publish tag check, `check-complete`,
  `publish_crates.py`, the local verifier, and the dry run) rejects versions
  carrying `+` before an archive can be published or installed.
- Pure parts (manifest synthesis, origin rewrite, request-log assertions,
  one-case command and assertion helpers) are tested in
  `tests/workflow_contracts/verify_binstall_local_test.py` and
  `tests/workflow_contracts/verify_binstall_runner_test.py`. Manifest-version
  tests use controlled fixtures or compare with an independently parsed
  workspace version, so a future version bump needs no test edit.
- Non-vacuity: `--negative-control` corrupts `bin-dir` in the synthesized
  manifest. It requires the selected archive's request to return HTTP 200, an
  exit code of exactly 94 (`DISABLED_STRATEGY_EXIT`), and the failure output to
  name the complete corrupted path `absent-dir/<binary>[.exe]` for the selected
  binary; separated fragments, an unrelated TLS, download, or argument failure
  are rejected. The CI job runs the negative control after the positive run.
- Job: Linux only, with `timeout-minutes: 30`, `setup-rust` with its
  sccache, and `setup-uv`. It builds the dev profile, because naming and layout
  do not depend on the build profile. It runs on pull requests that touch
  `installer/src/release_*.rs`, `installer/src/bin/package_installer_bin.rs`,
  `installer/src/binstall_metadata.rs`, either manifest, `verify-binstall.yml`,
  or any of `scripts/release_asset_layout.py`,
  `scripts/release_asset_versions.py`, `scripts/release_assets.py`,
  `scripts/verify_binstall_artefacts.py`, `scripts/verify_binstall_local.py`,
  `scripts/verify_binstall_runner.py`, and `scripts/verify_binstall_server.py`.
  It does not run on Makefile changes.
- Coverage: because binstall installs cross-target binaries without running
  them, the Linux job resolves all five targets, including the Windows `.zip`
  override and `.exe` suffix (verified 2026-12-03). The remaining gap before
  publication is execution on macOS and Windows, which `INV-PUBLISHED` covers
  after release.

#### `INV-PUBLISHED`

- Method: a separate `verify-binstall-cli` job in `verify-binstall.yml` with
  the same three-OS matrix and `cargo-binstall` pin.
- It first asks `release_assets.py cli-archives-expected` and skips with a
  notice below 0.4.0. Otherwise it installs `whitaker@<V>` and compares
  `whitaker --version` with `whitaker <V>`.
- `release.yml` calls it after `publish`, as it already calls
  `verify-binstall`. The installer's `verify-binstall` job and its
  `installed-bootstrap-*` artefacts are not touched.
- `verify-binstall-manifest` gains a root cell, gated the same way. It reads
  the version from `[workspace.package]` with `tomllib`, after asserting that
  the package inherits it. `cargo metadata` would make rustup install the
  pinned nightly on a runner without Rust set up.
- Evidence: available only with the 0.4.0 tag. Record the run URL in
  `Outcomes & retrospective` when it exists. Until then the obligation stays
  open, and the PR description says so.

### Formal verification decision

No obligation here warrants Verus or Kani, and none is added (D-8).

The contractual logic consists of three things:

- a naming function over a closed, finite domain (two packages by five
  targets), concatenated with an unbounded version string;
- a version floor;
- a set difference over three crate names.

The unbounded part of the naming argument is collision-freedom for all
versions, including the dependency assets, which carry their own versions. That
is settled by `L-PREFIX`, a three-line lemma, together with an exhaustive
finite check of its premise (prefix-freeness of about twenty strings). The
lemma is standard, and its premise is decided by enumeration.

A Verus development would restate `L-PREFIX` over `Seq<char>` and assume a
model of `format!` and of binstall's renderer. It would add proof plumbing
without checking any code the release actually runs, and it would leave the
real boundary unverified: binstall's renderer, archive extraction, and GitHub
hosting. `INV-E2E` covers that boundary.

The naming correspondence is two procedures over the same ten-element domain,
and the exhaustive table discharges it completely for fixed versions. The
version enters only by concatenation, which the class-partitioned property
exercises against an oracle that is independent of the code. Kani adds nothing
over an exhaustive table for ten elements, and symbolic strings would make it
slow.

The 3.5.1 plan reached the same conclusion for a similar injectivity proof.
This plan differs in one respect: collision-freedom is load-bearing here,
because of `--clobber`, and that is why `L-PREFIX` and its finite check are
stated and tested explicitly.

If implementation exposes an obligation that genuinely ranges over an unbounded
structure the tests cannot enumerate, the plan returns to this section before
continuing.

### Suggested BDD features

These are proposed additions to
`installer/tests/features/installer_release.feature`, run by
`installer/tests/behaviour_installer_release.rs` (`rstest-bdd` 0.6). They trace
to `REQ-ARCHIVES`, `INV-NAME`, `INV-MEMBER`, `INV-VERSION-SAFE`, and `EP-M1`:

```gherkin
  Scenario: Root CLI archive filename uses tgz for Linux target
    Given package "whitaker", version "0.4.0" and target "x86_64-unknown-linux-gnu"
    When the archive filename is computed
    Then the archive filename is "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"

  Scenario: Root CLI Windows archive contains the exe binary
    Given package "whitaker", version "0.4.0" and target "x86_64-pc-windows-msvc"
    And a fake binary exists
    When the binary is packaged
    Then the archive contains "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"

  Scenario: Installer archive is unchanged by the root CLI support
    Given package "whitaker-installer", version "0.4.0" and target "aarch64-apple-darwin"
    And a fake binary exists
    When the binary is packaged
    Then the archive contains "whitaker-installer-aarch64-apple-darwin-v0.4.0/whitaker-installer"

  Scenario: A version that escapes the output directory is refused
    Given package "whitaker" and target "x86_64-unknown-linux-gnu"
    When the release version "../0.4.0" is parsed
    Then an invalid release version error names "../0.4.0"
```

The existing scenarios change their `Given` wording to name
`"whitaker-installer"` explicitly. Their expected strings do not change. The
binstall correspondence for the root manifest is asserted in the root-package
property test, not in this installer feature file, so the installer package
does not read the workspace root manifest.

The end-to-end check is exercised by `verify-binstall-local` rather than an
`rstest-bdd` runner. Its proposed acceptance scenarios are:

```gherkin
Feature: Installing the root CLI from its release archive
  Scenario: cargo-binstall installs whitaker from the packaged archive
    Given the release archives for every supported target are served over HTTPS
    And a manifest carrying the root package's binstall table
    When cargo binstall installs "whitaker" with compile and quick-install disabled
    Then every request the server logged was for the whitaker archive of the requested target
    And the installed binary is byte-identical to the packaged binary

  Scenario: a broken bin-dir cannot fall back to a source build
    Given the same archives and a manifest whose bin-dir names a missing path
    When cargo binstall installs "whitaker" with compile and quick-install disabled
    Then the server logged a successful GET of the whitaker archive
    And cargo binstall exits non-zero
```

## Plan of work

### `EP-M0` feasibility probe (prototype, deleted afterwards)

Questions:

1. Answered on 2026-12-03 (`Artefacts and notes`): `cargo-binstall` 1.16.6
   accepts `--root-certificates` and installs from synthesized manifests whose
   package URL points at `https://127.0.0.1`, for all targets.
2. What exactly does `whitaker --version` print at run time? Statically,
   `src/cli/parser.rs` declares `#[command(name = "whitaker", version)]`, the
   same clap form that makes the installer print `whitaker-installer 0.3.0`, so
   `whitaker 0.3.0` is expected.
3. Does
   `cargo package --locked -p whitaker-common -p whitaker-installer -p whitaker`
   verify on this tree, and how long does it take?

Steps:

- Run `cargo run -q -p whitaker -- --version`.
- Run the multi-package `cargo package` with `tee` to `/tmp`, and record the
  wall time.

Go if the positive probe installs, the negative control exits non-zero after a
successful GET, and packaging verifies. If 1.16.6 lacks the flag, pin the local
check to the oldest version that passes and record a decision; the
`verify-binstall` pin does not change. If multi-package packaging fails, record
why and escalate D-11 before `EP-M2`. Scratch files live under `/tmp` and are
deleted.

### `EP-M1` the packaging library and packager package either executable

Assigned: `GAP-PACKAGER`, `INV-NAME`, `INV-MEMBER`, `INV-NAMESPACE`,
`INV-INSTALLER-STABLE`, `INV-VERSION-SAFE`; D-2, D-3, D-10, D-12.

Red:

1. On the unmodified tree, add and accept the `insta` snapshot for
   `INV-INSTALLER-STABLE`. It passes now and guards the refactor. Commit it on
   its own.
2. Add the following, then record the failures. They fail to compile, or
   fail because the types and the flag do not exist.
   - `tests/release_naming_properties.rs`;
   - `installer/src/release_version_tests.rs`;
   - the new BDD scenarios and steps;
   - the parametrized packager CLI cases;
   - a `missing_package` row in the packager's missing-argument table.

Green:

1. Add `installer/src/release_binary.rs`:

   ```rust
   //! The executables the release workflow packages for cargo-binstall.

   /// An executable that the release workflow packages for cargo-binstall.
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
   pub enum ReleaseBinary {
       /// The root `whitaker` command-line interface.
       Whitaker,
       /// The legacy `whitaker-installer` executable.
       WhitakerInstaller,
   }

   impl ReleaseBinary {
       /// Every release executable, in release order.
       pub const ALL: [Self; 2] = [Self::WhitakerInstaller, Self::Whitaker];
       /// Return the crates.io package name.
       #[must_use]
       pub const fn package_name(self) -> &'static str { /* … */ }
       /// Return the Cargo binary target name.
       #[must_use]
       pub const fn bin_name(self) -> &'static str { /* … */ }
   }
   ```

   The packager binary owns its CLI-only `PackageArg` value enum and maps it to
   `ReleaseBinary`; `binstall_metadata::release_for` translates a
   `ReleaseBinary`, version, and target into `BinstallRelease` (D-18). A unit
   test asserts that the `clap` value names are exactly `whitaker` and
   `whitaker-installer`.
2. Add `installer/src/release_version.rs` with `ReleaseVersion`. It is
   validated through `TryFrom<&str>` and `TryFrom<String>`, provides
   `as_str()`, implements `Display` and `AsRef<str>`, and reports failure as
   `InvalidReleaseVersion { version: String, reason: &'static str }`
   (`thiserror`).
3. Rename `installer_packaging.rs` to `release_packaging.rs`, and
   `installer_packaging_tests.rs` to `release_packaging_tests.rs`, with
   `git mv`. Then apply D-12's renames:
   - remove `CRATE_NAME`;
   - thread `ReleaseBinary` and `&ReleaseVersion` through the naming
     functions;
   - add `pub binary: ReleaseBinary` to `ReleasePackageParams`, and make its
     `version` a `ReleaseVersion`;
   - mark `ReleasePackagingError` `#[non_exhaustive]`.

   Update every caller: `lib.rs`, `dependency_packaging.rs:16`,
   `archive_entry_type_tests.rs`, `behaviour_installer_release.rs`,
   `behaviour_packaging_cli.rs`, the packager binary and its tests, the
   doctests, and anything else `rg` finds.
4. In the packager, add a required
   `#[arg(long, value_enum)] package: PackageArg`, a CLI-only value enum mapped
   to `ReleaseBinary` (D-18). Parse `--crate-version` into `ReleaseVersion` and
   add a `CliError::Version` variant.
5. Update the two existing callers in the same commit, with no behaviour
   change: `release.yml` "Package archive" and the Makefile
   `release-installer-dry-run` both pass `--package whitaker-installer`. Update
   `tests/workflows/cargo_locked_stubs.py` and
   `tests/workflows/test_rolling_release_workflow.py` to match.
6. Add `googletest` and `pretty_assertions` to `[dev-dependencies]` in
   `installer/Cargo.toml` as workspace references.

Refactor: widen the module, binary, and function documentation (Constraint 8),
keep every file under 400 lines, and make `binstall_metadata`'s two-argument
`expand_*` forms delegate through `ReleaseBinary::WhitakerInstaller` rather
than a string literal.

Focused commands:

```sh
cargo nextest run -p whitaker-installer --all-features \
  -E 'test(release_packaging) | test(archive_entry_type) | test(release_version)
      | test(release_binary) | binary(behaviour_installer_release)
      | binary(behaviour_packaging_cli)'
cargo nextest run -p whitaker --test release_naming_properties --test behaviour_binstall
cargo test --doc -p whitaker-installer --all-features release_packaging
```

Then run the milestone gates (see `Concrete steps`). The earlier seeded-fault
runs for `INV-NAME`, `INV-MEMBER`, and `INV-NAMESPACE` are revised to the
permanent rejection tests recorded in `Artefacts and notes`; run those tests
and record their results.

### `EP-M2` the release pipeline builds, checks, and publishes `whitaker`

Assigned: `GAP-BUILD`, `GAP-COMPAT`, `GAP-LOCKSTEP`, `GAP-PUBLISH`,
`GAP-PACKAGE-VERIFY`, `REQ-MIRROR`, `REQ-LOCKSTEP`, `REQ-CRATES`,
`INV-LOCKSTEP`, `INV-RELEASE-COMPLETE`, `INV-PUBLISH-RERUN`,
`INV-INSTALLER-STABLE` (the build-command half); D-1, D-3a, D-4, D-11.

Red: add `tests/workflow_contracts/release_cli_artefacts_contract_test.py`,
`release_assets_test.py`, and `publish_crates_test.py`, plus stub scripts that
exit 2. Run `make test-workflow-contracts` and record the named violations and
failures.

Green:

1. Manifests: set `version.workspace = true` in the root `[package]`,
   `installer/Cargo.toml`, and `common/Cargo.toml` (D-3a). Run
   `cargo metadata --locked` to confirm that nothing else changed.
2. `scripts/release_assets.py` (standard library, `argparse`) has four
   subcommands, each with numpy-style docstrings and a usage example. The
   fourth, `manifest-version`, is used in `EP-M3`.
   - `check-archive ARCHIVE --member PATH` asserts exactly one regular-file
     member at `PATH` and verifies the `.sha256` sidecar;
   - `check-complete DIST --version V` implements `INV-RELEASE-COMPLETE` and
     derives the expected names from the documented scheme;
   - `cli-archives-expected V` implements `INV-CLI-FLOOR`, with
     `FIRST_CLI_ARCHIVE_VERSION = "0.4.0"` as its single source of truth.
3. `scripts/publish_crates.py` (standard library, `urllib` with a generic
   `User-Agent`, and `subprocess`) implements `INV-PUBLISH-RERUN`.
4. `release.yml` `build-installer`:
   - The version step reads all three packages' versions through
     `cargo metadata --locked` and fails unless all equal `${RELEASE_TAG#v}`.
   - The existing installer build step is unchanged apart from `--locked`.
     The packaging step gains `--package whitaker-installer`.
   - New steps follow it: `cargo build --locked -p whitaker --release
     --target …`; the binary path with `.exe` on Windows; packaging with
     `--package whitaker`; and the glibc check widened to both binaries.
   - `generate_checksums.py dist/` and the upload stay as they are, after
     both packages.
   - A comment above the job explains why the job builds both executables,
     why the builds are separate (Constraint 2), and why the name stays
     (D-2).
5. `release-compatibility`:
   - add a `whitaker_archives` array from
     `dist/whitaker-x86_64-unknown-linux-gnu-v*.tgz`, requiring exactly one
     when any x86_64 artefact exists;
   - run `release_assets.py check-archive` on it;
   - extract it, add its binary to the glibc check, and compare
     `whitaker --version` with `whitaker ${version}`.

   The installer lines are untouched apart from the same exact `--version`
   comparison.
6. `publish`:
   - replace the installer-only tag check with the three-package check;
   - after the downloads and before the upload, run `release_assets.py
     check-complete dist --version "${RELEASE_TAG#v}"`;
   - replace the two `cargo publish` lines with
     `scripts/publish_crates.py --package whitaker-common --package
     whitaker-installer --package whitaker --version "${RELEASE_TAG#v}"`.
7. Makefile `release-installer-dry-run`:
   - build the installer, then the root CLI, as separate commands;
   - package both and run `generate_checksums.py`;
   - run `release_assets.py check-archive` on each archive, which works on
     Windows without `unzip` because it uses Python's `zipfile` and
     `tarfile`, and `check-complete`;
   - run the built `whitaker` binary's `--version`.

   It accepts an optional `RELEASE_DIST_DIR`, a separate variable that the
   cleanup trap does not delete; if the directory is not empty, the recipe
   fails. Update its help text.
8. Makefile `package-root-cli` becomes the verified multi-package
   `cargo package` (D-11). Drop the `patch.crates-io` overrides and update
   `tests/workflow_contracts/root_package_contract_test.py` to match.
9. Update `tests/workflows/test_release_installer_dry_run_makefile.py` and
   `tests/workflows/test_release_workflow_healing.py` so they stay correct.

Focused commands:

```sh
set -o pipefail
make test-workflow-contracts 2>&1 | tee /tmp/test-workflow-contracts-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make release-installer-dry-run 2>&1 | tee /tmp/release-dry-run-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make package-root-cli 2>&1 | tee /tmp/package-root-cli-whitaker-3-5-3-publish-whitaker-release-artefacts.out
```

Expected dry-run tail on Linux (version per `EP-M0`):

```plaintext
Created /tmp/…/dist/whitaker-installer-x86_64-unknown-linux-gnu-v0.3.0.tgz
Created /tmp/…/dist/whitaker-x86_64-unknown-linux-gnu-v0.3.0.tgz
release_assets: complete (1 target, 2 archives, 2 checksums)
whitaker 0.3.0
```

### `EP-M3` binstall resolution is verified before and after publication

Assigned: `GAP-VERIFY`, `REQ-BINSTALL`, `INV-E2E`, `INV-CLI-FLOOR` (wiring), and
`INV-PUBLISHED` (wiring); D-6.

Red: add `tests/workflow_contracts/verify_binstall_local_test.py`, and extend
`release_cli_artefacts_contract_test.py` with the `verify-binstall.yml`
expectations:

- the `verify-binstall-cli` job, its floor gate, and its `--version`
  comparison;
- the root cell of `verify-binstall-manifest` and its
  `release_assets.py manifest-version` read;
- the `verify-binstall-local` job's paths, timeout, Linux-only runner, and
  negative control;
- `release.yml` calling `verify-binstall-cli` after `publish`.

All fail first.

Green:

1. `scripts/verify_binstall_local.py`: implement per `INV-E2E`, including the
   pre-release version run and `--negative-control`.
2. `verify-binstall.yml`:
   - Add `verify-binstall-cli` with a `verify` selector on both
     `workflow_call` and `workflow_dispatch` (`installer` or `cli`, default
     `installer`), the three-OS matrix, the pinned
     `taiki-e/install-action` with `cargo-binstall@1.16.6`, and
     `GITHUB_TOKEN`. It checks out `release_assets.py` at the tag or
     `scripts-ref` and sets up `uv`.
   - Extend `verify-binstall-manifest` with a `package` dimension. Each cell
     reads the version from `[workspace.package]` through a
     `release_assets.py manifest-version MANIFEST` subcommand (`tomllib`,
     run with `uv`, no Rust setup). The subcommand fails unless the package
     inherits `version.workspace`.
   - Add `verify-binstall-local` per `INV-E2E`.
   - Extend `pull_request.paths` with the paths `INV-E2E` names, including
     the split script modules.
3. `release.yml`: add a `verify-binstall-cli` caller job after `publish`,
   alongside `verify-binstall`.
4. Record the `EP-M0` binstall-version decision in a workflow comment.

Focused commands:

```sh
set -o pipefail
make test-workflow-contracts 2>&1 | tee /tmp/test-workflow-contracts-whitaker-3-5-3-publish-whitaker-release-artefacts.out
host_target=$(rustc -vV | awk '/^host: / {print $2}')
make release-installer-dry-run RELEASE_DIST_DIR=/tmp/whitaker-3-5-3-dist
scripts/verify_binstall_local.py --dist /tmp/whitaker-3-5-3-dist \
  --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml \
  --target "$host_target"
scripts/verify_binstall_local.py --dist /tmp/whitaker-3-5-3-dist \
  --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml \
  --target "$host_target" --negative-control
```

Expected: the dry run packages the host target at the workspace version, and
these host-only checks verify that output. The positive run reports only
expected request paths (two GETs per asset with binstall 1.16.6) and matching
hashes for both packages on the host target, and exits 0. The negative control
reports a successful GET followed by binstall's non-zero exit, and itself exits
0. The `verify-binstall-local` CI job is the all-target, two-version check: it
packages host-built bytes for both packages under all five targets at the
workspace version and the hyphen-only pre-release `0.4.0-rc.1`, deduplicating
when they match, and invokes the verifier over all five targets.

### `EP-M4` documentation and delivery closure

Assigned: `GAP-DOCS`, `REQ-DOCS`; D-2, D-7, D-9.

1. `docs/whitaker-cli-design.md`: add a "Release artefacts" subsection under
   §Compatibility and migration. It covers:
   - the naming and layout table for both executables;
   - the shared leg with separate builds, and the feature-unification
     reason;
   - structural lockstep, the multi-package publication, and the first
     CLI-archive version;
   - the verification gates;
   - the deferred renames, with a link to their issue.
2. `docs/adrs/adr-0012-whitaker-cli-boundary.md`: add a dated entry to the
   existing `## Implementation note` section ("2026-MM-DD, roadmap 3.5.3"). It
   records that release archives exist from 0.4.0 onwards and that v0.3.0 is
   not backfilled. The decision text is unchanged.
3. `docs/migrations/0.4.0.md`: add the `installer_packaging` to
   `release_packaging` rename, the `ReleaseBinary` and `ReleaseVersion`
   arguments, and `#[non_exhaustive]`, with before-and-after snippets. Note that
   `cargo binstall whitaker` now installs a prebuilt binary.
4. `docs/users-guide.md`:
   - rewrite §The shortest path's closing paragraph and §Root CLI, making
     `cargo binstall whitaker` the primary install route from 0.4.0;
   - keep `cargo install --path .` for checkouts;
   - state that 0.3.0 still builds from source.
5. `docs/publishing.md`:
   - replace the "does not publish GitHub release archives" paragraph;
   - document the workspace version, the three-crate tag check, the
     re-runnable publication, the verified `package-root-cli`, the
     completeness gate, and the truthful fail-closed behaviour;
   - add the `verify-binstall-cli` check to "After publishing".
6. `docs/developers-guide.md`: in the helper-binaries and `verify-binstall`
   sections, document:
   - `--package`, `ReleaseBinary`, and `ReleaseVersion`;
   - the three new scripts and the `verify-binstall-local` job;
   - the reuse policy in `Interfaces and dependencies`.
7. `docs/whitaker-dylint-suite-design.md:1971`: update the module name.
8. `docs/repository-layout.md`: mention the new scripts if it lists
   `scripts/`. `docs/contents.md`: add this ExecPlan.
9. Open follow-up issues for:
   - the externally visible renames (D-2);
   - writer deduplication and reproducible installer archives (D-7);
   - the `--clobber` re-dispatch semantics.

   Link each from the design subsection. The fail-closed
   `release-compatibility` download condition was implemented in the 2026-12-18
   review repair, so it needs no follow-up issue. `EP-M4` item 6 documents the
   guard in `docs/developers-guide.md`.
10. `docs/roadmap.md`: mark 3.5.3 done (`[x]`) only after every acceptance
    item below passes. `INV-PUBLISHED` is post-release by construction and is
    stated as such.

Stale-claim search, excluding `docs/execplans/`:

```sh
rg -n '3\.5\.3|binstall archives are pending|not published until|installer_packaging' \
  docs README.md --glob '!docs/execplans/**'
rg -n 'fall(s)? back to (a )?(building|source)' docs README.md --glob '!docs/execplans/**'
```

Every hit is either updated or justified in `Decision log`.

## Milestones and plateaus

### `EP-M0`, feasibility probe

- Outcome: binstall 1.16.6's behaviour (already established on 2026-12-03),
  the run-time `--version` format, and the verified multi-package packaging
  time are known.
- Requirements: `AXIOM-BINSTALL-HTTPS` and `AXIOM-CARGO-MULTI`.
- Acceptance evidence: the probe transcripts in `Artefacts and notes`.
- Conformance check: no repository change.
- Recovery: none needed.
- Remaining gaps: everything.
- Compatibility decision: none.

### `EP-M1`, the packaging library and packager package either executable

- Outcome: `whitaker-package-installer --package whitaker …` writes a
  binstall-shaped `whitaker` archive. The installer archive is unchanged, and
  the release and dry-run callers pass `--package whitaker-installer`.
- Requirements: `GAP-PACKAGER`. Discharges `INV-NAME`, `INV-MEMBER`,
  `INV-NAMESPACE` (the Rust half), `INV-INSTALLER-STABLE` (the naming half), and
  `INV-VERSION-SAFE`.
- Acceptance evidence: the focused tests pass, with red evidence recorded and
  the seeded-fault obligations covered by the permanent rejection tests in
  `Artefacts and notes`. `make check-fmt`, `make lint`, `make test`, and
  `make test-doc` pass.
- Conformance check:
  - `REQ-INSTALLER-UNCHANGED` holds: the snapshot is unchanged.
  - D-3, D-10, and D-12 are followed.
  - The public API changes only within Constraint 7.
  - There is no trust-boundary or persisted-format change, and trace links
    are current.
- Recovery: revert the milestone's commits. The release workflow is then
  installer-only and correct.
- Remaining gaps: nothing builds `whitaker` in the release yet.
- Compatibility decision: none. The change is pre-1.0 and goes into the
  0.4.0 migration guide, and every caller is updated in the same commit.

### `EP-M2`, the release pipeline builds, checks, and publishes `whitaker`

- Outcome: a 0.4.0 tag would produce, check, upload, and publish the
  `whitaker` artefacts and crate. The dry run proves it on the host, and pull
  requests verify the three-crate package.
- Requirements: `GAP-BUILD`, `GAP-COMPAT`, `GAP-LOCKSTEP`, `GAP-PUBLISH`,
  and `GAP-PACKAGE-VERIFY`. Discharges `INV-LOCKSTEP`, `INV-RELEASE-COMPLETE`,
  `INV-PUBLISH-RERUN`, and `INV-NAMESPACE` (the glob half).
- Acceptance evidence: `make test-workflow-contracts` passes, including the
  refusal cases. `make release-installer-dry-run` and `make package-root-cli`
  pass as shown, and `make check-fmt`, `make lint`, and `make test` pass.
- Conformance check:
  - The installer build command names only the installer.
  - D-4 and D-11 are approved.
  - The glibc baseline is unchanged, and no new dependency is added.
  - The CI-cost tolerance is measured on the PR.
- Recovery: revert. `EP-M1`'s plateau is intact.
- Remaining gaps: binstall resolution is not yet exercised.
- Compatibility decision: none.

### `EP-M3`, binstall resolution verified

- Outcome: a pull request that breaks either table, the packager, or the
  synthesized-manifest path fails `verify-binstall-local`. The 0.4.0 release
  will prove `whitaker` binstall on three operating systems.
- Requirements: `GAP-VERIFY`. Discharges `INV-E2E` and `INV-CLI-FLOOR`, and
  wires `INV-PUBLISHED`, whose evidence waits for the release.
- Acceptance evidence:
  - the local positive and negative-control transcripts;
  - `make test-workflow-contracts`, `make check-fmt`, `make lint`, and
    `make test` pass;
  - the PR's `verify-binstall-local` job is green, and
    `verify-binstall-manifest` skips the root cell with the floor notice.
- Conformance check: the verification gates mirror the installer's
  (`REQ-MIRROR`), and the installer's `verify-binstall` job is untouched.
- Recovery: revert. `EP-M2` is intact.
- Remaining gaps: the `INV-PUBLISHED` evidence.
- Compatibility decision: none.

### `EP-M4`, documentation and closure

- Outcome: documentation describes the shipped state, the follow-up issues
  exist, and the roadmap item is done.
- Requirements: `GAP-DOCS` and `REQ-DOCS`.
- Acceptance evidence: `make markdownlint`, `make nixie`, and `make check-fmt`
  pass; the stale-claim search is clean; the four issues are linked; and
  roadmap 3.5.3 is `[x]`.
- Conformance check: ADR 0012's decision is preserved and a note is added,
  and every `Surprises` entry is reconciled.
- Recovery: documentation only.
- Remaining gaps: the `INV-PUBLISHED` evidence.
- Compatibility decision: none.

## Concrete steps

Working directory: the repository root of this worktree. Enable `pipefail` in
every shell that pipes a gate through `tee`. Log names follow
`/tmp/<action>-whitaker-3-5-3-publish-whitaker-release-artefacts.out`.

After each milestone, run the gate sequence sequentially. Sub-agents do not run
full gates; `scrutineer` may.

```sh
set -o pipefail
make fmt 2>&1 | tee /tmp/fmt-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make check-fmt 2>&1 | tee /tmp/check-fmt-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make lint 2>&1 | tee /tmp/lint-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make test 2>&1 | tee /tmp/test-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make test-workflow-contracts 2>&1 | tee /tmp/test-workflow-contracts-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make markdownlint 2>&1 | tee /tmp/markdownlint-whitaker-3-5-3-publish-whitaker-release-artefacts.out
make nixie 2>&1 | tee /tmp/nixie-whitaker-3-5-3-publish-whitaker-release-artefacts.out
```

Additional runs:

- `make test-doc` after `EP-M1`, because the naming doctests change.
- `make test NEXTEST_PROFILE=ci` once, before the PR is marked ready, for
  parity with CI.

Compiles queue behind the shared `build-limits` admission pool, and a waiting
build is not hung. Run long gates from the main session in the background with
a generous timeout. Check `build-limits-status` before blaming the candidate
for scattered failures.

Record red, green, and refactor evidence for each milestone in
`Artefacts and notes` as it happens.

## Validation and acceptance

The work is accepted when all of the following hold:

- Packaging a fake binary with `whitaker-package-installer`, passing
  `--package whitaker`, `--crate-version 0.4.0`,
  `--target x86_64-pc-windows-msvc`, `--binary-path <fake.exe>`, and
  `--output-dir d`, creates `d/whitaker-x86_64-pc-windows-msvc-v0.4.0.zip`. Its
  only entry is `whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe`.
- The same command with `--crate-version ../0.4.0` exits 1 with an
  invalid-release-version error and does not create `d`.
- `make release-installer-dry-run` on Linux creates both archives and both
  sidecars. `release_assets.py` reports the set complete, and the built
  `whitaker --version` prints `whitaker <workspace version>`.
- `make package-root-cli` verifies all three crates.
- On the host target, `scripts/verify_binstall_local.py` installs both packages
  from the dry run's output with the pinned `cargo-binstall` at the workspace
  version; its log shows only expected request paths, with matching hashes, and
  its negative control fails for the layout reason after the selected archive's
  200. Independently, the `verify-binstall-local` CI job packages both packages
  for all five targets at the workspace version and the hyphen-only pre-release
  `0.4.0-rc.1` (once each when they match) and verifies all five targets with
  the same script. The release boundary rejects `+` versions before
  publication; build-metadata rendering remains covered by the naming property.
- These new and changed tests pass, and each failed for the intended reason
  before its implementation:
  - `release_naming_properties`, `release_version_tests`, and the
    `release_binary` tests;
  - the new `installer_release.feature` scenarios and the packager CLI cases;
  - `release_cli_artefacts_contract_test.py`, `release_assets_test.py`,
    `publish_crates_test.py`, `verify_binstall_local_test.py`,
    `verify_binstall_runner_test.py`, and `root_package_contract_test.py`.
- Every pre-existing installer packaging, binstall, and release test passes,
  with unchanged expectations.
- `make check-fmt`, `make lint`, `make test`, `make test-doc`,
  `make test-workflow-contracts`, `make markdownlint`, and `make nixie` pass on
  the final tree.
- On the PR, `verify-binstall-local` and `verify-binstall-manifest` are green.
  The latter skips the root cell with the floor notice for 0.3.0.

Quality criteria:

- Tests: as above, under both the default and `ci` nextest profiles.
- Verification: `INV-NAME`, `INV-MEMBER`, `INV-NAMESPACE`,
  `INV-INSTALLER-STABLE`, `INV-VERSION-SAFE`, `INV-LOCKSTEP`,
  `INV-RELEASE-COMPLETE`, `INV-PUBLISH-RERUN`, `INV-CLI-FLOOR`, and `INV-E2E`
  are discharged with non-vacuity evidence. `INV-PUBLISHED` is wired, and its
  evidence follows the 0.4.0 release.
- Lint: `make lint` is clean, with no new `#[expect]` unless justified in
  place.
- Security:
  - the packager rejects path-escaping versions;
  - the local check binds only to `127.0.0.1` and deletes its throwaway key;
  - `publish_crates.py` sends no credential to the registry API and passes
    `CARGO_REGISTRY_TOKEN` only to `cargo`;
  - no new job receives more than read access through `GITHUB_TOKEN`.

## Idempotence and recovery

Every milestone is a sequence of ordinary commits, and re-running a gate is
safe. The dry run writes only to a temporary directory, or to an empty
`RELEASE_DIST_DIR` that the caller provides. The local binstall check:

- installs into a temporary `--root` with `--no-track`;
- binds `127.0.0.1` on an ephemeral port;
- removes its directory and key on exit, including on failure.

At release time, `publish_crates.py` makes the crates.io step safe to re-run.
Nothing in this plan pushes a tag, creates a release, or publishes a crate. If
a milestone fails its gates after three attempts at the same cause, stop,
record the state in `Progress` and `Decision log`, and escalate.

## Artefacts and notes

### Acceptance replay on 2026-12-21

At `a0f031895`, both local test profiles, doctests, 1,271 workflow tests,
formatting checks, lint, Markdown lint and Mermaid validation passed. Hosted
CI, Proofs and Verify binstall also passed.

A disposable archive of `335b0a8a4` with test overlays reproduced the following
results.

- All five installer naming snapshots matched the original packaging API
  with updates disabled. Commit `3df17277e` introduced the snapshots alongside
  the implementation. The separate pre-refactor commit required by EP-M1 is
  absent.
- Naming properties and installer scenarios failed to import release modules.
  The unit tests could not resolve `ReleaseBinary` and `ReleaseVersion`. The
  base accepted the invocation in `missing_package` and rejected all 11 new
  command-line cases at `--package`, before version validation. Four retained
  packaging cases passed.
- The release workflow contract exposed 15 failures across packaging, version
  alignment, publication, compatibility and binstall. Installer-only selection
  passed. The root package lacked the locked manifest check but preserved
  packaging order. Both verifier suites lacked `verify_binstall_artefacts`.
- With exit-code-2 stubs, 13 publication tests failed. The asset suite needed
  test constants and callable stubs to collect. Of 28 failures, 25 were stub
  exits. The others covered host-only completeness, documented `uv`
  prerequisites and the script interpreter.

This replay establishes suite-level failures. Historical evidence that each
test failed for its intended reason before implementation remains unavailable.
The user accepted this exception on 2026-12-22 (D-19).

### Review round 02 repairs (2026-12-18)

Assessment-ID `3-5-3-20261218-02`, base
`335b0a8a4480263e76313c5db51755bc344cc19a`, head
`b5a46d838e26d507bc7ae5931edf6b9f3ed89150`, plan blob
`1cb9138ae296e209686541fd9c31844f61daf445`. Findings and repairs:

1. Fail-closed release: added `Require successful build matrices` to
   `release-compatibility` (exits 1 unless both producer matrices succeeded),
   removed the silent early skip, and made `publish` require both producer
   results and compatibility to be `success`. Contract test:
   `release_fail_closed_contract_test.py`; opt-in healing test updated.
2. All-target local binstall: `verify-binstall-local` now packages host-built
   bytes for both packages and versions under all five target triples and runs
   the real binstall with no `--target` narrowing, so Windows `.zip` and `.exe`
   extraction is exercised. `release_cli_artefacts_contract_test.py` pins it.
3. Strict archive checker: `check_archive` now requires exactly one member
   total, a regular tar entry not GNU sparse, and a ZIP entry that is not a
   directory and (when Unix bits are present) has file type `S_IFREG`.
   Regression tests in `release_archive_members_test.py` cover extra tar
   directory, extra tar symlink, a sole tar directory, a GNU sparse tar entry,
   ZIP symlink, ZIP directory mode, and the DOS directory attribute. A contract
   test checks the producer guard runs before checkout and the compatibility
   steps.
4. Namespace proof: `tests/release_naming_support/mod.rs` derives every
   dependency prefix from the real embedded manifest via `parse_manifest` and
   `archive_filename`, stripping `v<version>.<ext>`; no dependency name is
   hard-coded. The prefix-freeness check consumes the real set.
5. Dispatch selector: `workflow_dispatch` gains the `verify` input matching
   `workflow_call` (`installer` default, `cli` selects the CLI job).
6. Additional evidence: four separate 256-case `proptest!` blocks, one per
   version class; all-ten process packager cases in
   `behaviour_release_packaging_cli.rs`; the `0.4.0-rc.1` vs `+b.5` conflict
   resolved in favour of hyphen-only for the real binstall check, with build
   metadata covered by the naming property; the local verifier's default of all
   five targets pinned by a CLI test; budget escalation recorded below;
   CI-duration comparison recorded below; seeded-fault obligations explicitly
   revised below.
7. Documentation truthfulness: `docs/publishing.md` now says a verification
   failure uploads nothing and a re-run completes a partial publication from an
   earlier upload failure; `scripts/publish_crates.py`'s docstring matches.
8. Budget escalation: rename-aware diff against `335b0a8a4` now has 76
   non-ExecPlan files, 5,903 net code lines, 4 configuration lines, 291
   documentation lines, and 41 snapshot/Dylint-configuration lines (the
   assessment measured 65 files and 5,104 net code lines before the split
   repairs at head `b5a46d838`; the code total rose because new sibling modules
   and tests were added, including `release_archive_members_test.py`). This
   exceeds the plan's 40-file and 2,200-line limits. The growth is
   review-driven verification scope and the mandated 400-line splits, not
   production code; the escalation is recorded here as required by Tolerances.
   Every changed code file is now under 400 lines (measured 2026-12-19 after
   the assessment-05 test split).
9. CI-duration comparison. Three most recent green `main` runs at the time of
   measurement: `50234076100` (windows-compat 73m07s, linux-full 18m34s),
   `49973378107` (linux-full 17m44s, windows-compat 1h55m56s), and
   `49937330270` (windows-compat 1h54m50s, linux-full 18m15s). Medians:
   windows-compat 1h54m50s, linux-full 18m15s. Branch head `b5a46d838` run
   `50381173453`: linux-full 17m40s, windows-compat 1h14m39s; verify-binstall
   run `50381172828` local job about 2m01s. Repair head `6035c4491` run
   `50425204183`: linux-full 17m53s, windows-compat 1h45m58s, coverage-check
   49m17s. All within the 10-minute windows-compat and 8-minute linux-full
   tolerances; the 30-minute local job limit is satisfied by the 2m03s
   `verify-binstall-local` job.

### Seeded-fault obligations revised (2026-12-18)

Review round 02 asked for the plan's seeded-fault results to be completed or
for the obligations to be explicitly revised. The shared compile-admission pool
was saturated, so manual source-mutation runs were not performed in this round;
the obligations are revised to the permanent tests below, which retain the same
rejection power and run in the normal suites:

- `INV-NAME`: the fixed literal rows for `0.0.0`, `0.4.0`, and
  `10.20.30-rc.1+build.5` cover all ten pairs. A `whitaker-cli` package name or
  a hard-coded `whitaker-installer` name fails the CLI rows and the manifest
  oracle; dropping `.exe` or swapping the Windows extension fails the fixed
  Windows rows. The four 256-case version-class properties cover the generated
  version space against the real manifests.
- `INV-MEMBER`: all ten process-level packager cases in
  `behaviour_release_packaging_cli.rs` assert the exact single member path,
  distinctive bytes, and `0o755` mode for Unix; a member under the wrong
  package directory fails the exact member-path assertion.
  `archive_entry_type_tests` keeps the sparse-entry rejection for both
  packages, and the escaping-version refusal is a process case.
- `INV-NAMESPACE`: the permanent tests
  `the_prefix_check_rejects_a_nested_pair` and
  `a_target_starting_with_installer_is_rejected_by_the_prefix_check` reject
  nested prefixes, and `release_prefixes_are_prefix_free` checks the real
  package, dependency, and bundle prefix set.

Planning probe (2026-11-27, `cargo-binstall` 1.22.0, in a scratch directory
under `/tmp`, since deleted). A fake `whitaker` script was packaged as
`whitaker-x86_64-unknown-linux-gnu-v0.3.0.tgz` with the real `bin-dir` layout,
and a synthesized manifest pointed `pkg-url` at a local server.

Plain HTTP:

```plaintext
WARN Fail to resolve the future err=Download(Remote(Http(HttpError { method: GET,
  url: "http://127.0.0.1:18765/whitaker-x86_64-unknown-linux-gnu-v0.3.0.tgz", … source: BadScheme })))
ERROR Fatal error: For crate whitaker: Fallback to cargo-install is disabled
```

HTTPS with `--root-certificates cert.pem`. The certificate was made with
`openssl req -x509 -newkey rsa:2048 -nodes -subj "/CN=127.0.0.1" -addext
"subjectAltName=IP:127.0.0.1" -addext "basicConstraints=critical,CA:FALSE"`.

```plaintext
WARN The package whitaker v0.3.0 (x86_64-unknown-linux-gnu) has been downloaded from 127.0.0.1
INFO   - whitaker => /tmp/binstall-probe-…/root/bin/whitaker
INFO Done in 833.482997ms
$ root/bin/whitaker
probe-whitaker 0.3.0
```

Negative control (`bin-dir = "{name}-{target}/{bin}{binary-ext}"`):

```plaintext
ERROR Fatal error: For crate whitaker: Fallback to cargo-install is disabled
exit=94
```

Feature unification on `6dfc244e` (2026-12-03), using the same command, reduced
to features of crates the installer already uses:

```plaintext
clap: +['env', 'string']
clap_builder: +['env', 'string']
num-traits: +['default']
serde_spanned: +['default']
toml_edit: +['serde']
```

The earlier measurement, on `755c1f2c` (2026-11-28,
`cargo tree --offline -e features --prefix
none --target x86_64-unknown-linux-gnu`).
This is the difference in the installer's feature set between running with
`-p whitaker-installer` alone and running with `-p whitaker` added:

```plaintext
> clap feature "env"
> clap feature "string"
> clap_builder feature "env"
> clap_builder feature "string"
> proc-macro2 feature "span-locations"
> syn feature "visit"
> toml v0.8.23
```

Release state on 2026-11-27:

- crates.io reports `whitaker` `max_version` 0.3.0.
- The v0.3.0 GitHub release has the installer, dependency-binary, and
  Clippy-snapshot assets, and no `whitaker-*` asset.
- `cargo publish --help` on the pinned toolchain (cargo 1.98.0-nightly)
  lists `-p, --package [<SPEC>]  Package(s) to publish`.

### Verification on 2026-12-03 (pinned `cargo-binstall` 1.16.6)

The scripts used live under `/tmp/whitaker-3-5-3-probe-scripts/` and are not
part of the repository. `cargo-binstall` 1.16.6 was installed into
`/tmp/binstall-1.16.6` with `--no-track`, and `--help` lists
`--root-certificates`.

Real GitHub and crates.io, host target, compile and quick-install disabled:

```plaintext
=== whitaker-installer@0.3.0
WARN resolve: When resolving whitaker-installer bin whitaker-package-installer is not found.
     But since it requires features release-tools, this bin is ignored.   (×4 helper bins)
WARN The package whitaker-installer v0.3.0 (x86_64-unknown-linux-gnu) has been downloaded from github.com
exit=0; whitaker-installer --version -> whitaker-installer 0.3.0
=== whitaker@0.3.0
tried …/download/v0.3.0/whitaker-x86_64-unknown-linux-gnu-v0.3.0.tar.gz
tried …/download/v0.3.0/whitaker-x86_64-unknown-linux-gnu-v0.3.0.tgz
ERROR Fatal error: For crate whitaker: Fallback to cargo-install is disabled
exit=94
```

The `whitaker` 0.3.0 crate on crates.io carries an older binstall table than
the repository. It uses
`pkg-url = ".../{name}-{target}-v{version}.{archive-format}"` and has only
`pkg-fmt = "zip"` in its Windows override. This confirms
`AXIOM-BINSTALL-VERSIONED`: each version ships its own table, and the
repository's current table first ships with 0.4.0.

Naming and layout against the real v0.3.0 release:

- every sidecar verifies with `sha256sum -c`;
- rendering both manifests by literal substitution gives exactly the five
  published `whitaker-installer-*` names, and no published `whitaker-*` names;
- each downloaded installer archive (`x86_64-unknown-linux-gnu`,
  `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`) has exactly one member, a
  regular file (`0o100755` in the tgz files) at the rendered `bin-dir` path;
- the 21 version-free prefixes in the real asset namespace, plus the five
  planned `whitaker-<t>-v` prefixes, contain no proper-prefix pair, which is
  `L-PREFIX`'s premise.

Local HTTPS end-to-end check. The archives were the real installer archives, and
`whitaker` archives built in the packager's layout. The manifests were
synthesized from the real ones with only the origin rewritten.

```plaintext
whitaker-installer@0.3.0 x86_64-unknown-linux-gnu: exit=0 installed=['whitaker-installer']
whitaker-installer@0.3.0 aarch64-apple-darwin:     exit=0 installed=['whitaker-installer']
whitaker-installer@0.3.0 x86_64-pc-windows-msvc:   exit=0 installed=['whitaker-installer.exe']
installer host binary sha256 matches packaged member: True
whitaker@0.4.0 x86_64-unknown-linux-gnu:           exit=0 installed=['whitaker']
whitaker@0.4.0 x86_64-pc-windows-msvc:             exit=0 installed=['whitaker.exe']
whitaker@0.4.0-rc.1+b.5 x86_64-unknown-linux-gnu:  exit=0 installed=['whitaker']
whitaker@0.4.0-rc.1+b.5 x86_64-pc-windows-msvc:    exit=0 installed=['whitaker.exe']
installed bytes == packaged payload (both versions): True
negative control (corrupt bin-dir) whitaker@0.4.0: exit=94 after GET …-v0.4.0.tgz -> 200
RESULT OK
```

Every case logged two GETs of the expected path, both 200. The first is
binstall's probe, which it aborts, so the server saw a `BrokenPipeError`. No
other path was requested. The `+` in `0.4.0-rc.1+b.5` reached the server
unencoded.

Superseded on 2026-12-16 and reconfirmed in review round 02: the `+b.5` rows
above did not reproduce against the real crate metadata. binstall strips SemVer
build metadata from the version it resolves, requesting `v0.4.0-rc.1` while the
synthesized archive was named `v0.4.0-rc.1+b.5`, so the fetch 404ed and fell
back. The local job and script now use the hyphen-only `0.4.0-rc.1`; do not
cite the `+b.5` rows as evidence for build-metadata handling. The naming
property's fixed row covers `+` rendering without binstall. Assessment
`3-5-3-20261219-03` confirmed the real path cannot fetch `+` archives, so the
release boundary now rejects build-metadata versions outright instead of
relying on rendering tests.

Release-workflow parity: `git diff 755c1f2c origin/main` is empty for
`release.yml`, `verify-binstall.yml`, the packaging modules,
`installer/Cargo.toml`, and `scripts/check-release-published.sh`. The plan's
citations still hold: the matrix at `release.yml:30-39`, the download condition
at `:253`, the tag check at `:374-392`, `--clobber` at `:509`, and the
publication at `:520-527`. `ci.yml` now calls `make package-root-cli` at line
613, `publish-check` at 616, `install-smoke` at 839, and
`release-installer-dry-run` at 842.

### Implementation notes (2026-12-16)

- `EP-M1` code: `installer/src/release_binary.rs` (closed `ReleaseBinary`),
  `installer/src/release_version.rs` (validated `ReleaseVersion`), and
  `installer/src/release_packaging.rs` (renamed from `installer_packaging.rs`,
  D-12). The packager gained a required `--package` and a `CliError::Version`
  arm. `release_packaging_snapshot_tests.rs` is the pre-refactor guard; its
  snapshot is generated by
  `INSTA_UPDATE=always cargo test -p whitaker-installer --lib release_naming`.
- `EP-M2` scripts: `release_assets.py`, `publish_crates.py`, and
  `verify_binstall_local.py`. `release.yml` now builds `-p whitaker` separately
  and packages both executables, checks three-package lockstep in the leg and
  the tag, runs `check-complete` before upload, and publishes through
  `publish_crates.py`. `release-compatibility` selects, checks, runs, and
  version-compares the CLI archive (`$cli --version`).
- `EP-M3`: `verify-binstall.yml` gained `verify-binstall-cli` (with a `verify`
  input so one reusable workflow serves both callers), a `package` matrix
  dimension on `verify-binstall-manifest`, and `verify-binstall-local` with its
  negative control. `release.yml` calls `verify-binstall-cli` after `publish`.
- The local binstall check passes the release version explicitly into
  `synthesize_manifest`, because a member manifest inherits its version from
  the workspace and cannot derive it.
- `INV-NAME`/`INV-NAMESPACE` tests are `tests/release_naming_properties.rs`;
  the workflow contract tests are `release_cli_artefacts_contract_test.py`,
  `release_assets_test.py`, `publish_crates_test.py`,
  `verify_binstall_local_test.py`, and `verify_binstall_runner_test.py`.
  `root_package_contract_test.py` moved to the verified three-crate
  `package-root-cli` (D-11).

### Assessment-06 evidence checks (2026-12-20)

Assessment `3-5-3-20261219-06` found no further implementation defects and
asked for four acceptance-evidence checks before treating the whole plan as
discharged. The checks below were recorded on base
`335b0a8a4480263e76313c5db51755bc344cc19a` and the repair head
`309254efa12e6346852253c7e3c5b5a8efe45737`.

- **Red stage.** At base `335b0a8a4`, `git cat-file -e` exits 128 for the new
  modules and suites `installer/src/release_binary.rs`,
  `installer/src/release_version.rs`, `installer/src/release_packaging.rs`,
  `installer/src/release_version_tests.rs`,
  `installer/src/release_packaging_archive_tests.rs`,
  `installer/src/release_packaging_tests.rs`,
  `installer/tests/behaviour_release_packaging_cli.rs`,
  `scripts/release_assets.py`, `scripts/publish_crates.py`,
  `scripts/verify_binstall_local.py`, `tests/release_naming_properties.rs`,
  `tests/workflow_contracts/release_assets_test.py`,
  `tests/workflow_contracts/publish_crates_test.py`,
  `tests/workflow_contracts/verify_binstall_local_test.py`, and
  `tests/workflow_contracts/release_cli_artefacts_contract_test.py`. The base
  packager CLI (`installer/src/bin/package_installer_bin.rs`) has no
  `--package` argument, and `git grep` finds no `ReleaseBinary`,
  `ReleaseVersion`, `release_packaging`, or `binstall_metadata::release_for`
  symbol. The new tests therefore cannot compile or collect against the base
  tree. `installer/src/archive_entry_type_tests.rs`,
  `installer/tests/features/installer_release.feature`, and
  `installer/tests/behaviour_installer_release.rs` exist at base, but their new
  package-parametrized cases and scenarios exercise the absent surfaces. An
  executed red-stage reproduction in a disposable archive of base `335b0a8a4`
  (`/tmp/pr688-red-base`) with only the new workflow-contract test files copied
  in makes pytest exit 2 during collection (`FileNotFoundError` for
  `scripts/release_assets.py` and `ModuleNotFoundError` for
  `verify_binstall_artefacts`); copying the updated
  `root_package_contract_test.py` yields one failure because the base
  `package-root-cli` selects only `whitaker`. Rust red-stage evidence remains
  base-tree absence and compile-time impossibility, not executed transplanted
  test failures.
- **Standalone packaging time.** `time make package-root-cli` on a clean
  checkout of the repair head completed in 10m 22s (`elapsed=622.479s`,
  2026-12-20T04:16:24Z to 2026-12-20T04:26:46Z), verifying all three crates;
  output is in `/tmp/package-root-cli-pr688.out`.
- **Default-profile test result.** With no `NEXTEST_PROFILE` set, the focused
  installer release/archive lib tests pass 76/76 and root
  `release_naming_properties` passes 11/11. A whole-workspace local `make test`
  reached the background command's 2-hour limit during compile-contract warmup
  under the shared admission queue with no test failure recorded; hosted
  `coverage-check` executes `make coverage` under the default profile (it
  excludes some compile-contract tests, which `windows-compat` runs under
  `make test NEXTEST_PROFILE=ci`). The full uninstrumented default-profile
  `make test` was not completed locally.
- **Host dry-run-to-binstall transcript.** On host target
  `x86_64-unknown-linux-gnu`,
  `make release-installer-dry-run RELEASE_DIST_DIR=/tmp/pr688-dry-run-dist`
  created both archives and both `.sha256` sidecars, `release_assets.py`
  reported `complete (1 target(s), 2 archive(s), 2 checksum(s))`, and
  `whitaker --version` printed `whitaker 0.3.0`. Then
  `scripts/verify_binstall_local.py --dist /tmp/pr688-dry-run-dist
  --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml --target
  x86_64-unknown-linux-gnu --binstall /tmp/binstall-1.16.6/cargo-binstall`
  (pinned `cargo-binstall` 1.16.6) exited 0 and reported
  `installed for whitaker-installer, whitaker at ('0.3.0',)`; the same command
  with `--negative-control` exited 0 and reported
  `negative control passed for whitaker-installer, whitaker at ('0.3.0',)`
  after the selected archive's 200 and exit 94 on the corrupted `absent-dir`
  layout. Logs: `/tmp/dry-run-pr688.out`,
  `/tmp/verify-binstall-positive-pr688.out`, and
  `/tmp/verify-binstall-negative-pr688.out`.
- **PR description D-12 summary.** The live PR body applies
  `#[non_exhaustive]` only to `ReleasePackagingError`, matching the
  implementation, plan, and migration guide.

## Interfaces and dependencies

At the end of `EP-M1`, the `whitaker_installer` crate exposes:

```rust
// installer/src/release_binary.rs
pub enum ReleaseBinary { Whitaker, WhitakerInstaller }
impl ReleaseBinary {
    pub const ALL: [ReleaseBinary; 2];
    pub const fn package_name(self) -> &'static str;
    pub const fn bin_name(self) -> &'static str;
}

// installer/src/binstall_metadata.rs
pub fn release_for<'a>(
    binary: ReleaseBinary,
    version: &'a ReleaseVersion,
    target: &'a TargetTriple,
) -> BinstallRelease<'a>;

// installer/src/release_version.rs
pub struct ReleaseVersion(String);
impl TryFrom<&str> for ReleaseVersion { type Error = InvalidReleaseVersion; }
impl TryFrom<String> for ReleaseVersion { type Error = InvalidReleaseVersion; }
impl ReleaseVersion { pub fn as_str(&self) -> &str; }
pub struct InvalidReleaseVersion { pub version: String, pub reason: &'static str }

// installer/src/release_packaging.rs (renamed from installer_packaging.rs)
pub struct ReleasePackageParams {
    pub binary: ReleaseBinary,
    pub version: ReleaseVersion,
    pub target: TargetTriple,
    pub binary_path: Utf8PathBuf,
    pub output_dir: Utf8PathBuf,
}
pub struct ReleasePackageOutput { pub archive_path: Utf8PathBuf, pub archive_name: String }
#[non_exhaustive]
pub enum ReleasePackagingError { Io(std::io::Error), BinaryNotFound(Utf8PathBuf), Zip(zip::result::ZipError) }
pub fn archive_filename(binary: ReleaseBinary, version: &ReleaseVersion, target: &TargetTriple) -> String;
pub fn inner_dir_name(binary: ReleaseBinary, version: &ReleaseVersion, target: &TargetTriple) -> String;
pub fn binary_filename(binary: ReleaseBinary, target: &TargetTriple) -> String;
pub fn archive_format(target: &TargetTriple) -> ArchiveFormat; // unchanged
pub fn package_release_binary(params: &ReleasePackageParams)
    -> Result<ReleasePackageOutput, ReleasePackagingError>;
```

Ownership and reuse policy:

- `release_binary` owns the identity of the two Whitaker executables, free of
  CLI and metadata concerns.
- The packager binary owns its CLI-only `PackageArg` value enum and maps it to
  `ReleaseBinary`.
- `release_version` owns release-version validation.
- `release_packaging` owns archive naming and layout for those executables.
- `binstall_metadata` owns the template constants and expansion, and
  translates a `ReleaseBinary`, version, and target into `BinstallRelease`
  through `release_for`.

The workflow and Makefile reach packaging only through the packager binary;
tests may call the library directly. No workflow step computes an archive name
by hand, with two exceptions:

- the `release-compatibility` selection globs, which `INV-NAMESPACE` pins;
- `release_assets.py`, whose expected-name scheme is pinned against the Rust
  library by its tests. The tests compare its output for all ten pairs with
  names produced by the packager in a fixture.

Dependency binaries keep `dependency_packaging` (D-7).

Packager command line at the end of `EP-M1`:

```plaintext
whitaker-package-installer --package <whitaker|whitaker-installer> \
  --crate-version <VERSION> --target <TRIPLE> --binary-path <PATH> --output-dir <DIR>
```

New scripts. All use `uv run --script`, Python 3.13 or later,
`dependencies = []`, and `argparse`:

- `scripts/release_assets.py` with four subcommands:
  - `check-archive ARCHIVE --member PATH`;
  - `check-complete DIST --version V`;
  - `cli-archives-expected V`, which prints `expected=true|false`;
  - `manifest-version MANIFEST`, which prints `version=V` from
    `[workspace.package]` and fails unless the manifest's package inherits
    it.

  All exit 1 with a named reason on failure, and 2 on usage errors. Its pure
  layout/checksum rules live in `release_asset_layout.py` and its SemVer and
  manifest rules in `release_asset_versions.py`.
- `scripts/publish_crates.py --package NAME… --version V`, with an optional
  `--registry-api URL` (tests only) and `--dry-run`.
- `scripts/verify_binstall_local.py`. It takes `--dist DIR`,
  `--root-manifest PATH`, and `--installer-manifest PATH`, with optional
  repeatable `--version VERSION` and `--target TRIPLE` (both default to their
  full sets), `--binstall PATH`, and `--negative-control`. Its per-case command
  and assertions live in `verify_binstall_runner.py`, beside the existing
  `verify_binstall_artefacts.py` and `verify_binstall_server.py`.

Dependencies: no new runtime dependency. `googletest` and `pretty_assertions`
become dev-dependencies of `whitaker-installer`, at workspace versions 0.14.3
and 1.4.1. The CI tools are `cargo-binstall` 1.16.6 through the pinned
`taiki-e/install-action` (or the version `EP-M0` decides on for the local
check), the runner image's `openssl`, `setup-rust`, and `setup-uv`.

## Revision note

- 2026-11-27: initial draft from Wyvern reconnaissance, crates.io and GitHub
  release checks, and the binstall HTTPS probe.
- 2026-11-28: community-of-experts review applied (D-13). Main changes:
  - separate installer and CLI builds, because feature unification was
    confirmed locally;
  - structural lockstep through `version.workspace`, which replaces the
    planned version script;
  - a re-runnable multi-package crates.io publication (D-4), and verified
    multi-package packaging on pull requests (D-11, new);
  - a version floor in place of "skip if absent" (D-6);
  - new `release_binary` and `release_version` modules, and the Rust
    packaging surface renamed for 0.4.0 (D-12, new);
  - `L-PREFIX` replaces the incorrect shared-version argument in D-8;
  - oracles that read names from the manifests, non-vacuity mechanisms that
    work in proptest and Hypothesis, and harness-tested release scripts that
    use only the standard library;
  - a Linux-only, path-narrowed local binstall job that asserts request
    paths and hashes, and a separate post-publication CLI job.

  The milestone order is unchanged. The scope grows by D-11, the renames, and
  three scripts in place of two, and the code budget rises from 2,000 to 2,200
  lines accordingly. Awaiting user approval.
- 2026-12-03: the user accepted D-4, D-5, D-11, and the D-12 API break. The
  branch was rebased onto `main` at `6dfc244e`; the release surfaces are
  unchanged, and the context line numbers are refreshed.
  - The pinned `cargo-binstall` 1.16.6 was verified against GitHub, crates.io,
    and a local HTTPS server, together with artefact naming and layout against
    the real v0.3.0 release. That retires the 1.16.6 risk and answers
    `EP-M0` question 1.
  - Plan changes: `INV-E2E` now accepts binstall's two GETs per asset and
    covers all five targets through `--targets`, which closes the
    Windows/macOS naming gap before publication.
  - Constraint 2's feature list was re-measured, and Constraint 6 gains the
    Ruff gate.

  Milestone order, interfaces, and budgets are unchanged.
