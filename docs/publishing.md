# Publishing Whitaker crates

This guide explains how to publish Whitaker packages to
[crates.io](https://crates.io). The dependency order is `whitaker-common`,
`whitaker-installer`, then the root `whitaker` CLI. The root CLI uses the
installer library; the installer in turn uses the shared support crate.

## Preconditions

- Each of the three crates lists this repository as a
  [trusted publisher](https://crates.io/docs/trusted-publishing) on crates.io,
  as [Publish](#publish) describes. Publishing by hand instead needs a
  crates.io token and `cargo login`.
- The working tree is clean, and the release version is agreed.
- The release notes and changelog (if maintained) are up-to-date.

## Version and metadata

1. Bump `[workspace.package].version` in the root `Cargo.toml`. All three
   published crates inherit it (`version.workspace = true`), so one edit sets
   the release version.
2. Update the workspace dependency versions in `Cargo.toml` to match the
   published dependencies.
3. Regenerate the lockfile if needed.

The release is structural lockstep: both the build legs and the tagged publish
job read each crate's version through `cargo metadata` and fail unless the tag
is `v` followed by the shared workspace version. A half-bumped manifest cannot
reach a tag.

Submit the lockstep bump for review before publishing either crate. CI's
`installer-msrv-check` packages `whitaker-common` in a temporary copy of the
workspace, then uses that package only for command-scoped verification of the
packaged installer under Rust 1.88. The source manifests and lockfile remain
unchanged. The installer's normalized archive manifest must still declare only
the registry version of `whitaker-common`, and the release must publish
`whitaker-common` first. The temporary patch proves the package builds before
the new registry version exists; it does not claim that the registry copy has
already been published. See
[#405](https://github.com/leynos/whitaker/issues/405).

## Pre-publish validation

Run the project publish gate to ensure production-like builds and packaging
succeed:

```sh
make publish-check PUBLISH_PACKAGES="whitaker-common whitaker-installer"
```

This target builds the workspace and each lint library, then packages the
crates named in `PUBLISH_PACKAGES`, which here means `whitaker-common` and
`whitaker-installer`. For `whitaker-installer`, it invokes the same staged MSRV
gate used by CI; other packages use the ordinary Cargo package command. The
target runs under `set -eu`, so any failed step aborts the gate immediately
rather than continuing with a partial validation.

The root `whitaker` package is deliberately absent. `publish-check` runs
`cargo package` without `--no-verify`, so Cargo builds each package against its
registry dependencies; `whitaker` depends on the `whitaker-installer` version
being released, and that version is not in the registry until this release
publishes it. Once `whitaker-installer` is available, validate the root package
with `make publish-check PUBLISH_PACKAGES=whitaker` as a post-publication step.

CI checks all three packages before publication with `make package-root-cli`, a
verified multi-package
`cargo package --locked -p whitaker-common -p whitaker-installer -p whitaker`
(D-11). Cargo resolves each packaged crate against its siblings through a local
staging registry and verifies every named crate, which is the same check
`cargo publish` runs at release time. A packaging failure in any of the three
therefore surfaces on a pull request rather than first appearing at a tag; the
earlier check used `--no-verify` and command-scoped `patch.crates-io`
overrides, and proved only the file list.

It runs no tests. The coverage job is the single execution of the suite per
pull request, so re-running it here would bill twice for one result; see "One
execution of the test suite per pull request" in the developers' guide.

Before building the lint libraries, `publish-check` provisions the pinned
Dylint tools by delegating to `scripts/install-dylint-tools.sh`. Nothing is
built from source: the script downloads the upstream `trailofbits/dylint`
prebuilt Linux release archives for `cargo-dylint` and `dylint-link` and
verifies each against a SHA-256 digest pinned in the script, so a gate never
spends minutes recompiling a host tool that upstream already publishes as a
trusted binary. Only a version with a pinned digest can be installed; a request
for any other version is a hard error rather than an unverified download or a
silent fall back to a source build.

The script compares any installed `cargo-dylint` against
`CARGO_DYLINT_VERSION`, probing it as `cargo-dylint dylint --version` because
since 6.x the binary rejects a bare `--version`. `dylint-link` cannot report
its own version at all: it is a linker shim that forwards `--version` to `cc`,
so its presence is instead detected from an executable at
`DYLINT_TOOLS_DIR/bin/dylint-link` or a system copy on `PATH`, replacing the
former `cargo install --list` probe. Tools that are missing or mismatched are
installed into `DYLINT_TOOLS_DIR` (default `~/.cache/whitaker-dylint-tools`), a
durable directory rather than a per-run temporary root, so CI can cache the
tools under one owner and a warm run observes a hit instead of repeating the
download. The Makefile prepends that directory's `bin/` to `PATH` before
invoking the script, so the pinned versions take precedence without touching
any system-wide install. The script still accepts the trailing `CARGO` and
`TOOLCHAIN` arguments, but only so the caller's contract is unchanged now that
no Cargo build occurs; neither participates in the download-and-verify install
path. If either install fails, the script exits non-zero and the gate fails
fast rather than proceeding with stale or unverified tools. This behaviour is
covered by `tests/workflows/test_install_dylint_tools.py`.

The installer declares Rust 1.88 as its minimum supported Rust version. Before
publishing, run the locked staged packaged-crate install check as well as the
publish gate:

```sh
make installer-msrv-check
```

The installer keeps `zip` at the 7.2-compatible line because `zip` 8 requires
Rust 1.88. Its dependency configuration enables only the Deflate feature needed
by the installer, so do not broaden that constraint without rechecking the Rust
1.88 build.

That check uses the committed lockfile. The
[fresh consumer check](developers-guide.md#fresh-consumer-check) builds all
three crates without it, as a user would. Before a release, start it with
`gh workflow run fresh-consumer.yml` and publish only if it passes.

To validate the release archive path used by the release workflow on the
current host platform, run:

```sh
make release-installer-dry-run
```

This target builds both executables (in separate commands) and the packager,
invokes `whitaker-package-installer` for each, generates checksums, checks each
archive's single member and the set's completeness with
`scripts/release_assets.py`, and runs the built `whitaker --version`, so
release packaging issues are caught before tagging or publishing. Pass
`RELEASE_DIST_DIR=<empty-or-absent dir>` to keep the archives instead of using
a temporary directory. It is a POSIX-shell target that requires a non-empty
`CARGO` and checks for the required `awk`, `jq`, `mktemp`, `rustc`, and `uv`
commands before doing build work. On Windows, run it from an environment that
provides those tools, such as the Bash shell used by CI.

## Linux compatibility baseline

Published `x86_64-unknown-linux-gnu` installer, dependency-tool, and lint
artefacts support Ubuntu 22.04 and its glibc 2.35 runtime. Their release matrix
entries therefore use the explicit `ubuntu-22.04` runner rather than the moving
`ubuntu-latest` label.

Before upload, release jobs run `scripts/check_glibc_baseline.py` over every
published ELF executable or shared library and reject a required symbol newer
than `GLIBC_2.35`. The tagged workflow then downloads and extracts the packaged
x86_64 installer and dependency archives on Ubuntu 22.04 and executes the
installer, `cargo-dylint`, and `dylint-link`. Do not change the runner baseline
or maximum symbol version independently; update the ADR, checker calls, and
packaged smoke contract together.

## Dry run

Review all three packages before pushing the tag, because the release publishes
them together without a pause between them:

```sh
cargo publish --locked --dry-run \
  -p whitaker-common -p whitaker-installer -p whitaker
```

Cargo packages the three crates together and resolves each against its siblings
through a local staging registry, so the dry run works before any of them is on
crates.io. Naming one crate alone does not: Cargo then looks for its siblings
in the registry.

Review the package contents in the output. If files need to be excluded or
included, adjust that crate's manifest (`common/Cargo.toml`,
`installer/Cargo.toml` or the root `Cargo.toml`), then repeat the dry run.

Publishing the root `whitaker` package reserves that crates.io name. Perform
that first publication only after the release gates and package contents have
been reviewed. From release 0.4.0 the release publishes GitHub release archives
for the executable as well, so `cargo binstall whitaker` downloads a prebuilt
binary; the 0.3.0 crate on crates.io has no such archive and builds from source.

## Publish

Push an annotated `v<version>` tag on a commit that is on `main`. Once the
GitHub release has its assets, the `publish-crates-io` job in `release.yml`
publishes the three crates by trusted publishing: it exchanges GitHub's
identity for a token that lasts 30 minutes, so the repository stores no
registry secret.

crates.io accepts that exchange only from the publisher registered for each
crate. In the settings of `whitaker-common`, `whitaker-installer` and
`whitaker`, register:

| Field             | Value         |
| ----------------- | ------------- |
| Repository owner  | `leynos`      |
| Repository name   | `whitaker`    |
| Workflow filename | `release.yml` |
| Environment       | `crates-io`   |

_Table: The trusted publisher to register for each crate._

The repository's `crates-io` environment admits only `v*` tags and waits for a
maintainer's approval before the job starts. To repeat a failed publication,
re-run the failed jobs of the tag's own run. A run dispatched from a branch
cannot enter the environment; dispatch it with `--ref v<version>` instead.

If trusted publishing is unavailable, check out the tag, sign in with
`cargo login`, and run the same script by hand. It skips every version that is
already on crates.io, so it also completes a partial publication:

```sh
scripts/publish_crates.py --version <version> \
  --package whitaker-common --package whitaker-installer --package whitaker
```

The release's binstall checks wait for the trusted job, so they are skipped
when it fails, and publishing by hand does not start them. Run both before
finishing the release:

```sh
gh workflow run verify-binstall.yml -f tag=v<version> -f verify=installer
gh workflow run verify-binstall.yml -f tag=v<version> -f verify=cli
```

The job publishes through `scripts/publish_crates.py` (D-4). The script asks
crates.io which of the three versions already exist, skips those, then
publishes the remainder in one `cargo publish -p … -p …`. Multi-package
publication packages and verifies every named crate against a local staging
registry before uploading any, so a verification failure uploads nothing;
re-running the job completes a partial publication from an earlier upload
failure instead of failing on the crates already present.

## Rolling release publication

`rolling-release.yml` publishes prebuilt lint libraries to the `rolling`
release on every push to `main`. Publication is in place: the release and its
tag are never deleted or moved, and new assets are uploaded before superseded
ones are removed. Four rules protect the result.

- **The guard runs before any upload.** `scripts/check_prune_safety.py`
  reproduces the prune the oldest selectable installer performs (the tag in
  `OLDEST_INSTALLER_TAG`) and refuses an archive that would leave a standalone
  library beside the suite. It also holds every archive name to the producer's
  grammar: one of the five targets in `installer/src/artefact/target.rs`, a
  7-40 character lowercase hexadecimal commit SHA, and the target's own library
  prefix and extension for every member. Each sidecar manifest must match its
  archive and the toolchain the shared-actions snapshot table maps that
  installer to. Any problem exits non-zero and stops the job, so nothing is
  uploaded.
- **Clean-up fails closed on an incomplete manifest download.** The publisher
  records the release's manifests and the staged manifests before uploading,
  then downloads every manifest afterwards. If the download omits any of them,
  or any lacks a non-empty string `git_sha`, `toolchain` or `target`, the
  script stops before deleting anything. A manifest that appears after the
  inventory is parsed and retained too: the reference set is whatever the
  release holds, not only what this run expected. A target whose build leg
  failed keeps its old archive and manifest, and the clean-up preserves the
  archive that manifest names.
- **Publishes are serialized.** The `publish` job joins the constant
  concurrency group `rolling-release-publish` with `cancel-in-progress: false`.
  Two runs never interleave their inventory, uploads, manifest read and
  clean-up. A newer pending run replaces an older pending one, and GitHub does
  not promise to start pending runs in trigger order, so publication makes no
  commit-order promise. Cancellation stays off because a cancelled run would
  abandon its upload part-way.
- **A late failure does not roll back earlier uploads.** Uploading a new asset
  name is additive, so a failure after that upload leaves the asset in place
  and the next successful publish reconciles the superseded ones. A replacement
  is different: `gh release upload --clobber` deletes the existing asset before
  it uploads the new bytes, so a failure during a manifest or rebuilt-archive
  replacement can leave that asset absent until a later successful publish
  uploads it again. The publisher does not claim a complete generation across a
  failed replacement.

## Clippy snapshot assets

Every installer embeds `installer/clippy-snapshot.toml` and, at install time,
downloads the Clippy history it pins from the `rolling` release. The release
workflows publish it alongside the other assets:

- **Naming.** `whitaker-clippy-snapshot-<commit>.bundle` and a
  `whitaker-clippy-snapshot-<commit>.bundle.sha256` sidecar in `sha256sum`
  format. The commit is the pinned Clippy `main` commit.
- **One integrity pair.** Each workflow's `clippy-snapshot` job runs
  `scripts/prepare-clippy-snapshot-assets.sh`, which treats the bundle and its
  sidecar as one pair. It does nothing when both are published, and builds both
  with `make clippy-snapshot-bundle` when neither is. When only the bundle is
  published (an interrupted publication), it derives the sidecar from those
  published bytes, verifies them fully, and stages only the sidecar. When only
  the sidecar is published, it refuses and names the `gh release delete-asset`
  command that clears the orphan. The publish step and
  `publish-rolling-release.sh` both refuse to pair a rebuilt bundle with a
  published one.
- **Publication order.** The bundle is uploaded with the other new assets,
  before the rolling manifests are replaced, so no manifest is published
  without the snapshot its installers need. `publish` refuses to run when the
  pinned bundle was neither built nor already published.
- **Retention.** A published snapshot is never replaced: bundles are
  content-identical under one name but not byte-identical, and replacing one
  would change the digest under an installer mid-download. Snapshots for older
  pins are never deleted, because installers built before a re-pin still
  download them.
- **Post-publication checks.** `verify-published-bootstrap`, in both
  workflows, installs the published suite, Dylint tools, and snapshot on a
  fresh runner with `--no-source-fallback`. It then runs
  `scripts/verify-published-snapshot.sh` (the published sidecar matches, the
  generation verifies, and a tampered copy is refused with `github.com` denied)
  and `scripts/verify-installed-bootstrap.sh`, which covers these cases:
  - a cold run that must emit `no_std_fs_operations`;
  - a warm run that must reuse the driver byte for byte;
  - two simultaneous cold runs;
  - a relocated data root;
  - a deleted snapshot that must fail clearly.

  In `release.yml`, `verify-binstall` repeats the installed-bootstrap check
  with the released installer on Linux, macOS, and Windows, using the
  PowerShell wrapper on Windows.

## Release archives

The tagged `release.yml` builds, checks, and uploads, for each of the five
supported targets, one archive per release executable and a `.sha256` sidecar
each. `check_glibc_baseline.py` runs over both x86_64 Linux binaries, and
`scripts/release_assets.py check-complete` requires both archives and both
sidecars for every one of the five targets; the dry run passes `--host-target`
to check only its host target. Build-artefact download failures fail the
`publish` job rather than being tolerated.

Release versions must omit SemVer build metadata (`+`): `cargo-binstall` strips
build metadata from the version it resolves, so an archive named with `+`
cannot be installed. The build leg, publication tag check, `check-complete`,
`publish_crates.py`, the local binstall verifier, and the dry-run recipe all
reject such versions.

- **Naming and layout.** `whitaker-installer-<target>-v<version>.tgz` and
  `whitaker-<target>-v<version>.tgz` (`.zip` on `x86_64-pc-windows-msvc`). Each
  archive holds one regular file at `<package>-<target>-v<version>/<package>`
  (`.exe` on Windows). The root CLI's `[package.metadata.binstall]` table names
  these, identical to the installer's apart from the package name.
- **Separate builds.** Each leg builds the installer with
  `cargo build -p whitaker-installer` and the CLI with
  `cargo build -p whitaker` in two commands. Resolver 2 unifies features across
  one command, so a combined build changes the installer's dependency feature
  set.
- **Published package.** binstall reads the table from the manifest of the
  version it resolves, so an archive is only reachable once the matching crate
  version is on crates.io. That is why the release publishes the crate and the
  archive together.
- **First CLI-archive version.** Release archives for `whitaker` exist from
  0.4.0. The 0.3.0 release carries none, so `cargo binstall whitaker@0.3.0`
  builds from source. `release_assets.py cli-archives-expected` is the single
  source of that floor; the binstall verification jobs skip the CLI below it
  and fail on a missing archive above it.
- **Fail-closed on build failures.** `release-compatibility` requires both build
  matrices to have succeeded and the x86_64 set to be complete and runnable
  before publication, and `publish` requires both producers and compatibility
  to have succeeded plus every target with any archive to carry both packages.
  A failed leg blocks the release; a release with an installer and no CLI
  archive is incomplete.

## After publishing

- Confirm the new releases appear on crates.io for the
  [whitaker-common](https://crates.io/crates/whitaker-common), [whitaker-installer](https://crates.io/crates/whitaker-installer),
  and [whitaker](https://crates.io/crates/whitaker) crates.
- From 0.4.0, confirm `verify-binstall` and `verify-binstall-cli` passed:
  `cargo binstall --no-confirm --disable-strategies compile,quick-install
  whitaker@<version>`
  installs the prebuilt binary on Linux, macOS, and Windows, and
  `whitaker --version` prints `whitaker <version>`.
- Announce the release through the agreed channels (team chat, mailing list,
  or social updates).
- Verify documentation links for the installer still resolve (for example, the
  `documentation` URL in `Cargo.toml`).
- Update related documentation that references the published version (for
  example, Whitaker suite integration guidance) if applicable.
- Update any release notes and changelog entries.
