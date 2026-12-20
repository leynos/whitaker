#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
r"""Verify and describe the Whitaker release artefact set.

The release workflow publishes, for each supported target, one archive per
release executable (``whitaker`` and ``whitaker-installer``) and a ``.sha256``
sidecar beside each. This script holds the naming scheme and the checks that
depend on it, so the workflow and the Makefile share one definition rather than
restating archive names in shell.

The script uses the standard library only, because the release runs before any
Python package is installed: the CI runners' ``python`` may be older than the
interpreter ``uv`` selects here, so nothing outside the standard library may be
imported.

Subcommands
-----------
``check-archive``
    Assert an archive holds exactly one regular-file member at ``--member`` and
    that its ``.sha256`` sidecar verifies.
``check-complete``
    Assert the release set under ``DIST`` is complete for ``--version``: every
    supported target has both packages' archives and both sidecars, and every
    sidecar verifies. ``--host-target`` narrows the required targets to the
    dry run's host triple. Build-metadata versions are refused because
    ``cargo binstall`` strips ``+``.
``cli-archives-expected``
    Print ``expected=true`` or ``expected=false`` for ``VERSION``, according to
    the first version that carries ``whitaker-*`` archives.
``manifest-version``
    Print ``version=V`` for a workspace member that inherits its version from
    ``[workspace.package]``, failing when it does not.

Examples
--------
::

    scripts/release_assets.py cli-archives-expected 0.4.0
    scripts/release_assets.py check-complete dist --version 0.4.0
    scripts/release_assets.py check-archive \\
        dist/whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz \\
        --member whitaker-x86_64-unknown-linux-gnu-v0.4.0/whitaker
    scripts/release_assets.py manifest-version Cargo.toml

Every subcommand exits 1 with a named reason on failure and 2 on a usage error.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from release_asset_layout import (
    PACKAGES,
    TARGETS,
    WINDOWS_TARGET,
    READ_BUFFER_SIZE,
    ReleaseAssetError,
    archive_extension,
    archive_name,
    archive_members,
    check_archive,
    check_complete,
    compute_sha256,
    is_regular_file_member,
    member_name,
    member_path,
    reject_build_metadata,
    sidecar_digest,
    verify_sidecar,
)
from release_asset_versions import (
    FIRST_CLI_ARCHIVE_VERSION,
    SemVer,
    cli_archives_expected,
    manifest_version,
    parse_semver,
)

__all__ = [
    "FIRST_CLI_ARCHIVE_VERSION",
    "PACKAGES",
    "READ_BUFFER_SIZE",
    "ReleaseAssetError",
    "SemVer",
    "TARGETS",
    "WINDOWS_TARGET",
    "archive_extension",
    "archive_members",
    "archive_name",
    "check_archive",
    "check_complete",
    "cli_archives_expected",
    "compute_sha256",
    "is_regular_file_member",
    "main",
    "manifest_version",
    "member_name",
    "member_path",
    "parse_semver",
    "reject_build_metadata",
    "sidecar_digest",
    "verify_sidecar",
]


def _check_archive_command(args: argparse.Namespace) -> int:
    """Run ``check-archive`` and return its exit code."""
    check_archive(args.archive, args.member)
    print(f"release_assets: {args.archive.name} holds exactly {args.member!r}")
    return 0


def _check_complete_command(args: argparse.Namespace) -> int:
    """Run ``check-complete`` and return its exit code."""
    targets = (args.host_target,) if args.host_target else TARGETS
    checked, archives, sidecars = check_complete(args.dist, args.version, targets)
    print(
        f"release_assets: complete ({checked} target(s), {archives} archive(s), "
        f"{sidecars} checksum(s))"
    )
    return 0


def _cli_expected_command(args: argparse.Namespace) -> int:
    """Run ``cli-archives-expected`` and return its exit code."""
    expected = cli_archives_expected(args.version)
    print(f"expected={'true' if expected else 'false'}")
    return 0


def _manifest_version_command(args: argparse.Namespace) -> int:
    """Run ``manifest-version`` and return its exit code."""
    print(f"version={manifest_version(args.manifest)}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    """Return the command-line parser for the release-asset checks.

    Returns
    -------
    argparse.ArgumentParser
        The parser for the ``check-archive``, ``check-complete``,
        ``cli-archives-expected``, and ``manifest-version`` subcommands.
    """
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    subcommands = parser.add_subparsers(dest="command", required=True)

    check_archive_parser = subcommands.add_parser(
        "check-archive", help="assert an archive's single member and checksum"
    )
    check_archive_parser.add_argument("archive", type=Path)
    check_archive_parser.add_argument(
        "--member", required=True, help="the single member path the archive must hold"
    )
    check_archive_parser.set_defaults(handler=_check_archive_command)

    check_complete_parser = subcommands.add_parser(
        "check-complete", help="assert the release set is complete for a version"
    )
    check_complete_parser.add_argument("dist", type=Path)
    check_complete_parser.add_argument("--version", required=True)
    check_complete_parser.add_argument(
        "--host-target",
        metavar="TRIPLE",
        help="require only this host target (the dry run's host-only mode)",
    )
    check_complete_parser.set_defaults(handler=_check_complete_command)

    expected_parser = subcommands.add_parser(
        "cli-archives-expected", help="report whether a version carries CLI archives"
    )
    expected_parser.add_argument("version")
    expected_parser.set_defaults(handler=_cli_expected_command)

    manifest_parser = subcommands.add_parser(
        "manifest-version", help="print the workspace version a member inherits"
    )
    manifest_parser.add_argument("manifest", type=Path)
    manifest_parser.set_defaults(handler=_manifest_version_command)

    return parser


def main(argv: list[str] | None = None) -> int:
    """Run the requested subcommand and return its exit code.

    Parameters
    ----------
    argv
        The arguments to parse, defaulting to ``sys.argv[1:]``.

    Returns
    -------
    int
        ``0`` on success, ``1`` on a violated invariant, and ``2`` on a usage
        error (which ``argparse`` raises before this function's body runs).
    """
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        result: int = args.handler(args)
    except ReleaseAssetError as error:
        print(f"release_assets: {error}", file=sys.stderr)
        return 1
    return result


if __name__ == "__main__":
    sys.exit(main())
