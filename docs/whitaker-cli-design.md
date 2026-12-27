# Whitaker Command Line Interface (CLI) design

## Context and problem statement

Whitaker currently presents a split public user experience. The documented
happy path installs `whitaker-installer`, runs that installer, and then relies
on generated `whitaker` and `whitaker-ls` wrapper scripts.[^1] The installer
also owns Dylint dependency installation, workspace cloning or updating,
library builds, staging, and wrapper generation. That design works, but it
exposes the implementation mechanism rather than a coherent product surface.

The current documentation also leaves the status of experimental lints
ambiguous. The original design document framed Bumpy Road as experimental,
while the user guide lists `bumpy_road_function` among shipped lints, and the
installer currently reports that there are no experimental lints in the
release.[^1][^2] The new CLI should remove that ambiguity entirely.

This document defines a single public `whitaker` executable that manages
Whitaker lint bundles, Dylint dependencies, configuration discovery, and
diagnostics directly. The design treats localization and accessibility as
first-class concerns rather than optional polish.

## Goals

- Present one public executable for the Whitaker core lint suite.
- Make `whitaker check` the default path for humans and automation.
- Preserve Dylint's toolchain-specific dynamic library model without exposing
  wrapper scripts.
- Replace the current experimental-rule ambiguity with a stable, explicit rule
  selection model.
- Standardize configuration across CLI flags, environment variables, and
  `whitaker.toml`, the canonical TOML (Tom's Obvious Minimal Language)
  configuration file, using
  [`ortho_config`](https://github.com/leynos/ortho-config) (`ortho_config`).[^4]
- Ensure help text, diagnostics, progress reporting, and machine-readable
  output remain localizable and accessible.

## Non-goals

- Replacing Dylint's underlying loading mechanism.
- Collapsing all toolchain-specific artefacts into one universal binary.
- Making `ALL` the default rule baseline.
- Preserving generated wrapper scripts as a long-term public interface.

## Design principles

- `whitaker` is the product, while Dylint remains the mechanism.
- Command names, rule codes, manifest keys, and JSON fields are stable and are
  never translated.
- Human-facing prose is localizable, with `en-GB` as the fallback locale.
- Output never relies on colour, position, or animation alone to convey state.
- CLI flags override environment variables, and environment variables override
  configuration files.
- Stable defaults should remain stable across upgrades, while opt-in modes may
  expose more aggressive behaviour.

## Public CLI surface

The target public surface for the core suite is:

```plaintext
$ whitaker --help
Usage: whitaker <COMMAND>

Commands:
  check     Run Whitaker core lints
  install   Install or repair Whitaker dependencies and lint bundles
  ls        Show installed lints, bundle metadata, and effective enablement
  doctor    Diagnose config, toolchain, dependencies, bundles, and recent failures
  rewrite   Discover, validate, inspect, and apply ownership rewrites
  help      Print this message or the help of the given subcommand
```

The `rewrite` command family includes `whitaker rewrite check`,
`whitaker rewrite diff`, `whitaker rewrite apply`, and
`whitaker rewrite explain <REWRITE-ID>`, as specified by RFCs 0007–0009.
`rewrite check` is the public rewrite discovery and compiler-validation
workflow. The `rewrite-scan` name is reserved for its internal lint-session
phase; it is not a public command or an alias for `whitaker check`.

`whitaker rewrite check` creates temporary session files and runs Cargo and
compiler processes while leaving user source untouched. Network denial and
session-directory write confinement apply to the complete checker process tree,
including build scripts, procedural macros, and compiler wrappers. The command
fails before starting Cargo if the platform cannot enforce that policy.

The first delivery in roadmap item 3.5.1 implements `install`, `ls`, root
help/version, and legacy Dylint argument forwarding. This transitional surface
is recorded in [ADR 0012](adrs/adr-0012-whitaker-cli-boundary.md). The staged
status of the other commands is explicit:

| Command or behaviour | Status                                                     |
| -------------------- | ---------------------------------------------------------- |
| `whitaker install`   | Implemented by the shared installer orchestration.         |
| `whitaker ls`        | Implemented with the installer's current inventory output. |
| `whitaker --all ...` | Forwarded to `cargo dylint` for compatibility.             |
| `whitaker check`     | Implemented; configuration surface is item 3.5.4.          |
| `whitaker doctor`    | Planned for a later CLI phase.                             |

The root package owns the real `whitaker` executable. The existing
`whitaker-installer` binary remains functional and keeps its current wrapper
generation behaviour during this migration. A root `whitaker install` call uses
the same installation flow but writes no compatibility scripts at all. It must
not create a wrapper named `whitaker` over the executable, and it cannot create
the lister either: the generated `whitaker-ls` script shells out to
`whitaker-installer run`, which a root install has no reason to assume is
present. The root CLI's own `whitaker ls` subcommand provides the same listing,
so the installer's generated lister remains available only through the legacy
`whitaker-installer` binary.

### Legacy Dylint forwarding

The compatibility requirement is to preserve existing calls such as
`whitaker --all`, including the repository's Makefile and CI invocations. The
legacy route keeps its arguments and exit status unchanged, but prints one
notice when its own arguments — those before the `--` that introduces Cargo
arguments — carry `--all`:

```text
warning: legacy `whitaker --all` loads every lint library; `whitaker check --all` selects the whole workspace
```

The notice names the selection difference between the two routes and is
suppressed by `-q`. When the first non-global argument is not `install`, `ls`,
`check`, root help, or root version, the root executable passes every argument
after its own executable name to `cargo dylint` in order. This includes the
`--` separator and any arguments after it. The exit status from `cargo dylint`
is returned to the caller; a failure to start the subprocess is an operational
error with exit code 1. Root help and version are handled by Whitaker only when
they precede a Dylint option, so `whitaker --all --version` reaches Dylint.

The forwarded invocation runs through the installed bootstrap rather than
starting `cargo dylint` directly. The bootstrap exports the verified Clippy
snapshot and the managed driver slot, and serializes a cold driver build, so a
first run behaves the same whether it is started by `whitaker` or by
`whitaker-installer run`. The root CLI passes the library directory the
bootstrap records, which is the one `whitaker check` uses, and a non-empty
`DYLINT_LIBRARY_PATH` stays authoritative.

When no bootstrap has been recorded, forwarding starts `cargo dylint` directly
with the same resolved library path. A source checkout or a manually configured
`DYLINT_LIBRARY_PATH` therefore keeps the legacy behaviour, and there is no
installed bootstrap for that path to bypass. A record that exists but cannot be
read is not treated as absent: the bootstrap reports the defect instead of
falling back silently.

The subprocess port carries the native `i32` exit code through the root exit
policy. This preserves the full 32-bit status reported on Windows; Unix signal
termination continues to map to the conventional `128 + signal` shell status.

The root executable installs the process-wide `tracing` subscriber before
routing, because the installer library must not install one for its host. The
policy matches the installer binary: `-q` admits only errors, any `-v` admits
debug, and the default admits warnings. Configuring it before routing means a
forwarded invocation honours those flags even though it never reaches the clap
parser.

This is `CLI-REQ-FWD`, a compatibility requirement derived from the existing
user workflow rather than an upstream CLI specification. Removing forwarding is
deferred until roadmap item 3.9.3, after `whitaker check` supersedes it.

## Accessibility and localization requirements

Localization and accessibility should shape the CLI contract from the first
release of the unified binary.

- Every human-facing string, including `--help`, install progress, failure
  summaries, and `doctor` advice, should be localizable.
- Rule codes, lint names, selectors, manifest schema fields, exit codes, and
  JSON keys must remain language-neutral and stable across locales.
- `en-GB` should be the fallback locale, with compatibility support for the
  existing `DYLINT_LOCALE` setting during the migration window.[^1]
- Text output must use explicit status words such as `enabled`, `disabled`,
  `warning`, and `error`; colour may reinforce status, but colour must never be
  the only signal.
- Progress rendering should default to line-oriented output. Animated spinners
  should be avoided by default because they degrade screen reader behaviour and
  create noisy logs. A plain progress mode should always be available.
- Commands that produce operational state summaries should support `--json`,
  emitting JSON (JavaScript Object Notation). `whitaker ls` must support
  `--json`, and `whitaker doctor` should support it as well for accessibility
  tooling, shell automation, and agent workflows.
- Narrow terminals should render block-oriented summaries instead of depending
  on fixed-width column layouts.

The design therefore standardizes the following shared output controls for
human-facing subcommands:

```plaintext
Common options:
  --locale <LOCALE>         Override the configured locale
  --colour <WHEN>           auto | always | never
  --progress <MODE>         auto | plain | off
  -q, --quiet
  -v, --verbose...
```

`--json` is intentionally not a global option. It should be exposed on
`whitaker ls`, `whitaker doctor`, and every rewrite subcommand: `check`, `diff`,
`apply`, and `explain`. Rewrite JSON output is versioned and includes the
subcommand's relevant plan, validation report, application result, diff, or
explanation.

## `whitaker check`

`whitaker check` should be the default working path:

```plaintext
cargo binstall whitaker
whitaker check
```

If Dylint dependencies or Whitaker lint bundles are missing, `check` installs
them lazily and then runs. That produces a working out-of-the-box path for
interactive use, while still allowing explicit provisioning through
`whitaker install`.

Roadmap item 3.5.2 implements routing, lazy repair, `--no-install`, forwarded
Cargo arguments and the exit contract. The configuration and selection flags
shown below remain for roadmap item 3.5.4.

Readiness is the bootstrap preflight, not a separate probe. The preflight asks
whether the recorded installation has its metadata, its library directory, its
Clippy snapshot, and the Dylint release it was built for; `check` then requires
that directory to name exactly one `whitaker_suite` library. The exactly-one
rule is Dylint's own: `cargo dylint --lib=whitaker_suite` exits `1`, the status
it also uses for a lint denial, when the name resolves to two libraries. Dylint
also rejects a list whose entries are not absolute paths naming existing
directories, and it discovers candidates by file name, so a suite-named entry
that is not a loadable library fails the same way. `check` therefore validates
every entry and counts distinct discovered libraries, and refuses a list that
breaks either rule. A recorded directory that names more than one suite is
refused as a provisioning defect, and the run re-checks the same rule
immediately before starting the child, because a second suite can appear after
readiness. The re-check applies the rule to the route that approved the path,
which the prepared value carries: a recorded directory is held to
`provision.refused` or `provision.not-converged`, while a user-managed path
keeps `provision.user-path`. Refusing the user's own directory under the repair
key would name a repair that never ran and could not have helped. Three
outcomes follow:

- *Ready*: Dylint runs with Whitaker's own options and the caller's arguments.
- *Not ready, repair allowed*: `check` announces the repair on standard error,
  takes the installation lock, preflights again, and runs the installer with
  `no_update` set, so repair fills a gap rather than silently upgrading a
  managed clone. A concurrent repair that already converged is not repeated. A
  fresh preflight that still fails is `provision.not-converged`; an installer
  failure is `provision.repair-failed`.
- *Not ready, repair refused*: `--no-install`, or any non-empty library path
  the user set, refuses without provisioning. The key is `provision.user-path`
  when the user's path is itself the defect — none, several, or an entry Dylint
  cannot search — and `provision.refused` otherwise. That includes a recorded
  snapshot that has gone while the user's path is valid: the policy forbids
  repair whenever the variable is set, so the remedy is an explicit
  `whitaker install` or unsetting it. A user-path defect found by the run
  re-check is refused the same way, with no repair spent.

A user-managed `DYLINT_LIBRARY_PATH` overrides the libraries Dylint loads but
not the bootstrap: when a recorded installation exists, the snapshot and driver
still come from it, because only the library directory is the user's to choose.

Standard output belongs to the Dylint child. The repair notice, the
built-driver notice and every reason key are written to standard error, so
`whitaker check -- --message-format=json` can be piped without filtering.

### Check telemetry

`src/adapters/check/telemetry.rs` records the `check` boundary. Every label is
drawn from a closed set, so cardinality cannot follow a user's filesystem or an
error message:

| Metric                    | Label      | Meaning                                                                                    |
| ------------------------- | ---------- | ------------------------------------------------------------------------------------------ |
| `whitaker.check.refusals` | `reason`   | Invocations refused because the installation needed provisioning, by repairable reason.    |
| `whitaker.check.repairs`  | `outcome`  | Repair requests, by whether the installer returned success; not a count of installations.  |
| `whitaker.check.outcomes` | `decision` | Invocations that failed after readiness was settled, by decision label; refusals excluded. |

The `whitaker.check` span covers one invocation and carries `operation`, plus
`repair_ms` once a repair has run. The `check decision` event is `info` for a
completed lint run and `warn` for every other branch. `repair completed` carries
`outcome` and `elapsed_ms`, and `repair_ms` is recorded on the span; the
duration is never a metric label.

Events and metrics have different default visibility in the root binary. It
installs a tracing subscriber (`src/diagnostics.rs`), so the `warn` events are
emitted by default and `-v` raises the level to `debug`, which includes the
`info` events. It installs no metrics exporter, so the counters are inert there
until an embedding application supplies a recorder. Visibility is therefore per
signal: `warn` events by default, `info` events with `-v`, and metrics only
when a recorder is installed.

The shipped surface today is `--no-install`, the Cargo selection flags
described in §Selection is Cargo's, and the Cargo suffix after `--`;
`whitaker check --help` prints the exit table after its help text. The block
below is the proposed surface for roadmap item 3.5.4, not what the parser
accepts now: `--build-from-source`, the rule selectors, and the general
controls are rejected until that item lands. `--offline` is already shipped and
is Cargo's, so item 3.5.4's install-offline behaviour must not reuse that
spelling; it needs a name that cannot be mistaken for Cargo's option.

```plaintext
Proposed surface (roadmap item 3.5.4):
Usage: whitaker check [OPTIONS] [-- <cargo args...>]

Rule selection:
  --select <SELECTOR[,SELECTOR...]>
  --ignore <SELECTOR[,SELECTOR...]>
  --extend-select <SELECTOR[,SELECTOR...]>
  --experimental

Install behaviour:
  --no-install
  --build-from-source

General:
  --config <PATH>
  --locale <LOCALE>
  --colour <WHEN>
  --progress <MODE>
  -q, --quiet
  -v, --verbose...
```

`check` forwards trailing arguments after `--` verbatim as Cargo arguments to
the underlying `cargo check`: the invocation is
`cargo dylint <Whitaker options> -- <caller arguments>`. The guarantee ends at
Dylint's own parser: Dylint 6.3.0 receives the trailing arguments as UTF-8
strings, so a non-UTF-8 Unix path cannot reach Cargo through this route. The
Whitaker options are a closed set, `--lib=whitaker_suite` and `--no-metadata`,
and never `--all`: `--all` would also load whatever libraries the caller's
workspace metadata names, and a library path with no suite in it would exit `0`
having run no lints, while `--no-metadata` stops a workspace that built its own
`whitaker_suite` from shadowing the recorded library. Each option renders as a
single argument that is never `--`, so the first separator in the vector is
always Whitaker's.

#### Selection is Cargo's

`whitaker check` selects packages, targets and features exactly as
`cargo clippy` does, and for the same reason: a user who knows Clippy should
not have to learn a Whitaker spelling, and a selection that quietly differs
turns a green gate into a false clean. The native surface is Clippy's:

| Group    | Flags                                                                                                                                           |
| -------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Packages | `-p`, `--package <SPEC>` (repeatable, pkgid specs and globs), `--workspace`, `--exclude <SPEC>`, `--all`                                        |
| Targets  | `--lib`, `--bins`, `--bin <NAME>`, `--tests`, `--test <NAME>`, `--examples`, `--example <NAME>`, `--benches`, `--bench <NAME>`, `--all-targets` |
| Features | `--features <FEATURES>` (`-F`), `--all-features`, `--no-default-features`                                                                       |
| Build    | `--manifest-path <PATH>`, `--target <TRIPLE>`, `--profile <NAME>`, `--release` (`-r`), `--locked`, `--frozen`, `--offline`, `-j`/`--jobs <N>`   |

They are parsed by Whitaker, then re-emitted after Whitaker's own `--` in a
fixed order that leaves every value untouched. Cargo is the only owner of what
they mean: Whitaker duplicates neither the package matcher nor the selection
defaults, and an invalid combination such as `--exclude` without `--workspace`
reaches Cargo and keeps Cargo's own status and diagnostic.

Two options are exceptions because Dylint's own invocation constrains them.
`--manifest-path` is emitted before Whitaker's separator as Dylint's own
option: Dylint reads its target directory from the manifest before it forwards
anything after `--`, and its help requires the option before the separator when
the manifest carries metadata. Dylint also adds that option to the
`cargo check` it builds, so Whitaker must not repeat it in the suffix.
`--target-dir` is refused with a usage error instead: Dylint always injects its
own target directory and Cargo rejects a second occurrence, so Whitaker cannot
honour the override without patching Dylint. The refusal names that reason
rather than letting a doomed run start.

`--all` is Cargo's deprecated alias for `--workspace`; it is forwarded as
itself, and Whitaker prints
`warning: --all is deprecated in favour of --workspace` on standard error when
the invocation is not quiet. Cargo 1.98 documents the alias but emits no
runtime warning of its own, so the notice belongs to Whitaker; it also prevents
confusion with the legacy `whitaker --all`, which means "load every lint
library" rather than "select the workspace". Lint selection never reuses a
Cargo flag name: roadmap item 3.6 selects rules with `--select ALL` and family
selectors.

With no package flag, Cargo selects the packages for the run from its own
default, and Whitaker never computes that set. The `-v` listing reads
`workspace_default_members` from `cargo metadata` for the invocation's
directory, the same answer Cargo uses, so the advisory display cannot drift
from the selection it describes:

| Invocation context                           | Default selection                                |
| -------------------------------------------- | ------------------------------------------------ |
| Inside a member package                      | That package                                     |
| At a workspace root with a root package      | The root package, or `default-members` where set |
| At the root of a virtual workspace           | `default-members`, or every member               |
| `--manifest-path` naming a member's manifest | That package                                     |
| `--manifest-path` naming the workspace root  | As for the workspace root                        |

The root-package row is the one that catches people out: in a workspace with a
root package, other members are not linted unless `--workspace`, `-p` or
`default-members` selects them. A wider default can be debated only in a way
that also changes Clippy's mental model; Whitaker does not diverge quietly.

`-v` lists the packages the child is about to check, in Cargo's own
`Checking <name> v<version> (<directory>)` shape, on standard error. The
listing resolves Cargo's package-ID forms — a name, a full or partial
`name@version` or `name:version`, `*`/`?`/`[...]` patterns, and a
`path+file://` source with its fragment — and applies the target selectors,
including their glob patterns, so a library-only member is not claimed under
`--bins` and a member with only implicit benchmark targets is not omitted under
`--benches`. It also applies Cargo's feature and harness rules: a target whose
`required-features` the invocation does not enable is not counted, and a
library that sets `test = false` is not counted under `--tests`. Feature
enablement is read from Cargo's own resolution rather than modelled: the
metadata query resolves the dependency graph with the invocation's feature
flags and its lockfile and network mode (`--locked`, `--frozen`, `--offline`),
so the query cannot write or fetch what the run was told not to, and each
package's resolve node lists the features Cargo enabled, including features
unified through dependencies and package-qualified selections such as
`member/cli`. A `required-features` entry that names a dependency's feature,
such as `lib_dep/extra`, is matched against that dependency's resolved set; a
qualifier Cargo did not activate makes the target ineligible, which is what
Cargo does after warning. When a target has required features and Cargo reports
no resolved node for its package, the listing is reported unavailable rather
than guessed. The resolve section describes the whole workspace and every
target kind, so a feature enabled only through an unselected member's
dependency or through a member's dev-dependency can make the listing overstate
coverage for a `--lib` or `--bins` run; an absent feature remains a reliable
negative, and Cargo's build-mode-specific set is not exposed by
`cargo metadata`. `cargo metadata` does not report a target's `bench` flag, so
`--benches` follows the target kinds and a manifest's `bench = false` is the
other case the listing can overstate. An exclusion that names nothing is a
Cargo warning, not an error, so the listing ignores it; a `-p` selector that
names nothing is validated even in workspace mode, because Cargo rejects the
invocation. The listing is advisory: a metadata failure is noted and the run
continues, and Cargo reports any real workspace defect with the status the exit
contract already gives it. A package, target or feature selector written after
`--` reaches Cargo but not the listing's model, so the listing is reported
unavailable rather than showing a set that differs from the run. `-q`
suppresses the listing and the deprecation notice.

`--manifest-path` makes the run work from outside the workspace: Whitaker
passes it to Dylint, whose metadata lookup then reads that manifest. It does
not change which installation `check` provisions, because provisioning is per
host and toolchain rather than per manifest.

The root `-q` and `-v` flags control Whitaker's own diagnostics only. To
quieten Cargo, write `-- -q`; to pass Cargo any option not listed above, such as
`--message-format`, write it after `--`.

Exit codes preserve the lint-failure semantics of the underlying execution
path, while install and configuration failures produce distinct operational
errors. The contract is
[ADR 0017](adrs/adr-0017-whitaker-check-exit-status-contract.md): Dylint's
status passes through unchanged; `2` is a usage error; `3` is reserved for the
configuration error that item 3.5.4 introduces; `4` is a provisioning failure;
`5` is a host or execution failure. Every operational failure also prints
`whitaker: error[<key>]: <sentence>` on standard error when it is writable,
with one of `provision.refused`, `provision.repair-failed`,
`provision.not-converged`, `provision.user-path`, `host.data-dir`, `host.io`,
`host.lock`, `exec.spawn` or `exec.output`. An outcome that has already been
decided wins over a lost diagnostic: a refusal whose key could not be written
still exits `4`. A completed lint run writes no reason key of its own: Dylint
has already reported the result, and its status is returned unchanged even when
Whitaker cannot write the built-driver notice.

The following sequence diagram serves as assistive text for the proposed
`whitaker check` flow. It shows how `WhitakerCLI` asks the
`Ortho_config_loader` to merge CLI, environment, and TOML configuration, then
resolves locale, output mode, and rule selection, ensures missing bundles and
`cargo-dylint` through the `Installer_subsystem`, records failures for
`doctor`, and finally invokes `Cargo_dylint` to return lint results to the user.

```mermaid
sequenceDiagram
  actor User
  participant WhitakerCLI as Whitaker_CLI
  participant OrthoConfig as Ortho_config_loader
  participant Env as Environment
  participant FS as File_system
  participant Installer as Installer_subsystem
  participant Dylint as Cargo_dylint

  User->>WhitakerCLI: invoke whitaker check [options] [-- cargo_args]
  WhitakerCLI->>OrthoConfig: load config from CLI flags
  OrthoConfig->>Env: read WHITAKER_* and legacy DYLINT_* variables
  OrthoConfig->>FS: discover whitaker.toml or fallback dylint.toml
  OrthoConfig-->>WhitakerCLI: merged configuration (CLI > Env > TOML)

  WhitakerCLI->>WhitakerCLI: resolve locale, colour, progress, rule selection

  WhitakerCLI->>FS: check for required bundles and Dylint dependencies
  alt dependencies or bundles missing
    WhitakerCLI->>Installer: ensure cargo-dylint, toolchain, and bundles
    Installer->>FS: install dependencies and write bundle manifest
    Installer-->>WhitakerCLI: install result (success or failure)
    alt install failure
      WhitakerCLI->>FS: record structured failure event for doctor
      WhitakerCLI-->>User: localized error with log path and advice
      Note over WhitakerCLI,User: return
    end
  end

  WhitakerCLI->>Dylint: invoke cargo dylint with resolved rule set and cargo_args
  Dylint-->>WhitakerCLI: lint results and exit status
  WhitakerCLI-->>User: localized diagnostics and exit code preserving lint failures
```

*Figure 1: Sequence diagram showing how `whitaker check` merges configuration,
performs lazy dependency repair when required, records install failures for
`doctor`, and then delegates to `cargo dylint`.*

## Rule identifiers and selection model

Whitaker should borrow Ruff's selection algebra, but not its full vocabulary or
scale.[^3] The suite is small and opinionated, so selectors should accept
stable rule codes and canonical lint names.

| Code       | Lint                          |
| ---------- | ----------------------------- |
| `DOC001`   | `function_attrs_follow_docs`  |
| `DOC002`   | `module_must_have_inner_docs` |
| `DOC003`   | `test_must_not_have_example`  |
| `MOD001`   | `module_max_lines`            |
| `COND001`  | `conditional_max_n_branches`  |
| `PAN001`   | `no_expect_outside_tests`     |
| `PAN002`   | `no_unwrap_or_else_panic`     |
| `MAINT001` | `bumpy_road_function`         |

*Table 1: Proposed stable Whitaker rule codes and canonical lint names.*

Selectors should support the following forms:

- `DEFAULT` for the stable core baseline.
- `ALL` for all families, with experimental rules included only when
  experimental mode is enabled.
- A family prefix such as `DOC`.
- An exact rule code such as `PAN001`.
- A canonical lint name such as `module_max_lines`.

Selector tokens should be case-sensitive:

- `DEFAULT`, `ALL`, and family prefixes must be uppercase ASCII.
- Exact rule codes must be uppercase ASCII followed by digits.
- Canonical lint names must use lowercase `snake_case`.
- Invalid casing should be rejected as a configuration error rather than
  normalized implicitly.

Selection precedence should remain simple and predictable:

1. Start from `DEFAULT`.
2. If configuration supplies `select`, replace that baseline.
3. If the CLI supplies `--select`, replace the configuration baseline.
4. Apply `extend-select`.
5. Apply `ignore`.
6. Drop experimental rules unless experimental mode is enabled.

Experimental enablement should follow its own explicit precedence:

1. Start from `experimental = false`.
2. If `whitaker.toml` sets `[lint].experimental`, use that value.
3. If `WHITAKER_LINT_EXPERIMENTAL` is set, override the TOML value.
4. If `--experimental` is present, force experimental mode on for that
   invocation.

The absence of `--experimental` should leave the merged TOML and environment
value in place. The initial surface does not need a `--no-experimental` flag.

Per-lint enablement extends this without changing the precedence above. The
published suite already contains every experimental lint and registers one only
when the Dylint driver sees its name under `[whitaker] experimental` in
`dylint.toml`. `[lint].experimental_lints` in `whitaker.toml` is the CLI-level
spelling of that list: the CLI validates it with
`whitaker_common::experimental::resolve`, which the suite also uses, and passes
the resolved names to the driver as that table. `[lint].experimental = true`
selects every experimental lint, matching the installer's `--experimental`.
[ADR 0014](adrs/adr-0014-per-lint-experimental-opt-in.md) records the decision.

Whitaker should deliberately deviate from Ruff in one place. If the user has
not supplied an explicit `select`, `--experimental` should extend the implicit
default selection with experimental rules. If the user has supplied an explicit
`select`, `--experimental` should only make experimental selectors eligible.
That keeps the curated suite immediately useful without making the selection
model surprising.

Examples:

```plaintext
whitaker check
whitaker check --ignore MOD001 -- --all-features
whitaker check --select PAN,DOC003
whitaker check --experimental
whitaker check --experimental --select MAINT001
```

`DEFAULT` should remain the recommended baseline. `ALL` should continue to mean
"accept moving strictness", rather than becoming the product default.

## Configuration model

Whitaker should stop treating `dylint.toml` as the primary user-facing home for
configuration. `dylint.toml` names the mechanism, while `whitaker.toml` names
the product and is clearer to discover, document, and support.[^1]

Configuration discovery and merging should be implemented with
[`ortho_config`](https://github.com/leynos/ortho-config) via the `ortho_config`
crate.[^4] That gives Whitaker a consistent model for merging CLI flags,
environment variables, and TOML configuration, including subcommand helpers and
comma-separated environment values. The
[OrthoConfig user's guide](ortho-config-v0-12-0/users-guide.md) shows how those
pieces fit a layered command surface.

The application configuration boundary is specified by
[ADR 0008](adrs/adr-0008-ortho-config-cli-boundary.md). Roadmap item 3.6.3
introduces a configuration-only `whitaker-cli` package; later items add command
execution and the shared presentation flags. The package owns OrthoConfig DTOs,
source selection, compatibility notices, and conversion to validated settings.
Domain and reusable library crates do not depend on OrthoConfig.

The package targets Rust 1.89.0, while the Dylint and `rustc` private crates
retain their separately pinned nightly. It enables OrthoConfig v0.12.0's
default features. Configuration is TOML, with `whitaker.toml` and the hidden
project form `.whitaker.toml` discovered in system, user, and project scopes.
When both project filenames exist, `.whitaker.toml` takes precedence. An
explicit `--config` or `WHITAKER_CONFIG` selects a file. Automatic discovery
may ignore a missing file. An explicitly selected file must exist and be
readable and well-formed; otherwise loading fails.

Precedence is defaults, selected file layers, legacy environment aliases,
`WHITAKER_*` environment values, then explicit CLI values. Clap defaults for
configurable fields remain below files and environment through
`cli_default_as_absent`. Command-specific configuration uses `[cmds.<name>]` and
`WHITAKER_CMDS_<NAME>_*`. Rewrite subcommands use `rewrite_check`,
`rewrite_diff`, `rewrite_apply`, and `rewrite_explain` as their namespace
names. Help, version, the file selector, verbosity, JSON, offline mode,
forwarded Cargo arguments and one-run controls remain CLI-only. Named profiles
and Cargo external-subcommand invocation are not offered.

For one release, discovery falls back to `dylint.toml` only when no canonical
file is selected or found. An explicitly selected `dylint.toml` uses the same
bridge. Its root `locale` maps to `diagnostics.locale`; known lint tables are
preserved and unrelated Dylint tables are tolerated. `DYLINT_LOCALE` falls back
below `WHITAKER_DIAGNOSTICS_LOCALE`. Each legacy path returns a deprecation
notice naming its replacement. The application boundary presents notices and
errors; configuration libraries do not print or terminate the process. Help and
parse failures use the same localized parse path, with `en-GB` as the fallback.
The existing `WHITAKER_NO_SOURCE_FALLBACK` environment control and
`--no-source-fallback` flag map to the inverse of
`install.allow_build_from_source`. An enabled environment control sets that
field to false; a disabled value leaves any file setting in place. Empty, `0`,
and `false` values use the installer’s existing interpretation.

The canonical configuration should look like this:

```toml
[lint]
select = ["DEFAULT"]
ignore = []
experimental = false

[install]
lazy = true
prefer_prebuilt = true
allow_build_from_source = true

[diagnostics]
locale = "en-GB"

[output]
colour = "auto"
progress = "plain"

[module_max_lines]
max_lines = 400

[conditional_max_n_branches]
max_branches = 2

[no_expect_outside_tests]
additional_test_attributes = ["tokio::test", "rstest"]

[test_must_not_have_example]
additional_test_attributes = ["actix_rt::test"]

[no_unwrap_or_else_panic]
allow_in_main = false
```

The environment model should follow the same naming scheme:

```plaintext
WHITAKER_LINT_SELECT=PAN,DOC
WHITAKER_LINT_IGNORE=DOC003
WHITAKER_LINT_EXPERIMENTAL=true
WHITAKER_DIAGNOSTICS_LOCALE=cy
WHITAKER_OUTPUT_COLOUR=never
WHITAKER_OUTPUT_PROGRESS=plain
WHITAKER_MODULE_MAX_LINES_MAX_LINES=500
```

Accepted literal values should remain identical across CLI flags, environment
variables, and TOML configuration:

- `colour` accepts `auto`, `always`, or `never`, using lowercase ASCII and
  case-sensitive matching.
- `progress` accepts `auto`, `plain`, or `off`, using lowercase ASCII and
  case-sensitive matching.
- CSV (comma-separated values) selector lists in `WHITAKER_LINT_SELECT`,
  `WHITAKER_LINT_IGNORE`, and related fields preserve token casing and should
  apply the same case-sensitive selector rules as `--select`, `--ignore`, and
  `--extend-select`.
- Invalid literals should fail configuration loading with an error that names
  the offending key and the accepted values.

Compatibility behaviour should remain in place for one release:

- Read `dylint.toml` when `whitaker.toml` is absent.
- Read legacy environment names such as `DYLINT_LOCALE`.
- Emit deprecation warnings that name the replacement key or file.

After that compatibility window closes:

- Automatic discovery should stop reading `dylint.toml`.
- If `dylint.toml` is present but `whitaker.toml` is absent, Whitaker should
  fail configuration loading with an explicit migration error instead of
  silently ignoring the file.
- Legacy `DYLINT_*` variables should no longer participate in configuration
  merging.
- If legacy variables are still present, Whitaker should emit a startup error
  that names each unsupported variable and its replacement `WHITAKER_*` key.

The following entity-relationship diagram serves as assistive text for the
configuration and installed-state model. `WhitakerConfig` represents the
user-visible configuration and has one-to-many relationships with
`LintSelectionConfig`, which in turn owns one-to-many `LintSelector` records,
and with `RuleTuningConfig`, which stores per-rule limits and exceptions.
`BundleManifest` represents installed bundle state, contains one-to-many
`BundleEntry` records, and links to `FailureEvent`, which captures build or
dependency failures; `FailureEvent` is also shown as occurring under a
particular `WhitakerConfig`. The one-to-many cardinalities are the
`WhitakerConfig` to `LintSelectionConfig`, `LintSelectionConfig` to
`LintSelector`, `WhitakerConfig` to `RuleTuningConfig`, `BundleManifest` to
`BundleEntry`, and `BundleManifest` or `WhitakerConfig` to `FailureEvent`
relationships.

```mermaid
erDiagram
  WhitakerConfig {
    string id
    string source_path
    string locale
    string colour_mode
    string progress_mode
    boolean experimental
  }

  LintSelectionConfig {
    string id
    string config_id
    string baseline
  }

  LintSelector {
    string id
    string selection_config_id
    string kind
    string value
  }

  RuleTuningConfig {
    string id
    string rule_name
    int max_lines
    int max_branches
    boolean allow_in_main
  }

  BundleManifest {
    string id
    int schema_version
    string whitaker_version
    string source_sha
    datetime build_date
    string toolchain
    string target
    string origin
  }

  BundleEntry {
    string id
    string manifest_id
    string name
    string kind
  }

  FailureEvent {
    string id
    datetime timestamp
    string phase
    string toolchain
    string target
    string source_revision
    string stderr_tail_path
    string advice_key
  }

  WhitakerConfig ||--o{ LintSelectionConfig : defines
  LintSelectionConfig ||--o{ LintSelector : includes
  WhitakerConfig ||--o{ RuleTuningConfig : tunes

  BundleManifest ||--o{ BundleEntry : contains

  BundleManifest ||--o{ FailureEvent : associated_with
  WhitakerConfig ||--o{ FailureEvent : observed_under
```

*Figure 2: Entity-relationship diagram showing how Whitaker configuration, lint
selection, installed bundle manifests, and recorded failure events relate to
one another.*

## `whitaker install`

`whitaker install` should retain the role of the current installer, but with a
smaller and more explicit contract:

```plaintext
whitaker install
whitaker install --build-from-source
whitaker install --offline
whitaker install --toolchain nightly-2026-05-28
whitaker install --no-source-fallback
```

Setting `--no-source-fallback` or `WHITAKER_NO_SOURCE_FALLBACK` in the
environment turns a missing published artefact into an error rather than a
source build. The fallbacks are silent successes: a missing prebuilt lint
library becomes a local compilation and a missing Dylint tool archive becomes
`cargo install`, so a run that took either reports success while having built
something nobody pinned. In continuous integration that is a defect rather than
a degraded mode. The option is refused alongside `--build-from-source`,
`--experimental`, and a pinned suite because each of those requires the source
build it forbids.

Each installation reports the path it took on standard output as
`whitaker-installer: suite-source=<prebuilt|source>`, so a consumer reads a
fixed shape rather than matching the wording of a diagnostic. A dry run selects
no suite source and writes nothing.

Semantically, `install` should do four things:

1. Ensure `cargo-dylint` and `dylint-link` exist.
2. Ensure the active toolchain exists.
3. Ensure the required Whitaker lint bundle for that toolchain and target
   exists.
4. Record the outcome with enough metadata for `ls` and `doctor`.

The source-build path should not clone `main` as the normal flow. When a source
build is necessary, Whitaker should resolve a versioned source tree that
matches the installed CLI release, or an explicitly requested revision. That
keeps installed metadata honest when the product later reports source revision
and build date.

Installation progress and diagnostics are written to stderr as they are
produced, including during downloads and source builds. When forwarding a
legacy invocation to `cargo dylint`, the CLI preserves a non-empty
`DYLINT_LIBRARY_PATH` override. Otherwise it passes the one library directory
the bootstrap records, because Dylint does not select by toolchain: given two
suites, `--lib` fails, and `--all` runs both or, if they are for the same
toolchain, fails too. The latest installation therefore applies to every
project, whichever nightly the project declares, and always matches the Clippy
snapshot and driver exported with it. Without a usable bootstrap directory that
holds the suite, the CLI passes one directory for each toolchain: the recorded
staging path, then the source-build path, then the prebuilt bundle directory. A
directory with the suite comes before one with only individual lints. The last
two apply to the active toolchain only. If that leaves several toolchains, a
warning names the directories and `whitaker install`. Successful installs
persist the canonical staging directory per toolchain in Whitaker's data
directory, allowing custom `--target-dir` installs to work outside the
checkout. If no candidate exists, the CLI leaves the environment unset so
Dylint can report its usual missing-library error.

`--build-only` should be renamed to `--build-from-source`. The old flag may
survive as a hidden compatibility alias for one or two releases.
`--skip-wrapper` should be removed because the root CLI generates no wrapper
scripts; only the legacy `whitaker-installer` binary still writes them.

## Bundle manifests and `whitaker ls`

The current installer scanner can infer crate name, toolchain, and file path
from staged filenames, but it cannot report source revision, build date,
origin, or effective configuration state because that metadata does not exist
in the installed artefacts today.[^5]

Each installed bundle should therefore carry a manifest:

```json
{
  "schema_version": 1,
  "whitaker_version": "0.3.0",
  "source_sha": "502edb6",
  "build_date": "2026-06-05T19:14:00Z",
  "toolchain": "nightly-2026-05-28",
  "target": "x86_64-unknown-linux-gnu",
  "origin": "prebuilt",
  "bundles": [
    { "name": "whitaker_suite", "kind": "stable" },
    { "name": "whitaker_experimental", "kind": "experimental" }
  ]
}
```

With that substrate, `whitaker ls` can expose both installed artefacts and
effective enablement:

```plaintext
$ whitaker ls
toolchain  nightly-2026-05-28
target     x86_64-unknown-linux-gnu
version    0.3.0
source     502edb6
built      2026-06-05T19:14:00Z
origin     prebuilt
config     /work/foo/whitaker.toml

DOC001   function_attrs_follow_docs      enabled
DOC002   module_must_have_inner_docs     enabled
DOC003   test_must_not_have_example      disabled: ignored by config
MOD001   module_max_lines                enabled
MAINT001 bumpy_road_function             disabled: experimental mode off
```

`whitaker ls` must support `--json`. The text form should remain readable in
terminals and screen readers by using explicit state labels instead of visual
markers alone.

## `whitaker doctor`

`whitaker doctor` should be opinionated without becoming melodramatic. Missing
prebuilt artefacts are a warning, not a catastrophe, when a source build
fallback is available.

The command should check:

- Configuration discovery and parse status.
- Active workspace and toolchain detection.
- Presence of `cargo-dylint` and `dylint-link`.
- Availability of matching prebuilt dependency binaries for the host target.
- Availability of matching prebuilt lint bundles for the active toolchain and
  target.
- Whether the installed bundle matches the current CLI version.
- Whether selected lints are actually installed.
- Whether recent local build failures exist.

`doctor` should support both text and JSON output. Text mode should present a
top-down summary with explicit severity labels and concrete follow-up advice.
JSON mode should preserve the same underlying facts for automation and
accessibility tooling.

## Failure recording

The current installer metrics model records aggregate successful installs, but
that is too thin for `doctor` and for local repair workflows.[^6] Whitaker
should record each failed local build or failed dependency installation as a
structured event with:

- Timestamp
- Phase
- Toolchain
- Target
- Source revision
- Standard error tail
- Recommended advice

Failures should be surfaced both at the point of failure and later through
`whitaker doctor`.

Failure records should live under the Whitaker state directory, for example
`~/.local/share/whitaker/state/failures/`, with one structured event record and
one referenced log file per failure. The default retention policy should keep
the most recent 50 failure events or 30 days of history, whichever is smaller,
and rotate the oldest entries first.

```plaintext
error: failed to build Whitaker core lints from source
phase: cargo build
toolchain: nightly-2026-05-28
target: x86_64-unknown-linux-gnu
source: 502edb6
log: ~/.local/share/whitaker/state/failures/2026-06-12T14-22-03Z-build.log

This failure has been recorded. Run `whitaker doctor` for a summary.
```

This message should remain localizable, while the structured fields and the log
path stay stable.

## Compatibility and migration

The migration should proceed in four steps:

1. Add a real `whitaker` binary at the root package, move the current
   installer logic behind an internal library boundary, and copy the working
   `cargo-binstall` metadata pattern from `whitaker-installer` onto
   `whitaker`.[^7]
2. Introduce the bundle manifest and failure-log formats, then teach `ls` and
   `doctor` to consume them.
3. Switch configuration loading to `ortho_config`, with `whitaker.toml` as the
   canonical file and `dylint.toml` as the compatibility bridge.[^4]
4. Publish one release where `whitaker-installer` acts as a deprecation shim
   and `whitaker ls` accepts `list` as an alias, then remove the old public
   entry points.

During the compatibility release, deprecation notices should be concise,
screen-reader-friendly, and explicit about the replacement command.

### Release artefacts

Roadmap item 3.5.3 completes step 1 by publishing the root CLI's archive
alongside the installer's. Every `v<version>` release from 0.4.0 builds, for
each of the five supported targets, one archive per executable and a `.sha256`
sidecar each:

| Package              | Archive                                      | Member                                                      |
| -------------------- | -------------------------------------------- | ----------------------------------------------------------- |
| `whitaker-installer` | `whitaker-installer-<target>-v<version>.tgz` | `whitaker-installer-<target>-v<version>/whitaker-installer` |
| `whitaker`           | `whitaker-<target>-v<version>.tgz`           | `whitaker-<target>-v<version>/whitaker`                     |

The Windows target (`x86_64-pc-windows-msvc`) uses `.zip` and a `whitaker.exe`
or `whitaker-installer.exe` member. The names are exactly what each crate's
`[package.metadata.binstall]` table renders by literal substitution, and the
binstall metadata tests hold the packager and the tables together.

The design choices that matter:

- **One release leg, two builds.** The installer and the CLI are built in
  separate `cargo build` commands inside the existing `build-installer` leg.
  Resolver 2 unifies features across the packages named in one command, so a
  combined `-p whitaker-installer -p whitaker` build would change the
  installer's dependency feature set. The leg reuses one runner, toolchain,
  packager, checksum step, and glibc check for both.
- **One packager.** The release-only `whitaker-package-installer` binary
  packages either executable, selected by a required `--package` argument. The
  packaging library is `whitaker_installer::release_packaging`; the identity of
  the two executables is the closed `ReleaseBinary` enum, and the version is
  the path-safe `ReleaseVersion` newtype. The binary owns its CLI-only value
  enum and maps it to `ReleaseBinary`, while `binstall_metadata::release_for`
  owns the binstall metadata translation, so the release identity carries no
  CLI or metadata concerns. The rename from `installer_packaging` to
  `release_packaging` is a 0.4.0 source break, recorded in
  [the 0.4.0 migration note](migrations/0.4.0.md).
- **Structural lockstep.** The three published crates inherit
  `[workspace.package].version`, and the release fails unless the tag is `v`
  followed by that version. The release publishes all three crates through
  `scripts/publish_crates.py`, which skips a version the registry already has
  and publishes the rest in one verified `cargo publish`, so a verification
  failure uploads nothing and a re-run completes a partial publication from an
  earlier upload failure.
- **Verification.** Before publication, `verify-binstall-local` runs the real
  `cargo binstall` against archives the real packager produced, served over
  local HTTPS under the release's URL shape, for every target. After
  publication, `verify-binstall` and `verify-binstall-cli` install the released
  archives on Linux, macOS, and Windows. `release-compatibility` fails unless
  both build matrices succeeded, then runs both binaries and compares their
  `--version` output; `publish` requires both producers and compatibility, its
  build-artefact downloads fail closed, and `release_assets.py check-complete`
  requires both archives and both sidecars for all five targets (the dry run
  selects its host target). Release versions with SemVer build metadata are
  rejected because `cargo-binstall` strips `+`.
- **The packager's name is retained.** The `whitaker-package-installer`
  binary, the `build-installer` job, the `installer-<target>` artefact, and the
  `release-installer-dry-run` target are documented as covering both
  executables; renaming them touches the release, CI, harness, and
  documentation for no behaviour gain. Issue #745[^8] owns those renames.

Deferred follow-ups, each with a tracked issue:

- Issue #745[^8]: rename the externally visible installer-release identifiers.
- Issue #746[^9]: merge the duplicated tar and zip writers and make installer
  archives byte-reproducible (D-7).
- Issue #747[^10] (closed as superseded): its per-target download proposal
  would publish despite a failed leg, contrary to the fail-closed contract;
  review round 02 implemented the explicit producer guard and removed the
  silent skip instead.
- Issue #748[^11]: refuse a re-dispatch that would clobber a published archive,
  replacing `gh release upload --clobber`.

## Expected outcomes

If implemented, this design should deliver:

- One public executable for the Whitaker core suite.
- A default `whitaker check` flow that installs dependencies lazily when
  needed.
- A clear, stable rule-selection model with explicit experimental handling.
- Honest installation metadata for `ls` and actionable recovery data for
  `doctor`.
- One configuration model across CLI flags, environment variables, and TOML.
- A localized, accessible CLI surface that is usable in interactive shells,
  Continuous Integration (CI) logs, and agent-driven workflows.

[^1]: [Whitaker user guide](users-guide.md)
[^2]: [Whitaker Dylint suite design](whitaker-dylint-suite-design.md)
[^3]: [The Ruff linter](https://docs.astral.sh/ruff/linter/)
[^4]: [leynos/ortho-config](https://github.com/leynos/ortho-config)
[^5]: [Installer scanner implementation](../installer/src/scanner.rs)
[^6]: [Installer metrics implementation](../installer/src/install_metrics.rs)
[^7]: [Installer Cargo manifest](../installer/Cargo.toml)
[^8]: [Issue #745](https://github.com/leynos/whitaker/issues/745)
[^9]: [Issue #746](https://github.com/leynos/whitaker/issues/746)
[^10]: [Issue #747](https://github.com/leynos/whitaker/issues/747)
[^11]: [Issue #748](https://github.com/leynos/whitaker/issues/748)
