#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
r"""Publish the Whitaker crates to crates.io, safely re-runnable.

A release publishes ``whitaker-common``, ``whitaker-installer``, and
``whitaker`` in lockstep. A partial publication (a network fault, a rate limit,
or a registry hiccup) would otherwise need hand-repair. This script asks the
registry which of the named versions already exist, then publishes only the
missing ones in one ``cargo publish`` invocation. That command packages and
verifies every named crate against a local staging registry before uploading
any, so a verification failure uploads nothing; a re-run completes a partial
publication from an earlier upload failure instead of failing on the crates
already present.

The script uses the standard library only, because it runs on a release runner
before any Python package is installed. It never sends a credential to the
registry API: only ``cargo`` receives ``CARGO_REGISTRY_TOKEN``, through the
environment it already reads. A version carrying SemVer build metadata is
refused, because ``cargo binstall`` strips ``+`` and cannot install the archive.

Examples
--------
::

    scripts/publish_crates.py --package whitaker-common \\
        --package whitaker-installer --package whitaker --version 0.4.0

    # Show what would be published without uploading.
    scripts/publish_crates.py --package whitaker --version 0.4.0 --dry-run

Exit codes: ``0`` when every package is published (or already was), ``1`` when
the registry answers ambiguously or ``cargo publish`` fails, and ``2`` on a
usage error.
"""

from __future__ import annotations

import argparse
import subprocess  # noqa: S404 - cargo is the tool under test.
import sys
import typing as typ
import urllib.error
import urllib.request

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence

#: The crates.io API base, overridable for tests through ``--registry-api``.
DEFAULT_REGISTRY_API: typ.Final[str] = "https://crates.io/api/v1"

#: A generic client name; crates.io requires a User-Agent and rejects a missing
#: one, but the script must not identify a person or machine.
USER_AGENT: typ.Final[str] = "whitaker-release-script"

#: How long to wait for the registry API before treating the answer as unknown.
REQUEST_TIMEOUT_SECONDS: typ.Final[float] = 30.0

#: The two registry answers this script interprets: present and absent.
HTTP_OK: typ.Final[int] = 200
HTTP_NOT_FOUND: typ.Final[int] = 404


class PublishError(Exception):
    """The registry answered ambiguously, or ``cargo publish`` failed."""


def reject_build_metadata(version: str) -> None:
    """Reject a release version carrying SemVer build metadata.

    ``cargo binstall`` strips build metadata from the resolved version, so a
    published crate version named with ``+`` cannot be installed from its
    release archive. Publication refuses such a version before asking the
    registry.

    Parameters
    ----------
    version
        The version every package must carry.

    Raises
    ------
    PublishError
        If ``version`` contains ``+``.
    """
    if "+" in version:
        raise PublishError(
            f"release version {version!r} contains SemVer build metadata ('+'); "
            "cargo binstall strips it, so published versions must omit build metadata"
        )


def is_published(registry_api: str, name: str, version: str) -> bool:
    """Report whether ``name`` ``version`` exists in the registry.

    Parameters
    ----------
    registry_api
        The registry API base, such as ``https://crates.io/api/v1``.
    name
        The crate name.
    version
        The crate version.

    Returns
    -------
    bool
        ``True`` for HTTP 200, ``False`` for HTTP 404.

    Raises
    ------
    PublishError
        For any other status, or when the request itself fails, so an unknown
        answer never becomes "publish it again" or "skip it".
    """
    url = f"{registry_api.rstrip('/')}/crates/{name}/{version}"
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(  # noqa: S310 - the URL is an operator option.
            request, timeout=REQUEST_TIMEOUT_SECONDS
        ) as response:
            status = response.status
    except urllib.error.HTTPError as error:
        status = error.code
    except OSError as error:
        raise PublishError(
            f"registry request for {name}/{version} failed: {error}"
        ) from error
    if status == HTTP_OK:
        return True
    if status == HTTP_NOT_FOUND:
        return False
    raise PublishError(
        f"registry answered {status} for {name}/{version}; refusing to guess "
        "whether it is published"
    )


def unpublished_packages(
    registry_api: str, packages: Sequence[str], version: str
) -> list[str]:
    """Return the packages whose ``version`` the registry does not have.

    Parameters
    ----------
    registry_api
        The registry API base.
    packages
        The crate names to check.
    version
        The version every package must carry.

    Returns
    -------
    list[str]
        The unpublished package names, in the order supplied.

    Raises
    ------
    PublishError
        If any registry answer is neither 200 nor 404.
    """
    return [
        package
        for package in packages
        if not is_published(registry_api, package, version)
    ]


def publish_command(packages: Sequence[str]) -> list[str]:
    """Return the ``cargo publish`` argument vector for ``packages``.

    Parameters
    ----------
    packages
        The crate names to publish together.

    Returns
    -------
    list[str]
        ``cargo publish --locked`` followed by one ``-p`` per package, matching
        the command the harness tests assert.
    """
    command = ["cargo", "publish", "--locked"]
    for package in packages:
        command.extend(["-p", package])
    return command


def run_cargo(command: Sequence[str]) -> None:
    """Run ``cargo`` with the supplied arguments.

    Parameters
    ----------
    command
        The full argument vector, whose first element is ``cargo``.

    Raises
    ------
    PublishError
        If ``cargo`` exits non-zero.
    """
    completed = subprocess.run(  # noqa: S603 - a fixed argument vector, no shell.
        command, check=False
    )
    if completed.returncode != 0:
        raise PublishError(
            f"cargo publish exited {completed.returncode}: {' '.join(command)}"
        )


def publish(
    registry_api: str,
    packages: Sequence[str],
    version: str,
    *,
    dry_run: bool,
) -> list[str]:
    """Publish the packages the registry lacks, in one ``cargo publish``.

    Parameters
    ----------
    registry_api
        The registry API base.
    packages
        The crate names to publish.
    version
        The version every package must carry.
    dry_run
        When ``True``, report the packages that would be published without
        calling ``cargo``.

    Returns
    -------
    list[str]
        The packages this run published or would publish.

    Raises
    ------
    PublishError
        If ``version`` carries build metadata, a registry answer is ambiguous,
        or ``cargo publish`` fails.
    """
    reject_build_metadata(version)
    missing = unpublished_packages(registry_api, packages, version)
    if not missing:
        print(f"publish_crates: all of {list(packages)} are published at {version}")
        return []
    command = publish_command(missing)
    if dry_run:
        print(f"publish_crates: would run {' '.join(command)}")
        return missing
    print(f"publish_crates: publishing {missing} at {version}")
    run_cargo(command)
    return missing


def build_parser() -> argparse.ArgumentParser:
    """Return the command-line parser for the publication script.

    Returns
    -------
    argparse.ArgumentParser
        The parser for the package, version, registry API, and dry-run options.
    """
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--package",
        action="append",
        dest="packages",
        required=True,
        metavar="NAME",
        help="a crate to publish; repeat for each package",
    )
    parser.add_argument(
        "--version", required=True, help="the version every crate carries"
    )
    parser.add_argument(
        "--registry-api",
        default=DEFAULT_REGISTRY_API,
        help=f"the registry API base (default: {DEFAULT_REGISTRY_API})",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="report what would be published without calling cargo",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    """Run the publication script and return its exit code.

    Parameters
    ----------
    argv
        The arguments to parse, defaulting to ``sys.argv[1:]``.

    Returns
    -------
    int
        ``0`` when every package is published, ``1`` on a registry or cargo
        failure, and ``2`` on a usage error.
    """
    args = build_parser().parse_args(argv)
    try:
        publish(
            args.registry_api,
            args.packages,
            args.version,
            dry_run=args.dry_run,
        )
    except PublishError as error:
        print(f"publish_crates: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
