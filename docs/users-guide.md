# Whitaker User's Guide

Whitaker is a collection of opinionated Dylint lints for Rust. This guide
explains how to integrate the lints into a project and configure them.

For contributors who want to develop new lints or work on Whitaker itself, see
the [Developer's Guide](developers-guide.md).

## Upgrading library consumers

Version 0.4.0 makes `whitaker check` the default linting path and adds the
`InstallerError::InstallLock` variant, which breaks downstream exhaustive
matches. The [Whitaker 0.4.0 migration guide](migrations/0.4.0.md) covers both
changes; existing `whitaker-installer` workflows keep working unchanged.

Version 0.3.0 includes source-breaking changes to public Rust APIs, covering
spelling, installer interfaces, crate re-exports, the `whitaker_suite` entry
point, and the fallible `suggest_decomposition` query. Existing library
consumers must update imports, field access, and call sites as described in the
[Whitaker 0.3.0 migration guide](v0-3-0-migration-guide.md).
The changes affect Rust source only: the installer's CLI flags and SARIF 2.1.0
JSON keys retain their existing spellings, so existing command invocations and
serialized data require no migration.

## UI test harness and offline Cargo

The `whitaker_lint_core::testing::ui` harness builds the lint library with
`--frozen`. For those Cargo invocations the harness resolves dependencies from
local data only: it makes no network access and will not update `Cargo.lock`.
Every dependency the lint crate needs must already be in the local Cargo cache,
and `Cargo.lock` must agree with `Cargo.toml`. Run `cargo fetch --locked`
first, or use the repository's `make fetch` target, which also prepares the
pinned Dylint driver.

That guarantee covers the harness's own metadata and lint-library build
commands, not every Cargo process a test may start. A wholly offline test run
additionally needs an offline environment — `make test` sets
`CARGO_NET_OFFLINE=true` — and a Dylint driver that has already been prepared,
because a cold driver builds itself and that build needs the network. Offline
runs also still contend for Cargo's shared package-cache lock with any other
Cargo process on the machine; no Cargo flag removes that wait.

A cold cache or a stale lockfile now produces a Cargo resolution failure
instead of a download. This is deliberate: a UI test that silently fetches a
crate measures the network rather than the lint, and an offline run is
reproducible where a fetching one is not.

## Quick Setup

### The shortest path: `whitaker check`

With the root `whitaker` binary installed, the default path needs no separate
installation step:

```sh
whitaker check
```

The first run provisions whatever is missing — the Dylint dependencies, the
Clippy snapshot, the bootstrap metadata and the lint suite — and then lints the
current package with the Whitaker suite. Later runs reuse that installation.
`--no-install` refuses to provision instead, reporting `provision.refused`,
which is what a locked-down CI step wants.

The standalone installer described below remains the explicit, scriptable
route. From release 0.4.0, `cargo binstall whitaker` installs the prebuilt root
binary from its GitHub archive; from a checkout, the source route is
`cargo install --path .`. [Root CLI](#root-cli) describes both. Release 0.3.0
publishes no `whitaker` archive, so its binstall route builds from source. The
standalone installer provisions the lint suite without the root binary.

### Prerequisites

Install `cargo-dylint` and `dylint-link`:

```sh
cargo install cargo-dylint dylint-link
```

Building the published crates from source requires Rust 1.91 or newer for
`whitaker`, and Rust 1.88 or newer for `whitaker-installer` and
`whitaker-common`. The prebuilt binaries need no particular Rust version to
install. To build `whitaker` 0.4.0 with a Rust older than 1.97, use
`cargo install --locked whitaker`: without `--locked`, Cargo picks a dependency
that requires Rust 1.97.

Published x86_64 GNU/Linux installer, dependency, and lint artefacts target the
Ubuntu 22.04 `GLIBC_2.35` baseline and do not require a newer glibc version. On
an incompatible system, build Whitaker and its dependencies from source instead
of using the published Linux artefacts.

### Standalone installation (recommended)

The simplest way to use Whitaker is via the standalone installer, which handles
setup automatically:

```sh
cargo install whitaker-installer
whitaker-installer
whitaker --all
```

This:

1. Installs `cargo-dylint` and `dylint-link` if not present
   The installer first attempts to download pre-built dependency binaries from
   Whitaker's GitHub Releases page for the current platform. If the release
   asset is absent (HTTP 404 or 410), the installer skips `cargo binstall` and
   falls back directly to building from source with `cargo install`, pinned to
   the version recorded in the dependency manifest. If the release asset is
   present but the download fails for another reason, the installer falls back
   to `cargo binstall` when available and then to `cargo install`. When the
   source-build path is taken, the installer reports that it is falling back to
   Cargo, and on success it prints
   `Installed <tool> from source with cargo install.`. After installation,
   `cargo-dylint` is verified by running `cargo dylint --version`.
   `dylint-link` is never executed: it is a linker wrapper that forwards its
   arguments to the underlying linker, so it has no reliable self-reporting
   subcommand. A release artefact is trusted once its checksum, extraction, and
   executable permissions have been established, and a Cargo-managed copy is
   checked by resolving it on `PATH` and comparing the version Cargo recorded.
2. Installs the verified Clippy snapshot that Dylint's driver build reads (see
   [The installed Dylint bootstrap](#the-installed-dylint-bootstrap))
3. Clones the Whitaker repository to a platform-specific data directory
4. Builds or downloads the lint libraries
5. Creates `whitaker` and `whitaker-ls` wrapper scripts. Both call
   `whitaker-installer run`, which runs `cargo dylint` with the installed
   libraries, Clippy snapshot, and driver directory; `whitaker-ls` runs
   `whitaker-installer run -- list` and filters that output to the installed
   Whitaker suite libraries
6. Ensures the toolchain this installer release was built for, and its
   components, are installed via rustup. The default comes from the Clippy
   snapshot manifest compiled into the installer, not from the
   `rust-toolchain.toml` of the cloned repository; see
   [Choosing the toolchain](#choosing-the-toolchain)

After installation, run `whitaker --all` in any Rust project to lint it. Use
`whitaker-ls` to list the installed Whitaker suite libraries.

The installer's own release archives are also usable by `cargo binstall`:

```sh
cargo binstall whitaker-installer
```

Every published archive stores its files as regular entries, which is the only
kind cargo-binstall extracts. Archives built before that change stored the
binary as a GNU sparse entry, which binstall skips without an error, so it
found no binary and compiled the installer from source instead
([#461](https://github.com/leynos/whitaker/issues/461)). From the next
installer release, `cargo binstall` installs the prebuilt binary, and each
release verifies that by installing it with source builds disabled.

The source-build fallback can fail when the *active* Rust toolchain is older
than the installer's pinned dependencies require. `cargo-dylint` 6.3.0's shipped
`Cargo.lock` pins `cargo-util` 0.2.32, which declares `rust-version = "1.97"`,
so a host on Rust 1.96 or older cannot build it from source. The installer
recognizes that refusal and adds the commands that resolve it: install a newer
toolchain with `rustup toolchain install stable`, then rerun with
`cargo +stable install --locked --version 6.3.0 <tool>`. Alternatively, install
prebuilt copies of both `cargo-dylint` and `dylint-link` manually and rerun with
`--skip-deps`, which skips the availability check for every tool rather than
only the one whose build failed.

On Windows, the installer's `PATH` check honours `PATHEXT` and falls back to
the usual executable suffixes when `PATHEXT` is unset, so a normal
Cargo-installed executable such as `dylint-link.exe` in
`%USERPROFILE%\.cargo\bin` is located correctly and then matched against the
version Cargo recorded for it, without needing a separate wrapper or manual
environment-variable workaround.

**Options:**

- `--cranelift` — Tell the installer to add the
  `rustc-codegen-cranelift` component via `rustup component add`. The
  `rustc-codegen-cranelift` component is not included in the standard nightly
  toolchain, so enable `--cranelift` when a project or CI pipeline requires the
  Cranelift back-end and would otherwise need an explicit
  `rustc-codegen-cranelift` component-add step before running the installer.
- `--skip-deps` — Skip `cargo-dylint`/`dylint-link` installation check
- `--skip-wrapper` — Skip wrapper script generation and print the
  `DYLINT_LIBRARY_PATH`, `DYLINT_CLIPPY_REPO`, and `DYLINT_DRIVER_PATH` exports
  instead. Without the wrappers nothing serializes the first driver build, so
  let one `cargo dylint` run finish before starting others
- `--clippy-snapshot-bundle FILE` — Install this Clippy snapshot bundle, with
  its `.sha256` sidecar beside it, instead of downloading the published one. It
  is verified exactly as a downloaded bundle is
- `--no-update` — Don't update existing repository clone
- `--suite-version REF` (alias `--suite-ref`) — Build the lint suite from a
  given tag, branch or commit rather than from the default branch tip. See
  [Pinning the lint suite](#pinning-the-lint-suite)
- `--no-source-fallback` — Fail rather than build from source when a published
  artefact is absent. See [Refusing a source build](#refusing-a-source-build)
- `-v`, `--verbose` — Include debug diagnostics, including bounded reasons why
  a `PATH` candidate was skipped. The candidate path is not printed.
- `-q`, `--quiet` — Suppress progress output and show only errors.

Installer diagnostics are written to standard error without ANSI formatting.
The default verbosity shows warnings and errors; `-v` enables debug events, and
`-q` limits tracing output to errors.

The installer scans `PATH` entries in order and uses the first regular
executable candidate for `dylint-link`. It skips missing candidates and entries
that cannot be represented as UTF-8 or opened, then continues searching later
entries.

### Choosing the toolchain

Each installer release is built for one toolchain generation. By default the
installer uses the toolchain named in the Clippy snapshot manifest compiled
into it (`installer/clippy-snapshot.toml`), whatever the cloned repository's
`rust-toolchain.toml` now pins. Moving the repository's pin therefore does not
change which toolchain, prebuilt library or Clippy snapshot an installer that
has already been released asks for; a new installer release does.

Pass `--toolchain <channel>` to override the default, for example
`whitaker-installer --toolchain nightly-2026-05-28`. The override outranks the
embedded toolchain.

The installer requests the prebuilt manifest for its own toolchain,
`manifest-<toolchain>-<target>.json`, from the rolling release. Installers up
to and including 0.3.0 request the legacy `manifest-<target>.json` instead and
take their toolchain from the clone, so they follow the repository's pin.

A source build of the default-branch tip uses the installer's own toolchain. If
the clone has since moved to a newer pin, the installer stops before it builds
and names both channels, because the newer sources need the newer compiler. The
prebuilt install, which is tried first, is unaffected. Pass `--suite-version`
with a release that matches the installer, pass `--toolchain` to build with the
clone's channel, or install a newer `whitaker-installer`. An installer that
cannot read the clone's `rust-toolchain.toml` reports that error instead of
guessing.

### The installed Dylint bootstrap

Running a Dylint lint library needs a driver binary built against the nightly
compiler, and building it needs Clippy source at the revision matching that
nightly. Dylint finds that revision in Clippy's Git history. Whitaker no longer
lets it clone public Clippy for this: an upstream change to Clippy's history
(the `master` to `main` rename, #526) broke every first run in every consumer.
The installer instead installs a published, checksummed snapshot of the Clippy
history the suite was verified against, and the driver is built from it on
first use.

Everything lives beside the managed Whitaker clone, in the platform data
directory (`$XDG_DATA_HOME`, usually `~/.local/share`, on Linux):

```text
whitaker-bootstrap/
  bootstrap.json                         what this installation provisioned
  clippy/<commit>/                       the verified Clippy snapshot
  drivers/dylint-<version>/clippy-<commit>/
    <toolchain>/dylint-driver            built on the first run
```

The installer's generated `whitaker` and `whitaker-ls` wrapper scripts contain
no paths. They find `whitaker-installer` beside themselves, or else on `PATH`,
and call `whitaker-installer run`, which:

- checks that the installation is complete, that the snapshot is still the
  pinned one (with `main` as its only branch), and that
  `cargo dylint --version` reports the Dylint release the bootstrap was built
  for;
- sets `DYLINT_LIBRARY_PATH`, `DYLINT_CLIPPY_REPO`, and `DYLINT_DRIVER_PATH`,
  overwriting any values already in the environment, and passes every other
  variable (including `RUSTC_WRAPPER` and `RUSTFLAGS`) through unchanged;
- builds the driver on the first run while other runs wait, so concurrent
  first runs build it once, then lets later runs share it. Any run that left a
  newly built driver, including a rare rebuild after Dylint finds a cached
  driver unusable, ends with
  `whitaker: built the Dylint driver on first use; later runs reuse it`, which
  explains a slow run. A warm run whose driver Dylint rebuilt also re-verifies
  the snapshot before it succeeds. The installation records the driver's length
  and SHA-256, not which file it is, so a bootstrap directory restored from a
  CI cache or copied elsewhere keeps its verified driver, and a run builds
  nothing as long as Dylint finds that driver usable. The first run after an
  upgrade from a release that recorded the file instead is cold once;
- exits with `cargo dylint`'s own status, so lint failures still fail CI.

Paths are worked out from the current data directory each time, so moving the
data directory (or pointing `XDG_DATA_HOME` elsewhere) keeps an installation
working. A source-built suite whose libraries live outside the data directory
records their absolute path.

Every snapshot failure names its remedy and says that Whitaker never falls back
to public Clippy:

- *is not installed* or *is invalid*: re-run `whitaker-installer`; for an
  invalid generation, remove the named directory first, because the installer
  never modifies an installed snapshot.
- *was not found* during installation: that Whitaker release does not publish
  the snapshot it pins. Use a release that does, or pass
  `--clippy-snapshot-bundle`.
- *failed SHA-256 verification*: the download is corrupt or was tampered with.
  Delete it and download it again.
- *cargo-dylint reports version …*: the `cargo-dylint` on `PATH` is not the
  release this installation was bootstrapped for. Re-run `whitaker-installer`.
- *I/O failed* or *git … failed*: check the permissions and free space at the
  named path, or that `git` is installed and on `PATH`, then re-run
  `whitaker-installer`.
- *invalid Clippy snapshot manifest*: the installer's embedded manifest is
  damaged. Reinstall `whitaker-installer`.

`whitaker-installer --dry-run` prints the snapshot and driver directories,
which is useful for caching them in CI.

#### Regenerating a broken `whitaker-ls` wrapper

An earlier `whitaker-installer` release generated a `whitaker-ls` wrapper that
passed `--color never` to `cargo dylint list`, which accepts no colour option.
The wrapper runs with `set -euo pipefail`, so it exits non-zero without listing
anything:

```text
error: unexpected argument '--color' found
```

Upgrade `whitaker-installer` and run it again without arguments to regenerate
the wrappers. `--dry-run` and `--skip-wrapper` do not regenerate them:
`--dry-run` only reports the plan, and `--skip-wrapper` suppresses wrapper
creation. Regeneration writes only to the bin directory the upgraded installer
resolves, so remove an older `whitaker-ls` that appears earlier on `PATH`.

As a temporary workaround, run the list command directly and filter it:

```sh
whitaker-installer run -- list | awk '$1 == "whitaker_suite"'
```

#### Running the lints directly

`whitaker --all` is shorthand for `whitaker-installer run -- --all`. Call the
installer directly where the wrappers are not on `PATH`, for example in a CI
step:

```sh
whitaker-installer run -- --all
```

Everything after `--` is passed to `cargo dylint` unchanged, the three
bootstrap variables are supplied for that one run, and the command exits with
`cargo dylint`'s status. Plain `cargo dylint` without them does not use the
bootstrap: Dylint would try to clone public Clippy to build its driver, which
is exactly what the bootstrap replaces.

An installation made with `--skip-wrapper` prints the three variables as
`export` (bash and zsh), `set -gx` (fish), and `$env:` (PowerShell) lines.
Apply them in the shell or CI step before running `cargo dylint` directly.
Nothing serializes the first driver build in that case, so let one
`cargo dylint` run finish, building the driver, before starting others in
parallel; later runs reuse it.

### Root CLI

The root `whitaker` command provides `check`, `install` and transitional `ls`
commands, including `whitaker ls --json`; other arguments, such as `--all`, are
forwarded to `cargo dylint`. From a checkout, install it with
`cargo install --path .`. From crates.io, install the prebuilt binary with
`cargo binstall whitaker`; from release 0.4.0 every release publishes a
`whitaker` archive for each supported target, so binstall downloads it rather
than compiling. Release 0.3.0 carries no such archive and builds from source.
When both `whitaker` binaries are on `PATH`, the first wins; `install` writes
no compatibility scripts, so use `whitaker ls` rather than `whitaker-ls`.
Consumers upgrading from 0.2.x should read
[the migration note](v0-3-0-migration-guide.md#root-whitaker-package) for the
move of the shared library APIs to `whitaker_lint_core`.

Forwarding runs through the installed bootstrap, so `whitaker --all` uses the
same verified Clippy snapshot, driver directory, and serialized first build as
`whitaker-installer run -- --all`. On this route `--all` is Dylint's "load
every lint library", not Cargo's workspace alias, and Whitaker prints a notice
saying so; `-q` suppresses it. A first run therefore works without Dylint's
upstream Clippy clone, and a diagnostic from the bootstrap reaches the
terminal. When no bootstrap has been recorded — a fresh checkout, or a manually
configured `DYLINT_LIBRARY_PATH` — forwarding starts `cargo dylint` directly,
which is the behaviour the legacy wrapper had before installation.

A forwarded run uses the lint suite from the latest installation, in every
project, including one that pins a different nightly. This is the suite
`whitaker check` uses, and it is found even when it was installed with a custom
`--target-dir`. An explicitly set `DYLINT_LIBRARY_PATH` overrides it.

Versions up to 0.4.0 passed Dylint every installed suite instead. With more
than one installed, `whitaker --lib whitaker_suite` failed with "Found multiple
libraries". `whitaker --all` ran once for each toolchain, or stopped with
"duplicate specification of lint" if two copies were for the same nightly. A
project that pinned an older nightly may have run an older suite that is still
on disk; it now gets the latest installed one.

If the latest installation is missing or incomplete, or holds only individual
lints, Whitaker falls back to the suites recorded by earlier installations. If
there is no suite, it uses the individual lints. When these are for several
toolchains, it prints a warning that names their directories. Run
`whitaker install` to restore a single current suite.

`-q` and `-v` control tracing diagnostics for every command, including
forwarded invocations. `-q` shows only error-level tracing events, while direct
bootstrap notices such as the cold driver build are still written to standard
error.

#### `whitaker check`

`whitaker check` runs the Whitaker suite over the package in the current
directory:

```sh
whitaker check
whitaker check -p some-crate --all-features
whitaker check --workspace
```

##### Same selection as `cargo clippy`

Package, target and feature flags mean exactly what they mean to
`cargo clippy`. Whitaker parses them and hands them to Cargo unchanged, so
`-p`/`--package`, `--workspace`, `--exclude`, the target selectors (`--lib`,
`--bins`, `--bin`, `--tests`, `--test`, `--examples`, `--example`, `--benches`,
`--bench`, `--all-targets`), the feature selectors (`--features`/`-F`,
`--all-features`, `--no-default-features`) and the build selectors
(`--manifest-path`, `--target`, `--profile`, `--release`/`-r`, `--locked`,
`--frozen`, `--offline`, `-j`) behave as they do there. `--all` is Cargo's
deprecated alias for `--workspace`; Whitaker prints a deprecation notice and
selects the workspace.

With no package flag, the selection is Cargo's default, which is not always
what people expect:

| Where `check` runs                      | Packages checked                                 |
| --------------------------------------- | ------------------------------------------------ |
| Inside a member package                 | That package                                     |
| At a workspace root with a root package | The root package, or `default-members` where set |
| At the root of a virtual workspace      | `default-members`, or every member               |

The second row is the one that catches people out. A workspace whose root is
itself a package lints only that package by default; its other members are
never checked unless `--workspace`, `-p`, or `default-members` selects them.
`whitaker check -v` lists the packages Cargo will check before it runs, so the
coverage can be seen without waiting for a build. `-q` suppresses the listing,
as it does every other Whitaker diagnostic. The listing applies the target
selectors too: a library-only member is not named under `--bins`, and a target
gated by `required-features` follows Cargo's resolved feature set, including
features unified through dependencies and requirements that name a dependency's
feature, such as `lib_dep/extra`. Two limits remain, both in the direction of
overstating coverage: `cargo metadata` resolves features for the whole
workspace and every target kind, so a feature enabled only through an
unselected member's dependency or through a dev-dependency can make the listing
name a package a narrower run skips; and it reports no target `bench` flag, so
a manifest's `bench = false` is invisible to `--benches`. A package, target or
feature selector written after `--` is not modelled, and neither is a lockfile
or network mode there, so the listing reports itself unavailable instead of
showing a set that differs from the run:

```text
$ whitaker check -v --workspace
    Checking member_a v0.1.0 (/work/app/member_a)
    Checking member_b v0.1.0 (/work/app/member_b)
    Checking rootpkg v0.1.0 (/work/app)
```

Arguments after `--` are passed to Cargo unchanged as well. Use that for Cargo
options that are not selection flags, such as `--message-format=json` or `-q`.
`-q` and `-v` before `--` are Whitaker's own; a quiet Cargo invocation is
written `-- -q`.

`--manifest-path` selects the package Cargo lints and lets `check` run from
outside the workspace, because Whitaker passes it to Dylint, whose own metadata
lookup reads that manifest. It does not change which installation `check`
provisions, because provisioning is per host and toolchain rather than per
manifest.

`--target-dir` is the one Clippy flag Whitaker cannot honour. Dylint always
injects its own target directory into the `cargo check` it starts, and Cargo
rejects a second occurrence, so `whitaker check --target-dir DIR` is refused
with an explanation instead of starting a run that cannot succeed.

A missing or incomplete installation is repaired on the first run, under a lock
that keeps two concurrent `check` runs from installing twice. The repair
notice, the cold-driver notice and every error are written to standard error;
standard output belongs to Dylint, so `whitaker check -- --message-format=json`
can be piped without filtering. `--no-install` disables the repair: a machine
that would otherwise be repaired exits `4` with `provision.refused` instead of
installing, and the message points at `whitaker install`.

An explicitly set, non-empty `DYLINT_LIBRARY_PATH` overrides the libraries
Dylint loads. Setting a non-empty value also forbids repair: `check` never
provisions while the variable names a path, because installing Whitaker
elsewhere cannot add a library to a directory the user chose. That holds even
when the user's path is valid and the installation's own snapshot has gone, so
the remedy is an explicit `whitaker install` or unsetting the variable. An
empty value — what a shell leaves behind for `VAR=` — is not authoritative, so
`check` uses the recorded installation and may repair it as usual.

A non-empty user path can still run without any bootstrap: when no installation
is recorded and the path names exactly one regular file whose name is
Whitaker's suite library, `check` lints with it directly. That is a check of
the name and the file type, not a promise that the library loads; a matching
file that Dylint cannot load is reported by Dylint itself. When the path itself
is the defect the exit is `4` with `provision.user-path`; when an existing
installation's snapshot has gone it is `4` with `provision.refused`. Run
`whitaker install` to provision, or unset the variable and let `check` repair
itself.

If a bootstrap installation also exists, its snapshot and driver are still
used, because only the library directory is the user's to choose. If no
bootstrap exists and the path does not name exactly one searchable Whitaker
suite library — none, several, or an entry Dylint cannot search — `check` exits
`4` with `provision.user-path` rather than running a suite-less lint pass that
could succeed without checking anything. The same key is reported when the path
stops naming exactly one suite between the readiness check and the run: a
directory the user chose is theirs to fix, so no repair is attempted and the
message does not claim one was.

These checks are about a candidate's file name and its type: the suite name
must match and the entry must be a regular file. A suite library that satisfies
both but cannot be loaded — corrupt, or built for a different toolchain — is
therefore not refused here. `check` runs Dylint, and Dylint reports the failure
with the same exit `1` it uses for a lint denial.

The recorded installation is held to the same rule. If its library directory
names more than one Whitaker suite, `check` refuses it with `provision.refused`
instead of letting Dylint exit `1` in a way that looks like a lint denial. A
repair is attempted first when repair is allowed; a directory the repair does
not clean up is `provision.not-converged`.

`check` repairs what is missing or broken; it does not upgrade the managed
clone. The repair runs the installer with `no_update` set, so the clone stays
where it is, and replays the suite revision the installation recorded when
there is one. That is not a guarantee that the same suite comes back: a
prebuilt download is keyed by host target and toolchain, and readiness does not
compare the downloaded manifest with the installed suite revision, so a repair
can stage a prebuilt suite that differs from the installed one and change lint
results. To move to a newer suite deliberately, run `whitaker install` (with
`--suite-version` to pin a revision), then lints use it.

**Exit statuses:**

| Status    | Meaning                                                                                                                                                                                                                                |
| --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0`       | Dylint and Cargo both succeeded.                                                                                                                                                                                                       |
| `1`       | Dylint or Cargo reported failure: a lint denial, a compile error, a rejected Cargo argument, or an internal Dylint error.                                                                                                              |
| `2`       | Whitaker rejected its own arguments, or Dylint rejected the options Whitaker assembled.                                                                                                                                                |
| `3`       | Configuration error. Reserved for roadmap item 3.5.4; nothing produces it yet.                                                                                                                                                         |
| `4`       | Provisioning failure: the installation is incomplete and repair was refused, failed or did not converge, or a user-set path entry is not an absolute path, is not a directory, or does not leave exactly one suite-named regular file. |
| `5`       | Host or execution failure: an unknown data directory, an I/O or lock error, `cargo` could not start, or Whitaker could not write output.                                                                                               |
| `101`     | Dylint panicked.                                                                                                                                                                                                                       |
| `128 + n` | Dylint was killed by signal `n` on Unix.                                                                                                                                                                                               |

Every operational failure also prints one line in the form
`whitaker: error[<key>]: <sentence>`, optionally followed by a `help:` line,
when standard error is writable. A refusal whose line cannot be written keeps
its exit status, so a lost `provision.refused` still exits `4`. A lost help or
usage diagnostic is different: the router selects `exec.output` and exits `5`.
A completed lint run prints no reason key of its own.

| Key                       | Status | Meaning                                                    |
| ------------------------- | ------ | ---------------------------------------------------------- |
| `provision.refused`       | `4`    | Repair was not allowed and the installation is not ready.  |
| `provision.user-path`     | `4`    | The library path names no single suite-named regular file. |
| `provision.repair-failed` | `4`    | The installer failed while repairing.                      |
| `provision.not-converged` | `4`    | The installation still failed after a successful repair.   |
| `host.data-dir`           | `5`    | The platform data directory cannot be determined.          |
| `host.io`                 | `5`    | An I/O error occurred in Whitaker's own work.              |
| `host.lock`               | `5`    | The installation lock could not be taken.                  |
| `exec.spawn`              | `5`    | `cargo dylint` could not be started.                       |
| `exec.output`             | `5`    | Whitaker could not write its own output.                   |

The statuses and keys are a compatibility promise; they are specified in
[ADR 0017](adrs/adr-0017-whitaker-check-exit-status-contract.md).

For CI, provision once where the image or cache is built and refuse repair at
lint time:

```sh
whitaker install
whitaker check --no-install
```

`whitaker check --help` prints the status table too, so a non-zero status can
be looked up without leaving the terminal.

### Adding Whitaker to a project

Add the following to the workspace `Cargo.toml`:

```toml
[workspace.metadata.dylint]
libraries = [
  { git = "https://github.com/leynos/whitaker", pattern = "whitaker_suite" }
]
```

Then run the lints through the installed bootstrap, which supplies the Clippy
snapshot and driver directory that Dylint needs (see
[Running the lints directly](#running-the-lints-directly)):

```sh
whitaker --all
```

### Pinning the lint suite

The installer builds the suite from a Whitaker checkout. Without a pin it uses
whatever is at the default branch tip, so a change to that branch alters lint
results with no commit in the consuming repository: a gate can turn red on a
branch that has not been touched. `--suite-version` names the reference to
build from instead, so a suite change arrives as a reviewed bump.

```sh
whitaker-installer --suite-version v0.2.7
```

It accepts a tag, a branch or a commit, and the installer hands it to `git` to
resolve.

Two consequences are worth knowing before pinning.

**A pinned suite is built from source.** Prebuilt lint libraries are published
only for the branch tip, under the `rolling` tag, so a pin can never be served
from them; the installer does not attempt the download at all when a pin is
set, and compiles the suite locally instead. Pinning trades install time for
reproducibility, and that is the whole of the trade: a pinned lane is slower on
a cold cache and does not change what it produces.

The prebuilt path would not help a pin even if artefacts existed for every tag.
A lint library must be built with the exact toolchain that will load it, and a
pinned suite is compiled with the installer's own toolchain (or the one named by
`--toolchain`), not the toolchain in the pinned checkout's
`rust-toolchain.toml`. Pin a reference whose sources build with that toolchain:
the release that matches the installer. The guarantee a pin buys is
reproducibility, not speed.

With `--no-update`, an already-local `--suite-version` reference resolves
without network access. A later unpinned update reattaches a detached managed
clone to its default branch, then fetches `origin`, refreshes the remote's
default branch and hard-resets the clone to it. The managed clone is a build
input, so the reset discards local edits to tracked files and overwrites
untracked files that the suite now tracks, which a cache restored from an older
run can carry; do not keep work in it.

**A pin cannot be applied from inside a Whitaker checkout.** Checking out a
reference there would move the working tree, so the installer refuses and says
so. Run it from another directory, where it manages its own clone, or check out
the reference directly.

Pinning the installer and pinning the suite are separate decisions. The
installer's version selects the tool; `--suite-version` selects the lints it
builds.

### Version pinning through Cargo metadata

When Dylint is driven directly rather than through the installer, pin to a
specific release tag or commit:

```toml
[workspace.metadata.dylint]
libraries = [
  { git = "https://github.com/leynos/whitaker", pattern = "whitaker_suite", tag = "v0.1.0" }
]
```

Or pin to a specific commit:

```toml
[workspace.metadata.dylint]
libraries = [
  { git = "https://github.com/leynos/whitaker", pattern = "whitaker_suite", rev = "abc123def456" }
]
```

### Rolling release downloads

Whitaker publishes a `rolling` pre-release tag that is continuously updated and
overwritten on every push to `main`. It is intended for early adopters who want
the latest available build outputs before the next stable release is cut.

Rolling releases are best-effort builds. If some matrix legs fail, Whitaker
still publishes the artefacts that were built successfully. For example, a
target-specific `cargo-dylint` archive may be missing from one rolling release
even though other target archives were updated successfully. Do not assume that
every supported target is present in every rolling release.

This best-effort policy applies to ordinary pushes and unforced manual runs. A
forced manual dependency-binary rebuild is a recovery operation: it republishes
only after both five-target build matrices and all required lint, manifest,
dependency, and checksum assets pass validation. If that check fails, the
existing `rolling` release remains unchanged.

Stable releases differ from `rolling`: a stable tag is expected to contain the
complete artefact set for the release. For production installs, pin to a stable
release tag rather than consuming `rolling`.

The rolling lint archive holds `libwhitaker_suite` and the standalone libraries
of the nine standard lints. The suite contains the experimental lints too, but
each runs only in a repository that lists it under `[whitaker] experimental` in
`dylint.toml` (see
[Enabling experimental lints](#enabling-experimental-lints)), so no source
build is needed to use one. The archive carries no standalone experimental
library. (A rolling release before 0.3.0 shipped `string_continuation_style` as
a standalone library beside a suite that already registered it, and the lint
run failed with a duplicate-specification error; see issue #565.)

An installer released before 0.2.12 removes an unrequested standalone library
only when its compiled-in crate list names that crate, so a newer crate's
library staged beside the suite still fails the lint run. Installer 0.2.12
prunes by staged filename instead: it removes every library staged for the
toolchain that the install did not request, including crates newer than the
installer. Consumers that install through
`leynos/shared-actions/.github/actions/install-whitaker` should use installer
0.2.12 or later, the first published release containing that fix, on an action
revision that pins it. The revision before `leynos/shared-actions` #672 does
not carry 0.2.12's installer digests or its Clippy snapshot row, so passing
`installer-version` alone cannot install it; update the action ref as well. The
action's current default is already 0.2.12. A consumer that stays on an older
installer or an older action ref remains exposed when a standalone library for
an unknown crate is already staged, or when an older archive delivers one: the
prune leaves it beside the suite and the lint run fails with the duplicate
registration.

The rolling release names each target's manifest for the toolchain it was built
with, `manifest-<toolchain>-<target>.json`, and keeps serving the current and
the previous toolchain generation: it withdraws older toolchain-named manifests
and the archives they name. The legacy `manifest-<target>.json`, which
installers up to 0.3.0 request, is never withdrawn and always describes the
current generation. A consumer that pins a toolchain generation has about one
generation's worth of time to move before its prebuilt artefacts disappear and
its installs fall back to a source build.

Scripts or CI pipelines that consume rolling-release archives should verify
that the required target archive exists before proceeding. Treat missing
archives as an expected condition for rolling releases rather than assuming the
artefact set is complete.

### Refusing a source build

The installer prefers published binaries and falls back to building from source
when one is missing: a prebuilt lint library becomes a local compilation, and a
Dylint tool archive becomes `cargo install`. Both succeed, which is the
difficulty. A run that took either reports success while having built something
nobody pinned, and the only sign is a line in the log.

`--no-source-fallback`, or `WHITAKER_NO_SOURCE_FALLBACK` in the environment for
callers that cannot easily add a flag, turns each fallback into an error naming
the artefact and why it could not be fetched:

```sh
whitaker-installer --no-source-fallback
```

Any value other than an empty string, `0` or `false` enables the rule. The
comparison ignores case and surrounding whitespace, so `FALSE` and ` false `
also turn it off. Exporting the variable at all expresses an intention, and
reading an unrecognized value as off would quietly remove a protection; a value
that is not valid text enables the rule for the same reason.

The flag is rejected alongside `--build-only`, `--experimental` and
`--suite-version`. Each of those requires a source build, so combining them is
a contradiction rather than a preference, and the installer says so instead of
silently preferring one.

Each installation that selects a suite source prints the path it took on
standard output. A dry run selects none, so it prints nothing:

```text
whitaker-installer: suite-source=prebuilt
```

The value is `prebuilt` or `source`. It reports where the suite came from and
adds to the existing checks rather than replacing them: `install-whitaker`
still scans the installer's standard error for the fallback notice and fails an
unapproved source build on what it finds there. Reading only the marker would
let a source build the marker missed pass as `prebuilt`.

The streams are separate on purpose. The marker is the only thing on standard
output, so it can be parsed; the fallback notice and every other diagnostic go
to standard error.

The rolling release is the reason this exists. It is republished on every push
to `main`, and a consumer whose install starts during a republish can miss an
archive that is present moments later. In CI a source build is a defect rather
than a degraded mode, so fail and retry rather than proceeding.

### Selecting individual lints

To load specific lints instead of the full suite, specify each lint explicitly:

```toml
[workspace.metadata.dylint]
libraries = [
  { git = "https://github.com/leynos/whitaker", pattern = "crates/module_max_lines" },
  { git = "https://github.com/leynos/whitaker", pattern = "crates/no_expect_outside_tests" }
]
```

### Standard vs Experimental Lints

Whitaker lints are divided into two categories:

- **Standard lints** are stable, well-tested, and included in the default suite.
  They are recommended for general use and have predictable behaviour.
- **Experimental lints** are newer or more aggressive checks that may produce
  false positives or undergo breaking changes between releases. Each repository
  must enable them by name.

Every `whitaker_suite`, including the published prebuilt one, contains the
experimental lints. An experimental lint that a repository has not listed does
not run. Whitaker currently ships four experimental lints,
`macro_aware_cognitive_complexity`, `missing_docs_in_test_functions`,
`rstest_helper_should_be_fixture` and `string_continuation_style`. A new lint
follows the stages described under "Lint lifecycle" in the developers' guide:
experimental, opt-in rollout, then promoted to run by default.

### Enabling experimental lints

#### In `dylint.toml` (per repository, per lint)

List the lints the repository wants under `[whitaker]`, and configure each one
in its own table:

```toml
[whitaker]
experimental = ["macro_aware_cognitive_complexity"]

[macro_aware_cognitive_complexity]
max_complexity = 9
```

This works with the prebuilt suite, so CI needs no source build. Rules:

- With the prebuilt suite, or any suite not built with `--experimental`, an
  unlisted experimental lint is declared but never runs. (A suite built with
  `--experimental` enables every experimental lint by default, listed or not.)
  A leftover `#[allow(macro_aware_cognitive_complexity)]` therefore stays
  silent. A leftover `#[expect(macro_aware_cognitive_complexity)]` is reported
  as an unfulfilled expectation, as for any lint that does not fire, so use
  `#[allow]` or drop it until the repository opts in.
- A name that is not a known lint, an unknown key in `[whitaker]`, or a list
  that is not an array of strings stops the run with an error that names the
  problem and the valid lint names. Nothing is ignored silently.
- A lint that has been promoted to a default lint is still accepted in the
  list; Whitaker notes that the entry is redundant.
- The `macro_aware_cognitive_complexity` threshold key is `max_complexity`
  (default 25).

#### Via standalone installer

```sh
whitaker-installer --experimental
```

This builds `whitaker_suite` from source with every experimental lint enabled
by default, a convenience for local development. Entries in `dylint.toml` still
apply. Because it differs from the published suite it always builds from
source. A suite pinned with `--suite-version` to a revision before 0.3.0 is
built with whichever per-lint experimental features that revision declares. To
build experimental lints as individual libraries, combine it with
`--individual-lints`. Naming an experimental lint with `--lint` needs no
further flag: that request builds the named lint alone, from source.

## Lint Configuration

Configure lint behaviour in `dylint.toml` at the workspace root:

```toml
# Diagnostic language (default: en-GB)
locale = "cy"

# Module size threshold (default: 400)
[module_max_lines]
max_lines = 500

# Conditional branch limit (default: 2)
[conditional_max_n_branches]
max_branches = 3

# Custom test attributes
[no_expect_outside_tests]
additional_test_attributes = ["my_framework::test", "wasm_bindgen_test"]

# Additional test markers for `test_must_not_have_example`
[test_must_not_have_example]
additional_test_attributes = ["actix_rt::test", "my_framework::test"]

# Allow panics in main
[no_unwrap_or_else_panic]
allow_in_main = true

# Authored cognitive complexity limit (default: 25)
[macro_aware_cognitive_complexity]
max_complexity = 25

# Experimental rstest fixture extraction lint
[rstest_helper_should_be_fixture]
min_calls = 2
min_distinct_tests = 2
require_identical_fixture_arg_names = false
provider_param_attributes = ["case", "values", "files", "future", "context"]
use_source_callee_fallback = false

# Source-line joins in string literals
[string_continuation_style]
applicability = "manual"
excluded_crates = ["my_cli_app"]
excluded_paths = ["my_app::legacy_text"]
```

### Planned Whitaker CLI configuration

The planned unified CLI uses `whitaker.toml` (or `.whitaker.toml`) for TOML
settings. The configuration foundation is available to the CLI integration; the
shipped `whitaker-installer` does not yet read these files. A selected
`--config` file takes precedence over `WHITAKER_CONFIG` for choosing the file.
Automatic discovery searches system, user, and project locations. If both
project filenames exist, `.whitaker.toml` overrides `whitaker.toml`. Missing
optional files are ignored. An explicitly selected missing or unreadable file
is an error; malformed files are errors whether selected or discovered. TOML
`extends` layers are supported. An `extends` chain may name at most 64 files,
including the file that starts the chain; a deeper chain fails rather than
loading partially.

Within a selected file chain, later layers override earlier layers. Effective
settings follow defaults, files, legacy environment values, `WHITAKER_*`
environment values, then explicit CLI values. For example:

```toml
[lint]
select = ["DEFAULT"]
ignore = []
experimental = false

[diagnostics]
locale = "en-GB"

[output]
colour = "auto"
progress = "plain"
```

Use `WHITAKER_LINT_SELECT` and `WHITAKER_LINT_IGNORE` for comma-separated
selectors, `WHITAKER_DIAGNOSTICS_LOCALE` for language, and
`WHITAKER_OUTPUT_COLOUR` or `WHITAKER_OUTPUT_PROGRESS` for presentation.
Boolean values use lower-case `true` or `false`; integer values are
non-negative, and floating-point values must be finite. Lists are
comma-separated: surrounding whitespace is trimmed and empty items are ignored.

Out-of-range tuning values keep the lints' existing normalization policy rather
than failing the load. A finite non-negative bumpy-road threshold is kept, and
any other value falls back to `2.5`; the smoothing window must be non-zero and
odd, so other values fall back to `3`; `min_bump_lines` is raised to at least
`1`; bumpy-road weights that are not finite and non-negative fall back to their
defaults; `max_branches` is raised to at least `1`; and `min_calls` and
`min_distinct_tests` are raised to at least `2`. Provider attribute names are
trimmed, lose a leading `rstest::`, and are deduplicated. Non-numeric values
and unknown keys remain errors. The existing `WHITAKER_NO_SOURCE_FALLBACK`
control forbids source builds for any value other than an empty string, `0`, or
`false` (ignoring surrounding whitespace and case); disabled values leave any
file setting unchanged. Non-Unicode values also forbid fallback, as in the
installer.

Command-specific settings use `[cmds.<command>]` and the corresponding
`WHITAKER_CMDS_<COMMAND>_*` environment prefix. The allowed presentation values
are `auto`, `always`, and `never` for colour, and `auto`, `plain`, and `off`
for progress.

For one release, when no canonical file is selected or found, the foundation
falls back to `dylint.toml` and maps its root `locale` key to
`diagnostics.locale`. An explicitly selected `dylint.toml` uses the same bridge.
`DYLINT_LOCALE` remains a lower-priority environment fallback. Both legacy
paths return a notice naming the replacement for the application to display.
The existing installer continues to use its own configuration and
source-fallback behaviour.

## Localized Diagnostics

Whitaker supports multiple languages for diagnostic messages. Set the locale
via the `DYLINT_LOCALE` environment variable or in `dylint.toml`:

```toml
locale = "cy"
```

Whitaker ships 35 locales. The
[translator's guide](translators-guide.md#shipped-locales) lists every tag;
`en-GB` is the default.

Request a tag exactly as that list spells it. A bare language such as `es` or
`zh`, or a region that is not listed such as `fr-CA`, is not matched to a
related catalogue. Whitaker skips an unsupported value and tries the next
setting, `DYLINT_LOCALE` and then `dylint.toml`, and falls back to `en-GB` only
when neither names a shipped tag. Use `es-ES` or `es-419`, `pt-BR` or `pt-PT`,
`zh-Hans` or `zh-Hant`, and `nb` for Norwegian.

The `en-GB`, `cy` (Welsh), and `gd` (Scottish Gaelic) catalogues are the
established ones, and `en-US` differs from `en-GB` only in spelling. The other
catalogues were machine-drafted and have not yet been reviewed by a fluent
reader, so their wording may be unidiomatic. The
[localization glossary](localization-glossary.md#locale-terminology) records
the review status of each locale.

### Upgrading to the 35-locale catalogues

Whitaker uses the first locale setting, `DYLINT_LOCALE` and then `dylint.toml`,
that names a shipped tag, and `en-GB` when neither does. Earlier releases
shipped only `en-GB`, `cy`, and `gd`, so a setting that named `de`, `ja`, or
another new tag was passed over. Where such a setting is now the first one that
names a shipped tag, it selects its language instead of falling through, which
usually meant English. Lint names, `#[expect(...)]` attributes, and the
compiler's own `warning` and `help` labels do not change.

To keep English output, set `DYLINT_LOCALE=en-GB`, or make sure that neither
setting names a shipped tag other than `en-GB`. Do this in particular where a
script or test fixture matches the English text of a Whitaker diagnostic. A
configuration in which the first setting naming a shipped tag names `en-GB`,
`cy`, or `gd`, or in which no setting names a shipped tag, behaves as before.
The [0.4.0 migration guide](v0-4-0-migration-guide.md) gives the steps and a
checklist.

______________________________________________________________________

## Available Lints

### `bumpy_road_function`

#### Purpose <!-- bumpy_road_function -->

Detects functions with multiple distinct clusters of nested conditional
complexity.

#### Scope and behaviour <!-- bumpy_road_function -->

Flags a function when peak detection finds two or more separated complexity
regions above the configured threshold. Detection smooths the local complexity
signal with the configured `window` and only considers peaks spanning at least
`min_bump_lines`.

The defaults are a weighted smoothed score of at least `2.5`, a minimum of `2`
contiguous qualifying lines per bump and a centred moving-average window of
`3`. Depth contributes `1.0`, each predicate branch `0.5`, and match-arm
control flow `0.5`. Overlapping contributions add. Smoothing contracts at
function boundaries and can suppress short peaks or merge nearby regions; its
effect is not a fixed percentage reduction.

Direct `let` conditions contribute no predicate segment, including those in
`if let` and `while let`; their bodies can still contribute depth. A
`let ... else` declaration does not itself create a scored `if` region. In
`relative_to_manifest`, the loop's inner `if` reaches at most `1.5` on its
predicate line and `2.0` in its body, below the default `2.5` threshold even
before smoothing.

**CodeScene difference:** the current lint is a weighted heuristic, not a
CodeScene-equivalent structural detector. Two shallow nested regions can
produce no warning even when CodeScene reports Bumpy Road. The
`relative_to_manifest` reproduction and the proposed alignment strategy are in
[RFC 0013](rfcs/rfc-0013-bumpy-road-semantic-alignment.md). Semantic alignment
is a project goal, recorded in
[ADR 0020](adrs/adr-0020-bumpy-road-reference-semantics.md), rather than a
claim about the current implementation.

**Loop weighting.** A `for` loop is scored as the single construct the author
wrote, not as the `match`/`loop` scaffolding rustc lowers it into. Two
separated, lexically flat `for` loops therefore no longer produce a diagnostic
that claims nested conditional logic where none exists. The loop body stays
measurable, so conditional clusters inside a `for` loop are still detected.

A `for` loop and its `while` equivalent share their nesting-depth contribution,
but not their predicate contribution: a condition such as `while idx < n` is a
predicate the author wrote and is charged as one, whereas a `for` loop's
iterator protocol is scaffolding and contributes no predicate weight. A direct
`while let Some(value) = iter.next()` condition is the exception noted above:
being a `let` test, it contributes no predicate segment either, so in that form
the `for` loop and the `while` loop carry the same nesting depth.

**Propagation weighting.** `?` is a branch
([ADR 0016](adrs/adr-0016-question-mark-is-a-branch.md)). It is charged as the
authored `if` with an early return that it abbreviates: one predicate branch
and one nesting depth on the line of the `?`, which is 1.5 at the default
weights. If the charge for that written form ever changes, `?` follows it. It
is not charged as zero, and not as the two-arm `match` over `Try::branch` that
rustc lowers it into, so a flat run with one `?` per line stays under the
default threshold (several `?` on one line add up), while `?` inside nested
conditionals or loops counts towards a bump. An explicit `match` over the same
fallible call is still charged for its two authored arms. A function flagged
mainly for propagation is a candidate for named helpers with declared inputs
and outputs.

**Macro provenance.** Generated branching contributes neither predicates nor
nesting depth, so the structure a macro such as `assert!` or `matches!` expands
to adds no complexity of its own. Authored code inside macro arguments is still
measured, and source-lowered loop bodies such as `for` loops remain scorable.
Provenance is decided for the condition as a whole, not for each of its
operands: the operands of an authored condition are counted as written, so an
operand a macro expansion supplies inside that condition still adds predicate
weight. Charging generated operands nothing is tracked in
[#622](https://github.com/leynos/whitaker/issues/622). Closure bodies remain
governed by `include_closures`.

#### Configuration <!-- bumpy_road_function -->

```toml
[bumpy_road_function]
threshold = 2.5  # Raise to 3.0 or higher to reduce false positives
window = 3
min_bump_lines = 2
```

Lowering `threshold`, choosing `window = 1` to disable smoothing, or setting
`min_bump_lines = 1` can expose shorter or weaker peaks, but can also increase
false positives. These settings do not change predicate exclusions or establish
CodeScene parity. There is currently no structural strategy switch; the RFC's
proposed `strategy` key is not supported. Keep the defaults when reproducible
existing behaviour matters, and use CodeScene separately when its diagnostic is
the required authority.

#### What is allowed <!-- bumpy_road_function -->

- A single complexity peak in a function.
- Simple predicates that remain below the configured threshold.

#### What is denied <!-- bumpy_road_function -->

- Two or more separated complexity peaks above the configured threshold.

#### How to fix <!-- bumpy_road_function -->

Split complex regions into helper functions and simplify branch-heavy
predicates.

______________________________________________________________________

### `conditional_max_n_branches`

Limits the complexity of conditional predicates by enforcing a maximum number
of boolean branches.

**Configuration:**

```toml
[conditional_max_n_branches]
max_branches = 2
```

The default threshold is 2 branches. A predicate like `a && b && c` has three
branches and would trigger the lint.

**Macro provenance.** Conditions and guards written in call-site source remain
checked, including when they pass through an identity macro or arrive as a
macro argument. A conditional manufactured by a macro expansion, such as the
`if` inside `assert!`, is not checked. Lowering marks rustc creates for source
syntax (`while`, `for`, `?`, async) are transparent, so a written `while`
condition remains checked. Provenance is decided for the conditional itself,
not for each operand: a checked condition counts every `&&` and `||` operand it
contains, including one a macro expansion supplies. Charging generated operands
nothing is tracked in [#622](https://github.com/leynos/whitaker/issues/622).

**How to fix:** Extract complex conditions into helper functions:

```rust
// Before: Too many branches
if condition_a && condition_b && condition_c {
    // action
}

// After: Extract to helper function
fn should_proceed() -> bool {
    condition_a && condition_b && condition_c
}

if should_proceed() {
    // action
}
```

______________________________________________________________________

### `function_attrs_follow_docs`

<!-- markdownlint-disable-next-line MD024 -->
#### Purpose

Ensures doc comments appear before other outer attributes on functions,
methods, and trait methods.

<!-- markdownlint-disable-next-line MD024 -->
#### Scope and behaviour

When attributes are generated or reordered by a procedural macro (for example,
`rstest` or `derive`), the lint recovers the original source span from the
macro expansion chain. Attributes whose spans cannot be traced back to any
user-written source location (macro-only glue) are silently excluded from the
ordering check, so the lint never fires on compiler- or macro-generated code
that the developer cannot edit.

<!-- markdownlint-disable-next-line MD024 -->
#### Configuration

`function_attrs_follow_docs` has no configuration knobs.

<!-- markdownlint-disable-next-line MD024 -->
#### What is allowed

- Doc comments that appear before every other outer attribute on the same
  function, method, or trait method.
- Macro-generated attributes whose spans are excluded because they are
  macro-only.
- Inner attributes, which are outside the lint's scope.

<!-- markdownlint-disable-next-line MD024 -->
#### What is denied

- Outer attributes that appear before a doc comment on the same function,
  method, or trait method.
- Macro-expanded attributes that recover to a user-editable source span and
  sort before the doc comment.

<!-- markdownlint-disable-next-line MD024 -->
#### How to fix

Move doc comments so they appear before other outer attributes:

```rust
// Wrong
#[inline]
/// This function does something.
fn example() {}

// Correct
/// This function does something.
#[inline]
fn example() {}
```

With `rstest`, place the doc comment before all attributes, including the test
annotation:

```rust
// Wrong
#[rstest]
#[case(1, 2, 3)]
/// Verifies addition.
fn adds(#[case] a: i32, #[case] b: i32, #[case] expected: i32) {
    assert_eq!(a + b, expected);
}

// Correct
/// Verifies addition.
#[rstest]
#[case(1, 2, 3)]
fn adds(#[case] a: i32, #[case] b: i32, #[case] expected: i32) {
    assert_eq!(a + b, expected);
}
```

______________________________________________________________________

### `brain_type`

This lint is experimental. It runs only when you list it under
`[whitaker] experimental` in `dylint.toml`.

Reports a struct, enum, or union whose methods, taken across every authored
`impl` block in the crate, have accreted too much behaviour. It answers the
question the other complexity lints cannot: not "is this function long?" but
"has this type accreted unrelated behaviour?".

A type is reported when either the combined warning rule or one of the
independent deny rules holds:

- **Warning.** WMC reaches `wmc_warn`, at least one brain method exists, and
  LCOM4 reaches `lcom4_warn`. All three conditions must hold; a cohesive type
  with one long method is not reported.
- **Independent deny rules.** WMC alone reaching `wmc_deny`, or the brain-method
  count alone reaching `brain_method_deny_count`, reports the type whether or
  not it is cohesive. Twelve short methods of complexity 9, for example, total
  WMC 108 and are reported under the default `wmc_deny` with no brain method
  and LCOM4 1.
- **LCOM4 is not an independent trigger.** `lcom4_deny` only adds an escalation
  to a type that is already reportable; low cohesion alone never reports a
  type, because a handful of small, unrelated helpers on a data type is
  ordinary code.

Measured signals:

- **WMC** (weighted methods count): the sum of the cognitive complexity of the
  type's methods.
- **Brain method**: a method whose cognitive complexity is at least
  `brain_method_min_cc` *and* which spans at least `brain_method_min_lines`
  physical lines.
- **LCOM4**: the number of connected components in the graph whose nodes are
  methods that take a receiver and whose edges are shared field accesses or
  direct calls. One component means cohesive; more means the type bundles
  unrelated responsibilities.
- **Foreign reach**: the number of distinct items outside the crate that the
  type's methods reference. It is reported but has no threshold.

The lint escalates — adds a note naming each deny condition that fired — when
WMC reaches `wmc_deny`, when the brain-method count reaches
`brain_method_deny_count`, or when LCOM4 reaches `lcom4_deny` on an already
reportable type. Setting the lint to `deny` turns every reported finding into
an error.

To opt in:

```toml
[whitaker]
experimental = ["brain_type"]
```

**Configuration:**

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
```

| Key                       | Default | Meaning                                                          |
| ------------------------- | ------- | ---------------------------------------------------------------- |
| `wmc_warn`                | `60`    | Warn when WMC reaches this.                                      |
| `wmc_deny`                | `100`   | Escalate when WMC reaches this.                                  |
| `lcom4_warn`              | `2`     | Warn when LCOM4 reaches this.                                    |
| `lcom4_deny`              | `3`     | Escalate when LCOM4 reaches this.                                |
| `brain_method_deny_count` | `2`     | Escalate when this many brain methods exist.                     |
| `brain_method_min_cc`     | `25`    | Cognitive complexity a brain method needs.                       |
| `brain_method_min_lines`  | `80`    | Physical lines a brain method needs.                             |
| `max_methods_for_advice`  | `128`   | Skip decomposition advice above this method count; `0` disables. |
| `excluded_crates`         | `[]`    | Crate names whose types are never judged.                        |
| `excluded_paths`          | `[]`    | Crate-anchored module paths that are never judged.               |

The configuration rejects unknown keys: a misspelled threshold is reported
through the lint's `tracing` diagnostics (target `brain_type`) rather than
silently taking its default. A table that does not parse falls back to the
defaults and records the parse error the same way, matching every other shipped
Whitaker lint. Malformed `excluded_paths` entries are dropped and reported too.
A Dylint lint is a `cdylib` whose `tracing` events the host may discard (see
the debugging notes below), so a rejected table is not a user-visible error:
validate the table by checking that the lint's findings change as the
thresholds suggest, rather than by expecting a message.

**What is counted:**

- Every authored method of the type, across inherent impls, trait impls, and
  impls on references to the type. A generic `impl<T> Foo<T>` contributes each
  method once, and `impl Foo<u8>` and `impl Foo<String>` each contribute their
  own.
- Methods under `cfg(test)` are excluded, so the library build and a `--test`
  build judge the same type.
- Code that a macro expansion or compiler AST pass produced is never counted:
  not its complexity, not its field accesses, not its foreign references.
  Desugarings you wrote yourself — `for`, `while`, `?`, `if let`,
  `let … else` — *are* counted, once each.

**What is not counted:**

- Methods from `#[derive(..)]` output and from impls a macro generated. You
  cannot edit them, so reporting them would be noise.
- Recursion, which would need a call graph to charge.
- `.await` points, which cost nothing under the current model.

**What is reported:**

One warning at the type's declaration naming WMC, LCOM4, foreign reach, and
each brain method with its complexity and line count; a note explaining what
the metrics mean; a decomposition note naming method groups worth extracting;
and help text. A denied finding adds a note naming each escalation condition
that fired.

**How to fix it:**

- Extract the named method groups into their own types or modules.
- If one method dominates the WMC, split it: it is the brain method.
- If the type has many unrelated helpers, move each group next to the data it
  actually uses; LCOM4 counts the groups, and moving one out usually brings the
  rest together.

### `macro_aware_cognitive_complexity`

This lint is experimental. It runs only when you list it under
`[whitaker] experimental` in `dylint.toml`.

Reports functions, methods and closures whose cognitive complexity exceeds the
configured limit, counting only control flow that the source authored. It
reproduces Clippy's `cognitive_complexity` arithmetic over a filtered node set,
so a body with no macro-generated control flow scores as Clippy scores it, with
one exception: Clippy leaves the contents of an `async` block unscored, and
this lint charges them to the enclosing function.

The score is the branch count minus the return adjustment:

- The branch count starts at one and gains one for each authored `if`, each
  authored `match` with more than one arm, and each authored match-arm guard. A
  guard is charged independently of the match that owns it, and a `match` with
  a single arm adds nothing.
- The return count gains one for each authored `return` whose previous authored
  expression is not also a `return`. Two returns written back to back therefore
  count once.
- The adjustment is the return count when the body's result type is
  `core::result::Result`, and half of it, truncated, otherwise.
- The total is the branch count minus the adjustment, or the branch count alone
  when the adjustment would exceed it. A total of zero is possible, so a
  threshold of zero reports any body whose total stays positive, including a
  branch-free body whose baseline of one survives the adjustment.

A body is reported when its total is strictly greater than `max_complexity`,
whose default is 25, Clippy's default.

**Configuration:**

```toml
[macro_aware_cognitive_complexity]
max_complexity = 25
```

| Key              | Default | Meaning                                                      |
| ---------------- | ------- | ------------------------------------------------------------ |
| `max_complexity` | `25`    | Report a body whose authored complexity is strictly greater. |

The configuration rejects unknown keys. If `dylint.toml` cannot be parsed, the
lint warns that it is falling back and uses the default limit. A body sitting
exactly on the limit stays silent.

**What is counted:**

- Authored `if` and multi-arm `match` expressions, whether written directly or
  produced by lowering syntax the source wrote:

  | Source construct | Lowering          | Effect on the score |
  | ---------------- | ----------------- | ------------------- |
  | `for`            | a two-arm `match` | one branch          |
  | `while`          | an `if`           | one branch          |
  | `?`              | a `match`         | one branch          |
  | `.await`         | a two-arm `match` | one branch          |

  The `?` lowering also creates a `return`, so in a `Result` body its branch is
  offset by the full return credit. In any other body half of the credit is
  truncated away, leaving a net increase of one.
- Authored guard expressions, charged whether they guard a source `match` or
  the generated `match` of a macro expansion.
- Authored `if`, `match`, guard and `return` expressions passed as macro
  arguments. Macro arguments keep the syntax context they had at the call site,
  so `identity!(if flag {})` is charged in full.
- Authored control flow inside a closure or `async` block that a macro
  generated, and inside any `async` block. Such a block is not a separate unit
  of reading, so its authored contents are charged to the enclosing function.
  This is what makes `#[async_trait]` methods and `#[tracing::instrument]`
  functions score like the same body written plainly.
- An authored `if`, `match`, guard or `return` once per source position, however
  many times a macro repeats it. `tracing` with its `log` feature expands every
  argument twice, and the author still wrote the branch once, so a debug call
  with a branching argument adds what the same expression would outside the
  macro.

**What is not counted:**

- Branches written inside a macro definition body, including desugared `for`
  loops and `?` inside that body. `assert!(a && b)` therefore scores one, not
  the `if` that `assert!` generates.
- The expansion machinery of formatting and assertion macros. Only authored
  arguments inside them are charged.
- Functions a macro makes up: derive output, the test harness, and the wrappers
  `#[rstest]` writes around a test body and around each case.

**Tests and attributed functions.** Tests meet the same limit as other code.
`#[test]` functions, `#[rstest]` tests, `#[fixture]` functions, `rstest-bdd`
step functions, and any other function behind an attribute macro that re-emits
it are all scored, each at its name. This departs from Clippy, which skips
`#[test]` functions and every function whose span a macro generated. The lint
decides by the function's name: a name a person wrote is scored. A function
whose body braces a macro wrote is reported only when it holds an authored `if`,
`match`, guard or `return`.

A test body is reported once, however many cases it has, because the wrappers
`#[rstest]` writes hold nothing the author wrote. The exception is an
expression written inside `#[case(..)]`: it is authored, and it is charged to
the wrapper for that case. A branching case expression can therefore report in
addition to the body.

Releases before this rule skipped `#[test]` functions and functions whose item
span a macro generated, as `#[rstest]`, `#[fixture]` and `rstest-bdd` do, so
upgrading the suite can report them. A function that an attribute macro
re-emits with its item span intact, as `#[tracing::instrument]` does, was
already scored. Split the function or its helper. `whitaker_suite` does not
honour in-source `#[allow]` or `#[expect]` for this lint; only the standalone
library does.

**Functions and closures.** Every function, method and closure is a separate
scoring unit. A closure written in source anchors on its declaration header and
is reported with the subject `<closure>`. Its body is scored on its own and is
not charged to the function that contains it. A closure synthesized by the
compiler or by a macro is not a unit of its own: its authored contents are
charged to the enclosing function. An `async fn` is scored once, through the
authored block that hides inside its coroutine wrapper, and the body of an
`async` block is charged to the function that contains it. Pinned Clippy leaves
the contents of an `async` block unscored, so a function can score higher here
than under Clippy.

**Macro hygiene limitations.** Provenance comes from rustc hygiene, which is
the only record rustc keeps of where a token came from. The consequences are:

- A procedural macro that gives generated tokens a user span, for example
  `quote_spanned!` with the caller's span, makes its control flow look
  authored, so the lint charges it.
- A procedural macro that re-emits authored tokens at its own call site makes
  that control flow look generated, so the lint does not charge it.
- Scoring follows the span of the function's name. A macro that gives the name a
  span of its own leaves nothing to show that a person wrote the function, so
  it is not scored, while a rename that keeps the authored span is. A
  `macro_rules!` definition that spells the name itself is not scored either.
- Control-flow macros such as `tokio::select!` and `anyhow::ensure!` add no
  charge for the branching they generate. Authored expressions passed to them
  are still charged.
- A construct whose leading keyword is generated and whose blocks are authored
  is classified by the combined span that rustc assigns to the HIR node.
- Identity macros preserve a score only when expansion preserves body
  boundaries and token contexts. Bracket or repetition rewriting that changes
  either can change the score.

**Migrating from `clippy::cognitive_complexity`:**

Remove the Clippy lint and its threshold:

```toml
# clippy.toml, before
cognitive-complexity-threshold = 25
```

```toml
# dylint.toml, after
[macro_aware_cognitive_complexity]
max_complexity = 25
```

Then replace `#[expect(clippy::cognitive_complexity)]` with
`#[expect(macro_aware_cognitive_complexity)]` (standalone library only; remove
them under `whitaker_suite`), and disable `clippy::cognitive_complexity` in the
lint configuration.

Scores are usually equal to or lower than Clippy's. They can be higher when a
macro-generated `return` no longer offsets an authored branch through the
return adjustment, because generated returns are discarded before the
adjustment is computed. The lint also reports functions Clippy never scores:
tests and functions behind attribute macros.

**Diagnostic.** The warning names the body, its total and the limit, and
carries a note explaining that macro-generated branching was excluded:

```plaintext
warning: `above_limit` has a cognitive complexity of 3 (limit 2).
note: Branching generated by macro expansion is not counted.
```

To trace why a body was or was not charged, run with:

```sh
RUST_LOG=macro_aware_cognitive_complexity=debug whitaker --all
```

______________________________________________________________________

### `missing_docs_in_test_functions`

Requires a documentation comment on source-authored functions compiled for a
test harness.

<!-- markdownlint-disable-next-line MD024 -->
#### Purpose

Test functions are read as descriptions of behaviour, and a doc comment is the
one place that can say what a test exercises without making the reader infer it
from the step expression. This lint makes that documentation a compiler-checked
invariant for the functions you write, before `#[rstest]` or `rstest-bdd`'s
`#[given(...)]` rewrites them into wrappers.

This lint is experimental: it runs only when you list it under
`[whitaker] experimental` in `dylint.toml`:

```toml
[whitaker]
experimental = ["missing_docs_in_test_functions"]
```

<!-- markdownlint-disable-next-line MD024 -->
#### Scope and behaviour

The lint runs only while rustc is compiling a test harness, which is what
`cargo test` and `cargo check --tests` do for unit and integration test
targets. It inspects the parsed syntax tree before macro expansion, so it sees
the function exactly as written, with its own attributes and doc comments, and
nothing that a macro generated. It reports one diagnostic per undocumented
function, attached to the function's name.

In scope are free functions whose every enclosing item is a module, inherent
associated functions in the same position, and trait methods with a default
body. `async`, `const`, `unsafe`, and `extern "ABI"` functions with bodies are
all included. Out of scope are methods in trait implementations — their
documentation conventionally lives on the trait — bodiless declarations,
functions nested inside a function body, constant, static, enum discriminant,
or other non-module item, and anything a macro generated.

A function counts as documented when it carries any of these:

- a line doc comment, `///`;
- a block doc comment, `/** ... */`;
- an inner doc comment in its body, `//!` or `/*! ... */`;
- a `#[doc = "..."]` attribute, including `#[doc = include_str!("...")]`;
- a `#[cfg_attr(condition, doc = "...")]` attribute.

`#[doc(hidden)]` and other list-form `doc` attributes do not count. Empty
documentation does count; the lint checks presence, not quality.

<!-- markdownlint-disable-next-line MD024 -->
#### Invocation

The harness gate means the lint needs test targets to be built. With
`cargo dylint`, pass `--all-targets` or `--tests` after `--`; a plain
`cargo check` builds no test targets and the lint never fires. Doctests and
`harness = false` targets are never checked:

```sh
cargo dylint --all -- --all-targets
```

There is no logging channel to consult when a run is silent. A Dylint lint is a
`cdylib` loaded under `RTLD_LOCAL`, so its `log` and `tracing` statics are
private to the library and anything it emits is discarded; `RUST_LOG` cannot
reveal the lint's decisions. Treat silence as the contract's outcome and check
the gates in order: the compilation must be a test harness, the file must be a
real source file, and the function must be a body-bearing free, inherent, or
default trait method at module level.

<!-- markdownlint-disable-next-line MD024 -->
#### What is allowed

- A documented function, in any of the forms listed under scope.
- A function in a trait implementation.
- A bodiless trait method.
- A function nested inside another item's body.
- A function in a file that was never loaded because a `cfg` removed its
  module declaration.

<!-- markdownlint-disable-next-line MD024 -->
#### What is denied

- An undocumented free function at module level, in a test-harness compilation.
- An undocumented inherent associated function at module level.
- An undocumented trait method with a default body.
- An undocumented function decorated with a procedural attribute macro such as
  `#[given("...")]` or `#[rstest]`, reported once at its own identifier.

<!-- markdownlint-disable-next-line MD024 -->
#### How to fix

Add a `///` comment above the function and its attributes that says what the
test exercises:

```rust
/// Reset the compatibility-alias counter.
#[given("a runtime alias counter initialized to 0")]
fn runtime_alias_counter_init() {
    // Setup omitted.
}
```

To suppress one function, use the two-attribute workaround. A single
`#[allow(missing_docs_in_test_functions)]` is not enough on a fresh toolchain
because the lint is not known there, and `cfg_attr(dylint_lib = ...)` is
unavailable before expansion:

```rust
#[allow(unknown_lints)]
#[allow(missing_docs_in_test_functions)]
fn generated_fixture_adapter() {
    // Narrow, documented exception omitted.
}
```

Do not use `#[expect(missing_docs_in_test_functions)]` on a function carrying a
procedural attribute macro such as `#[given]` or `#[rstest]`. Measured on the
pinned toolchain, it suppresses the diagnostic and is *still* reported as an
unfulfilled expectation:

```text
warning: this lint expectation is unfulfilled
  --> fixture.rs:48:10
   |
LL | #[expect(missing_docs_in_test_functions)]
   |          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(unfulfilled_lint_expectations)]` on by default
```

The macro re-emits the function with a fresh identifier, so the expectation is
recorded against one attribute and the lint arrives through another. The same
outcome was measured for `#[rstest]`, and a documented control function with an
`#[expect]` that cannot fire reports the warning too, so this is the
expectation mechanism and not an artefact of the macro. The result is both
silence where you wanted a warning and a warning where you wanted silence.

Measured behaviour on the pinned toolchain, with the lint denied:

| Form                                                                | Outcome                                     |
| ------------------------------------------------------------------- | ------------------------------------------- |
| `#[expect(...)]` on a plain `fn`                                    | Silent; expectation fulfilled               |
| `#[cfg_attr(<pred>, expect(...))]` on a plain `fn`, predicate true  | The lint fires, plus unfulfilled warning    |
| `#[cfg_attr(<pred>, expect(...))]` on a plain `fn`, predicate false | The lint fires; no expectation is installed |
| `#[expect(...)]` on a `#[given]`/`#[rstest]` fn                     | Silent, plus unfulfilled warning            |
| Two-attribute `allow` on any of the above                           | Silent                                      |

Use the two-attribute `allow` workaround. It is the only form that works
uniformly.

<!-- markdownlint-disable-next-line MD024 -->
#### Known limitations

- Functions written inside a macro invocation, such as `proptest! { ... }` or a
  `macro_rules!` body, are token trees before expansion and are never seen.
- `cfg` has not been evaluated, so a `#[cfg(...)]`-disabled function written
  inline is still reported, while a `#[cfg]`-disabled `mod x;` file is never
  loaded and is silent.
- A crate-root `#![allow(missing_docs_in_test_functions)]` does not reach
  functions in an out-of-line module file, because each module-file run builds
  its lint levels from the command line and that module's own attributes.
  Suppress at the item instead.
- A `#[path] mod m;` declared inside a function body classifies `m`'s functions
  as module-level, because the module's own run starts with an empty item stack.
- Until the configurable path policy lands, the lint checks every source file it
  sees, so a private helper in an ordinary library source file is reported when
  that library is compiled for a test harness. Configuring which paths count is
  a later roadmap item.

______________________________________________________________________

### `module_max_lines`

Warns when modules exceed a configurable line count threshold.

**Configuration:**

```toml
[module_max_lines]
max_lines = 400
```

**How to fix:** Split large modules into smaller, focused submodules.

______________________________________________________________________

### `module_must_have_inner_docs`

Enforces that the first inner attribute of a module is documentation: `//!`,
`/*! … */`, or `#![doc = "…"]`, including documentation produced by an active
`cfg_attr`. Ordinary comments, `#![doc(hidden)]`, and outer attributes or outer
doc comments on the first child item do not satisfy the lint. When an inner
attribute precedes the documentation, the diagnostic highlights that attribute;
when the module has no inner documentation at all, it points at the start of
the body. A few built-in attributes, such as `#![recursion_limit = "…"]`, have
no recoverable source span once the compiler has parsed them, so an inner
attribute of one of those kinds written before the documentation is not
reported.

**How to fix:**

```rust
mod my_module {
    //! Explain the module's purpose here.
    pub fn value() {}
}
```

______________________________________________________________________

### `no_expect_outside_tests`

<!-- markdownlint-disable-next-line MD024 -->
#### Purpose

Detect test attributes correctly so `no_expect_outside_tests` can allow
`.expect()` in recognized test-only code while still flagging production use.

<!-- markdownlint-disable-next-line MD024 -->
#### Scope and behaviour

Whitaker recognizes `#[test]`, prelude-qualified `#[test]` forms,
`#[tokio::test]`, `#[async_std::test]`, `#[gpui::test]`, `#[rstest]`,
`#[rstest::rstest]`, `#[rstest_parametrize]`, `#[rstest::rstest_parametrize]`,
`#[case]`, and `#[rstest::case]` by default. The `additional_test_attributes`
setting extends that matching list with project-specific markers, so the lint
treats those annotated functions as tests too.

Code that is compiled only under `#[cfg(test)]` is test-only as well. A helper
or fixture in a `#[cfg(test)] mod tests;` companion module, whether the module
is inline or file-backed, may call `.expect()`, and so may nested modules, free
functions, inherent and trait methods, and impl blocks that carry
`#[cfg(test)]`. A module that is merely named `tests` but is not gated on
`cfg(test)` is ordinary code, and `.expect()` in it is still reported. A
`cfg(not(test))` item is production code, and `any(test, ..)` counts only when
every alternative requires `cfg(test)`.

<!-- markdownlint-disable-next-line MD024 -->
#### Configuration

```toml
[no_expect_outside_tests]
additional_test_attributes = ["my_framework::test", "wasm_bindgen_test"]
```

Set `additional_test_attributes` to an array of attribute paths written as
strings. Each entry should match the path Whitaker sees on the test function,
for example `my_framework::test` or `wasm_bindgen_test`.

<!-- markdownlint-disable-next-line MD024 -->
#### Ancestor context propagation

`additional_test_attributes` now apply during ancestor context detection as
well as direct annotation matching. If a parent function is annotated with a
configured custom test attribute, Whitaker treats nested code within that
function as test context too, so `.expect()` remains allowed throughout that
ancestry chain.

```rust
// dylint.toml
// [no_expect_outside_tests]
// additional_test_attributes = ["my_framework::test"]

#[my_framework::test]
async fn my_test() {
    helper(); // allowed — ancestor is a recognized test function
}

fn helper() {
    let v: Option<u32> = Some(1);
    let _ = v.expect("value present"); // allowed — called from within test ancestry
}
```

<!-- markdownlint-disable-next-line MD024 -->
#### What is allowed

- Default markers such as `#[test]`, `#[::test]`,
  `#[::std::prelude::v1::test]`, `#[tokio::test]`, `#[async_std::test]`,
  `#[gpui::test]`, `#[rstest]`, `#[rstest::rstest]`, `#[rstest_parametrize]`,
  `#[rstest::rstest_parametrize]`, `#[case]`, and `#[rstest::case]`
- Project-specific markers listed in `additional_test_attributes`, such as
  `#[wasm_bindgen_test]`

<!-- markdownlint-disable-next-line MD024 -->
#### What is denied

Functions using `.expect()` will still be flagged when their test attribute is
not in Whitaker's default list and is not listed in
`additional_test_attributes`.

<!-- markdownlint-disable-next-line MD024 -->
#### How to fix

- Add the missing test marker to `additional_test_attributes` if the function is
  genuinely part of a supported test framework
- Change the attribute usage to a recognized form such as `#[test]`,
  `#[::test]`, `#[::std::prelude::v1::test]`, `#[tokio::test]`,
  `#[async_std::test]`, `#[gpui::test]`, `#[rstest]`, `#[rstest::rstest]`,
  `#[rstest_parametrize]`, `#[rstest::rstest_parametrize]`, `#[case]`, or
  `#[rstest::case]` where appropriate
- If the function is not test-only code, replace `.expect()` with explicit error
  handling such as `?` or `map_err`

______________________________________________________________________

### `rstest_helper_should_be_fixture`

<!-- markdownlint-disable-next-line MD024 -->
#### Purpose

Bootstraps the experimental lint that will recommend converting repeated helper
calls inside `#[rstest]` tests into injected `#[fixture]` parameters.

<!-- markdownlint-disable-next-line MD024 -->
#### Scope and behaviour

This lint is experimental: it runs only when you list it under
`[whitaker] experimental` in `dylint.toml`. The current implementation loads
configuration defaults, and passively collects local helper calls inside strict
`#[rstest]` tests, fingerprinting fixture-local, literal, `const`, and `static`
arguments for later aggregation. The lint remains diagnostic-silent: threshold
evaluation and actionable diagnostics are tracked by 8.2.3, while UI pass/fail
coverage is tracked by 8.2.4.

<!-- markdownlint-disable-next-line MD024 -->
#### Configuration

```toml
[rstest_helper_should_be_fixture]
min_calls = 2
min_distinct_tests = 2
require_identical_fixture_arg_names = false
provider_param_attributes = ["case", "values", "files", "future", "context"]
use_source_callee_fallback = false
```

`provider_param_attributes` lists `rstest` parameter attributes that should be
treated as data providers rather than fixture-local bindings. Entries may be
written either as bare names such as `case` or qualified names such as
`rstest::case`; Whitaker normalizes them to the shared detection policy.

<!-- markdownlint-disable-next-line MD024 -->
#### What is allowed

- Single-use helper calls inside `#[rstest]` tests
- Helper calls whose totals stay below `min_calls` or `min_distinct_tests`
- Parameter-provider uses covered by `provider_param_attributes`, such as
  `case`, `values`, `files`, `future`, and `context`

<!-- markdownlint-disable-next-line MD024 -->
#### What is denied

When diagnostic phases are implemented, `rstest_helper_should_be_fixture` will
deny repeated non-provider helper invocations across `#[rstest]` tests when
they meet or exceed both `min_calls` and `min_distinct_tests`. The
`require_identical_fixture_arg_names` setting controls whether candidate
fixture arguments must use the same names, and `use_source_callee_fallback`
controls whether source-callsite recovery may be used for macro-expanded callee
locations.

<!-- markdownlint-disable-next-line MD024 -->
#### How to fix

- Replace repeated helper calls with a shared `#[fixture]` parameter.
- If `require_identical_fixture_arg_names` is enabled, rename helper arguments
  so repeated calls use the same fixture argument names.
- Prefer provider attributes listed in `provider_param_attributes` for
  parameterized data inputs rather than modelling them as fixture-local helper
  calls.
- Tune `min_calls`, `min_distinct_tests`, and `use_source_callee_fallback` when
  repository conventions need stricter or looser matching.

______________________________________________________________________

### `test_must_not_have_example`

Warns when test function documentation includes example headings (for example
`# Examples`) or fenced code blocks.

**Configuration:**

```toml
[test_must_not_have_example]
additional_test_attributes = ["actix_rt::test", "my_framework::test"]
```

Use `additional_test_attributes` for frameworks not covered by default test
markers such as `#[test]`, `#[tokio::test]`, `#[async_std::test]`,
`#[gpui::test]`, and `#[rstest]`.

**How to fix:** Keep test docs focused on intent and assertions, and move
example/tutorial snippets into user-facing documentation.

```rust
// Before
#[test]
/// # Examples
/// ```rust
/// assert_eq!(sum(2, 2), 4);
/// ```
fn sums_values() { /* ... */ }

// After
#[test]
/// Verifies summation handles two positive integers.
fn sums_values() { /* ... */ }
```

______________________________________________________________________

### `no_std_fs_operations`

Enforces capability-based filesystem access by forbidding direct use of
`std::fs` operations.

**Configuration:**

```toml
[no_std_fs_operations]
excluded_crates = ["my_cli_entrypoint", "my_test_utilities"]
excluded_paths = ["my_app::legacy_io", "my_app::bin::migrate"]
```

The `excluded_crates` option allows specified crates to use `std::fs`
operations without triggering diagnostics. This is useful for:

- CLI entry points where ambient filesystem access is the intended boundary
- Test support utilities that manage fixtures with ambient access
- Build scripts or code generators that require direct filesystem operations

The `excluded_paths` option narrows an exclusion to individual modules rather
than a whole crate. Each entry is a fully qualified path anchored at the crate
identifier, and it matches on segment boundaries: `my_app::legacy_io` exempts
that module and everything nested beneath it (for example
`my_app::legacy_io::reader`), but never a sibling such as
`my_app::legacy_io_utils`. Reach for this when only a bounded corner of a crate
needs ambient filesystem access, while the rest stays under the capability
policy.

> **Note:** For both options, use Rust identifiers (underscores), not Cargo
> package names (hyphens). For example, use `my_cli_app` rather than
> `my-cli-app`, and `my_app::legacy_io` rather than `my-app::legacy_io`.
>
> **Note:** In-source `#[allow]` and `#[expect]` attributes are **not**
> honoured by this lint
> ([issue #270](https://github.com/leynos/whitaker/issues/270)). Annotating an
> item with `#[allow(no_std_fs_operations)]` leaves the diagnostic in place,
> and using `#[expect]` additionally reports an unfulfilled lint expectation
> for the same site. The lint emits through
> `LintContext::emit_span_lint`, which resolves the lint level at the
> visitor's current lint node rather than at the node that owns the offending
> code. Scope a suppression through `excluded_paths` instead; for a
> `which`-style PATH resolver, a single entry such as `my_app::paths` confines
> the exemption to the module that probes the system PATH.
>
> **Note:** A malformed `excluded_paths` entry is discarded rather than
> repaired, and a warning naming the rejected entry is logged under the
> `no_std_fs_operations` target. Malformed means an empty string, a bare
> `::`, or an entry with leading, trailing, or repeated separators. Rejection
> matters most for a trailing separator: `my_app::` would otherwise collapse
> to the crate-root prefix `my_app` and disable the lint across the whole
> crate, which is the opposite of the narrow, module-scoped exemption the
> entry was meant to express.
>
> **Note:** Unknown top-level keys in `[no_std_fs_operations]` are ignored with
> a warning, and the keys the installed lint does understand still apply. This
> keeps a configuration written for a newer Whitaker suite from silently
> disabling every exclusion when an older suite runs it. The warning names the
> ignored keys, the lint package version, and the suite revision that produced
> the lint, so a version skew is visible in the Cargo output. Update the suite
> to a revision that understands the keys, or remove them from `dylint.toml`.
> The
> [0.3.0 migration guide](v0-3-0-migration-guide.md#unknown-no_std_fs_operations-keys)
> describes the change and how `WHITAKER_SUITE_REVISION` supplies the revision.
>
> **Note:** A known key with an invalid value is different: the whole
> `[no_std_fs_operations]` section is discarded, no exclusions apply, and a
> warning reports the parse error. Fix the value rather than relying on the
> remaining keys, because the section is parsed as a unit.

**How to fix:** Replace `std::fs` with `cap_std`:

```rust
// Before
use std::fs;
fn read_config() -> std::io::Result<String> {
    fs::read_to_string("config.toml")
}

// After
use cap_std::fs::Dir;
use camino::Utf8Path;
fn read_config(config_dir: &Dir, path: &Utf8Path) -> std::io::Result<String> {
    config_dir.read_to_string(path)
}
```

______________________________________________________________________

### `no_unwrap_or_else_panic`

Denies panicking `unwrap_or_else` fallbacks on `Option`/`Result`, including
tests. Doctest runs remain exempt.

**Configuration:**

```toml
[no_unwrap_or_else_panic]
allow_in_main = true
```

**What is allowed:**

- Panicking `unwrap_or_else` fallbacks inside doctests
- Panicking `unwrap_or_else` fallbacks inside `main` when
  `allow_in_main = true`
- `unwrap_or_else(|| panic!("value was {:?}", value))` inside test code when
  the closure interpolates a runtime value into the panic message
- Non-panicking `unwrap_or_else` fallbacks

**What is denied:**

- `unwrap_or_else(|| panic!(..))` outside tests, subject to the standard
  denial
- `unwrap_or_else(|| panic!(..))` in tests unless the `panic!` message
  interpolates runtime values
- `unwrap_or_else(|| panic!("static message"))` in tests; use
  `.expect("static message")` instead
- `unwrap_or_else(|| value.unwrap())`

**How to fix:** Propagate errors with `?` or use `.expect()` with a clear
message if a panic is truly intended. In tests, replace
`unwrap_or_else(|| panic!("msg"))` with `.expect("msg")` for clarity and
brevity, unless the closure needs to interpolate runtime state for a more
useful diagnostic. The rule denies only closures whose `panic!` message does
not meet the interpolated-only test exception. When the closure contains a
static string literal in tests, prefer `.expect("static message")`; only
interpolated-only `panic!` fallbacks are permitted there.

______________________________________________________________________

### `string_continuation_style`

This lint is experimental. It runs only when you list it under
`[whitaker] experimental` in `dylint.toml`.

Flags string literals that hide a fragment boundary inside a source-line join:

```rust
let message = "first fragment \
               second fragment";
```

The trailing backslash removes the newline and the following indentation, so
the reader sees two lines and the program sees one string. The lint suggests a
`concat!()` expression, which keeps the same value and makes the boundary
explicit:

```rust
let message = concat!("first fragment ", "second fragment");
```

The lint runs on rustc's expanded syntax tree, which is why it can see through
formatting macros to the literal the user actually typed.

**Configuration:**

```toml
[string_continuation_style]
applicability = "manual"
excluded_crates = ["my_cli_app"]
excluded_paths = ["my_app::legacy_text"]
```

| Key               | Default    | Meaning                                                                         |
| ----------------- | ---------- | ------------------------------------------------------------------------------- |
| `applicability`   | `"manual"` | `"manual"` offers the rewrite as a hint; `"machine"` lets `cargo fix` apply it. |
| `excluded_crates` | `[]`       | Crate names whose literals are never diagnosed.                                 |
| `excluded_paths`  | `[]`       | Module paths, and everything nested beneath them, never diagnosed.              |

`excluded_crates` and `excluded_paths` take Rust identifiers with underscores,
not Cargo package names with hyphens. An application whose output is
deliberately formatted as wrapped source text is the usual reason to exclude a
crate.

**What is diagnosed:**

- A cooked string literal containing one or more source-line joins, where the
  literal is not the argument of a macro with a matcher that could depend on
  its shape
- A join inside a format string whose arguments are all positional or
  explicitly named, so no implicit capture is lost, and which was passed
  through one of the compiler's built-in formatting macros. A format string
  reached through a lookalike or a facade macro of the same name is not
  diagnosed, even when every argument is positional or explicitly named
- Several joins in one literal produce one diagnostic and one whole-literal
  rewrite, rather than a cascade
- A literal in a function that an attribute macro writes back, such as one under
  `#[rstest]`, `#[fixture]` or `#[tokio::test]`

**What is not diagnosed:**

- A literal written inside a macro invocation, such as `my_macro!("…")`, unless
  it is the format string of a built-in formatting macro, because a `:literal`
  matcher would reject `concat!()`
- Raw strings, which do not interpret continuation escapes at all
- Byte strings and C strings, where `concat!()` would change the type
- Format strings containing any implicit capture (`{name}`), because
  `concat!()` would turn the format string into macro output and disable the
  capture
- A joined literal that ends or begins with layout whitespace, since the
  whitespace expresses source layout rather than a fragment boundary
- Format strings already generated by `concat!()`, `include_str!()` or another
  eager macro, since there is no source literal to rewrite
- Files outside the workspace root and generated files beneath the target
  directory, which the user cannot annotate

**Crate-wide opt-out:** if a crate defines its own `println!`, `concat!` or
other name in the lint's known-macro set — by `macro_rules!`, `macro`, a `use`
that binds such a name, or `#[macro_use] extern crate` — the lint switches
itself off for that crate. A bare name check is only sound when the name cannot
be shadowed. The alternative is diagnosing literals passed to a user macro
whose matcher the rewrite could break.

A `use` counts by the name it *binds*, not by the path it names:
`use helpers::println as shout` binds `shout` and leaves `println!` untouched.

**Glob imports:** a glob written in the crate, including the `use super::*` that
`#[rstest]` cases expand to, does not switch the lint off. It does change the
suggestion, because `use some_crate::*` might bring in a `concat`, and a bare
`concat!(...)` would then be rejected as ambiguous (`E0659`):

```rust
let message = ::core::concat!("first fragment ", "second fragment");
```

In edition 2015, a crate that has `std` is offered `::std::concat!(...)`.

In a crate with `#![no_std]` or `#[no_implicit_prelude]`, a glob can supply
`println!` or another format macro with no ambiguity error. Such a crate, if it
also has a glob, has its plain literals diagnosed but not its format strings.

A glob also withholds every report in a `#![no_core]` crate, and in a crate
that binds another crate as `core` or `std`, because the qualified call might
not resolve. The [0.5.0 migration note](migrations/0.5.0.md) describes the
change in glob handling.

Only a glob written in the crate counts. The compiler prepends
`use std::prelude::rust_20xx::*;` to every crate, and that one is recognized by
its missing source location, not by its path.

Diagnostics are localized like the rest of the suite. To trace why a literal
was or was not diagnosed, run with:

```sh
RUST_LOG=string_continuation_style=debug cargo dylint --all
```

## Clone Detection: AST Feature Extraction

Whitaker's experimental clone detector runs in two passes. Pass A is a token
scan over the workspace that reports `WHK001` and `WHK002` clones. Pass B lifts
each candidate span into an abstract syntax tree (AST), scores structural
similarity, and reports the near-misses the token pass missed as `WHK003` in a
second SARIF run (see below).

**What the substrate does.** Given a source file and a candidate byte range,
`lower_span` validates a non-empty, UTF-8-aligned `ByteSpan`, parses the
supplied source, and lowers the smallest syntax subtree that covers the span
into a parser-independent `NormalizedTree`. Working from the smallest covering
subtree keeps the representation tied to the candidate rather than the whole
file. Lowering stops when the selected subtree exceeds 256 levels of depth or
10,000 normalized nodes. Non-trivia token leaves count towards the node budget.
The operation returns `AstError::TreeTooDeep` or `AstError::TreeTooLarge` when
it exceeds either limit, so callers can handle oversized candidates without
accepting a partial tree.

**Feature vectors.** From a `NormalizedTree`, extraction derives a
deterministic set of features:

- exact counts of each syntax kind;
- dyadic fixed-point depth weighting (`2^63 >> depth`), so weights halve with
  depth and collapse to zero beyond depth 63;
- production bigrams and trigrams (parent-to-child and
  grandparent-to-parent-to-child kind sequences); and
- an opaque hexadecimal canonical hash of the normalized subtree.

**Schema-versioned hashes.** Every canonical hash mixes in
`PARSER_SCHEMA_VERSION`, which is tied to the pinned parser snapshot. A
parser-schema change therefore changes every hash by design, intentionally
invalidating persisted snapshots and caches so stale AST fingerprints are never
reused across incompatible parser versions.

**Parser feature.** `whitaker_clones_core` enables its exact-pinned
`ra_ap_syntax` parser adapter through the default `parser` feature. The feature
is on by default; building the crate with it disabled makes `lower_span` return
`AstError::ParserUnavailable` instead of lowering anything.

**Type-3 refinement (SARIF Run 1).** The AST pass consumes the token pass's
fragments, candidates and accepted pairs through `refine_candidate_pairs`, then
`emit_run1` produces a second SARIF run. Run 1 is a complete refined view: it
carries every token-pass result forward and adds the near-misses the token pass
missed, so a consumer can read Run 1 alone.

- `WHK001` and `WHK002` results keep their rule and are marked
  `baselineState: "unchanged"` when the AST evidence agrees with the token
  verdict.
- A token-pass result is reclassified to `WHK003` with
  `baselineState: "updated"` only when the canonical trees differ *and* the
  cosine reaches the `type3` threshold. A `WHK003` result therefore can carry
  `tokenRuleId` `WHK001` or `WHK002`, recording the rule the token pass
  assigned.
- A physical pair no profile accepted is added as `WHK003` with
  `baselineState: "new"` when its cosine reaches the threshold, or as `WHK002`
  when the canonical trees are identical and the token pass simply missed the
  rename.

Every result records `properties.whitaker.refinement` (`carried`,
`reclassified` or `added`), which is Whitaker's own provenance channel.
`baselineState` is relative to the token pass of the same invocation, not to a
previous commit, so do not gate on `new` and do not treat a refined SARIF file
as a cross-commit baseline. Other SARIF tools may rewrite `baselineState`; read
provenance from `refinement` instead.

`properties.whitaker.cosine` holds the floored six-decimal cosine whenever the
AST evidence is conclusive and is absent otherwise, because `0.0` is a
meaningful cosine. Two different failure classes must not be confused here. A
**caller error** aborts the whole refinement: a fragment span that does not
describe its source text (an inverted, empty, out-of-bounds or
non-UTF-8-boundary span), or a build without the parser feature, returns a
typed error and no Run 1 at all. **Inconclusive evidence** affects one pair and
leaves the token verdict standing: a span the parser cannot reduce to a tree, a
tree above the node or depth budget, a tree below the minimum node count, or a
covering node far larger than the fragment. Recovering from the first means
fixing the input. Recovering from the second depends on which pass reported the
pair: an **accepted** token pair is carried forward unchanged, so its token
result still appears in Run 1, but a candidate the token pass did **not**
accept produces no Run 1 result at all, because there is no token result to
carry. The default `type3` threshold is `17/20`.

Run 1's producer name is `whitaker_clones_cli@ast`, and it records one
successful invocation. A merged log must place Run 1 first: `merge_runs` keeps
the first result per fragment key, so Run 0 first would discard every
reclassification.

Library consumers should see the
[0.3.0 migration guide](v0-3-0-migration-guide.md#type-3-refinement-additions)
for the source-breaking `whitaker_sarif` and `whitaker_clones_core` changes
that Run 1 introduces.

Contributors maintaining the pinned parser should follow the
[`ra_ap_syntax` re-pinning runbook](developers-guide.md#ra_ap_syntax-re-pinning-runbook)
in the Developer's Guide.

## Agent skills

Whitaker ships an agent-facing skill under
[`skills/addressing-whitaker-findings/`](../skills/addressing-whitaker-findings/SKILL.md).
It distils the remediation patterns from adopting the suite across more than
forty repositories: what each lint expects, which fixes hold up under review,
when an exclusion is legitimate, and the traps that cost earlier adopters
rework. The skill is written for an agent rather than a human reader, and it
covers the lints described in [Available Lints](#available-lints).

The skill lives in the repository rather than in a separate package, so it
tracks the suite as the lints change.

A skill is a directory holding a `SKILL.md` whose YAML frontmatter is an Agent
Skills manifest. The manifest `name` is the discovery name a strict loader
uses, so a manifest that omits it leaves the skill undiscoverable. Every
shipped skill directory matches its manifest `name`, so one identifier names
the skill both on disk and at the point of discovery.

Making the skill available means copying its directory into the skills
directory that an agent tool reads. For Claude Code that directory is
`~/.claude/skills/`; other tools that consume Agent Skills use their own:

```sh
git clone --depth 1 https://github.com/leynos/whitaker.git /tmp/whitaker
mkdir -p ~/.claude/skills/
cp -R /tmp/whitaker/skills/addressing-whitaker-findings ~/.claude/skills/
```

The repository gates every shipped manifest, so a malformed one cannot reach a
copy taken from it: `make lint` runs `skill-frontmatter-lint`,
`skill-manifest-validate`, and `skill-metadata-check` over each manifest. The
[Developer's Guide](developers-guide.md#skill-manifest-checks) records how
those targets behave and when to run them alone.
