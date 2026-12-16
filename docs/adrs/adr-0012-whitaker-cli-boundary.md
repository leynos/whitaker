# Architectural decision record (ADR) 0012: root Whitaker CLI boundary

## Status

Accepted (2026-10-17).

## Date

2026-10-17.

## Context and problem statement

Whitaker's installer currently creates a `whitaker` wrapper that invokes
`cargo dylint`, alongside a `whitaker-ls` wrapper. A Rust binary named
`whitaker` is needed to provide one command surface, but installing it beside
the existing wrapper creates a `PATH` collision. The root package also held
compiler-private Dylint driver code, preventing it from being packaged and
tested as an ordinary application.

The command must retain existing `whitaker --all` workflows while the later
`whitaker check` command is still under development. It must reuse the
installer's established implementation without making command policy depend on
filesystem scanning, subprocess details, or installer internals.

## Decision Drivers

- Make the root `whitaker` package publishable and testable.
- Preserve existing installer behaviour and `cargo dylint` invocations.
- Prevent root installation from generating a script over the new executable.
- Keep the compiler-private driver out of the published dependency graph.
- Give future lazy repair in `whitaker check` a clear ownership boundary.

## Requirements

### Functional requirements

- Provide `whitaker install`, `whitaker ls`, root help/version, and legacy
  Dylint forwarding in roadmap item 3.5.1.
- Preserve the `whitaker-installer` executable and its current wrapper policy.
- Return the forwarded `cargo dylint` exit status to the caller.
- Keep `whitaker ls` output explicitly transitional until bundle manifests are
  introduced.

### Technical requirements

- Keep command parsing, routing, and exit policy in the root CLI library.
- Access installation, inventory, and subprocess behaviour through ports and
  system adapters.
- Keep installation orchestration in the `whitaker-installer` library.
- Ensure a root `whitaker install` does not generate a `whitaker` wrapper.

## Options considered

### Option A: retain the wrapper-only `whitaker` command

Keep `whitaker` as a generated shell script and make no root binary. This
avoids a new executable but leaves the package boundary and requested command
surface unresolved.

### Option B: give the new binary a different name

Publish a separate name such as `whitaker-cli`. This avoids the `PATH`
collision but does not provide the requested `whitaker` command and adds a
second public product name.

### Option C: add the root binary and make wrapper policy caller-specific

Move compiler-private code into an internal crate, expose installer
orchestration from the installer library, and add the root binary behind
application ports. Keep the legacy installer unchanged; its root-CLI entry
point selects a policy that writes no compatibility scripts. (An earlier draft
of this option wrote `whitaker-ls` alone; it was dropped because that generated
script needs a separately installed `whitaker-installer`.) Route existing
Dylint arguments to `cargo dylint` until `whitaker check` replaces that
workflow.

| Topic                                  | Option A       | Option B | Option C                |
| -------------------------------------- | -------------- | -------- | ----------------------- |
| Requested `whitaker` binary            | No             | No       | Yes                     |
| Existing installer compatibility       | Yes            | Yes      | Yes                     |
| Avoids overwriting the root executable | Not applicable | Yes      | Yes                     |
| Preserves `whitaker --all`             | Yes            | Unclear  | Yes, through forwarding |
| Supports the approved package boundary | No             | Partly   | Yes                     |

_Table 1: Comparison of executable-boundary options._

## Decision outcome / proposed direction

Adopt Option C. The root package owns `whitaker`; its `src/cli/` modules own
parsing, routing, output policy, and process exit codes. `src/ports.rs`
declares installation, inventory, and Dylint-runner ports, and `src/adapters/`
supplies the production implementations. The CLI chooses whether and when an
operation runs. The installer library owns how installation and staging are
performed.

The installer orchestration boundary is `whitaker_installer::orchestration`.
The root CLI calls `run_install_for_whitaker`, which uses the same installation
flow but writes no wrapper scripts at all. The generated `whitaker-ls` script
was rejected as well as the generated `whitaker` script: the lister shells out
to `whitaker-installer run`, which a root install has no reason to assume is on
`PATH`. The root CLI's own `whitaker ls` covers the listing instead. Inventory
discovery is shared through `whitaker_installer::list::collect_installed`; the
root CLI and legacy installer retain their own output and toolchain-display
decisions. The installer's existing public helpers remain source-compatible.

For any invocation whose first non-global token is not `install`, `ls`, root
help, or root version, the root binary forwards all arguments after its own
executable name, in order, to `cargo dylint`. This includes `--` and the
arguments after it. The child exit status is preserved. This requirement is
`CLI-REQ-FWD`; it is derived from current user and Makefile workflows rather
than an upstream specification. It is deferred for removal until roadmap item
3.9.3, after `whitaker check` supersedes it.

When an installed bootstrap exists, forwarding runs through it rather than
starting `cargo dylint` directly. A direct child would inherit none of the
bootstrap's environment: it would look for Clippy in Dylint's upstream location
instead of the verified snapshot, ignore the managed driver slot, and race a
concurrent first run on the same driver build. The bootstrap supplies the
snapshot, the driver slot, and the cold-build lock, and the root CLI passes its
resolved library path through `RunOptions` so the multi-toolchain list below
still applies. The bootstrap's own diagnostics reach the root binary's stderr,
and its exit status is the child's. When no installed bootstrap exists,
forwarding starts `cargo dylint` directly, which keeps a source checkout or a
manually configured `DYLINT_LIBRARY_PATH` working.

The root package depends on the installer library and root-only CLI
dependencies. The compiler-private driver remains in the non-publishable
`whitaker_lint_core` crate, so `ortho_config` and CLI dependencies do not
propagate into the cross-compiled lint crates. This boundary also makes the
future `whitaker check` lazy-repair decision belong to the CLI, while the
installer remains responsible for executing a requested repair.

The installer records one canonical staging directory per toolchain in
`<whitaker_data>/installed_lint_paths.json` after a successful installation.
The root CLI supplies all extant recorded paths to Dylint when forwarding a
legacy invocation, preserving custom `--target-dir` installs and allowing
Dylint to choose the matching toolchain. A non-empty user-provided
`DYLINT_LIBRARY_PATH` remains authoritative. The installer owns this record's
format and updates it at the common completion point for source builds,
prebuilt downloads, and staged-suite installs.

The root binary installs the process-wide `tracing` subscriber, because the
installer library must not do so on its host's behalf. The policy mirrors the
installer binary: `-q` admits only errors, any `-v` admits debug, and the
default admits warnings. Diagnostics are configured before routing, so a
forwarded invocation honours the same flags even though it never reaches the
clap parser.

The root package carries cargo-binstall metadata. Publishing the crate reserves
the name `whitaker`. At the time of this decision GitHub release archives for
that executable were not published; roadmap item 3.5.3 later added them, so
from release 0.4.0 the release workflow packages and uploads a `whitaker`
archive for every supported target (see the implementation note below). The
0.3.0 release predates that and still builds from source under `cargo binstall`.

## Goals and non-goals

- Goals:
  - Provide one root executable while preserving the legacy installer.
  - Keep command policy separate from installer operations.
  - Preserve current Dylint invocations during the migration.
- Non-goals:
  - Implement `whitaker check` or `whitaker doctor` in item 3.5.1.
  - Make the current `ls` rendering a stable output contract.
  - Publish GitHub binary release assets before item 3.5.3.

## Migration plan

1. Move compiler-private driver code to `whitaker_lint_core` and make the root
   package an ordinary publishable package.
2. Move installer orchestration behind `whitaker-installer`'s library API and
   preserve its existing CLI behaviour.
3. Add the root `whitaker` binary with `install`, `ls`, and legacy Dylint
   forwarding. Use a root-specific wrapper policy to avoid replacing the
   executable.
4. Add cargo-binstall metadata and reserve the crates.io name by publishing
   the package after the local release gates pass.
5. Document the transitional command surface. Add lazy repair and the later
   stable bundle and diagnostics contracts in their roadmap phases.

## Known risks and limitations

- An older generated `whitaker` script can still take precedence if its
  directory appears earlier on `PATH` than Cargo's binary directory. The root
  installer does not create or overwrite that script. Removing the root binary
  with `cargo uninstall whitaker` leaves the legacy installer script intact.
- The `ls` output reflects the installer's current scanner and is not the
  future bundle-manifest or effective-configuration view.
- There are no `whitaker` GitHub release archives until item 3.5.3, so
  cargo-binstall uses its source-build fallback in the interim.
- The unified parser is wired through `ortho_config`'s localized parsing
  interface with `NoOpLocalizer`; translations are not part of this milestone.

## Outstanding decisions

- No additional architecture decision is required for item 3.5.1. The public
  `check`, bundle-manifest, and `doctor` contracts remain with their later
  roadmap phases.

## Implementation note

Roadmap item 3.5.2 implemented the lazy repair this record anticipated, on the
boundary it predicted: the CLI decides, through the pure `Policy` derived from
`--no-install` and the library mode, and the installer executes the repair
under an installation lock it owns. `CheckServices` is the port at that
boundary. The statuses and reason keys the command produces are specified in
[ADR 0017](adr-0017-whitaker-check-exit-status-contract.md). This note records
the implementation; it does not revise the decision above.

The router also records one exception to the forwarding rule: a first
significant `check` token dispatches the built-in command instead of
forwarding. Every other legacy invocation, including `whitaker --all -- ...`,
forwards unchanged, so `CLI-REQ-FWD` still holds.

2026-12-16, roadmap 3.5.3. GitHub release archives for the root executable now
exist, closing the limitation this record's §Decision outcome and §Known risks
recorded. From release 0.4.0 the release publishes, for each supported target, a
`whitaker` archive beside the installer's, and `cargo binstall whitaker`
installs it rather than compiling the crate. The version 0.3.0 is not
backfilled; its archive is a post-release gap that the binstall version floor
names. This note records the implementation; the decision above is unchanged.
