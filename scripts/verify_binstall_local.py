#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
r"""Prove `cargo binstall` installs Whitaker from the packaged archives.

Before a release exists there is no GitHub asset to install, so binstall's
resolution cannot be proved against the real tables. This script closes that
gap on a pull request: it takes the archives the real packager produced, serves
them from a local HTTPS server under the release's URL shape, synthesizes each
manifest from the real one with only the origin rewritten, and runs the real
``cargo binstall`` with the compile and quick-install strategies disabled. It
then asserts every request path the server logged, that at least one returned
200, and that the installed binary is byte-identical to the packaged member.

The check runs once per target named with ``--target``, defaulting to all five.
The pull-request job packages host-built bytes under every supported target
triple and runs the default, so the real binstall resolves every archive name,
extension, and member path, including the Windows ``.zip`` override and
``.exe`` member; it does not execute the cross-target binaries. Passing
``--version`` more than once runs the same check for each version, so a
pre-release version such as ``0.4.0-rc.1`` proves that a ``-`` pre-release
survives binstall's rendering. Build metadata (``+build``) is not part of a
version's precedence and binstall strips it, so this check does not exercise
it; the naming property covers that rendering instead.

The script uses the standard library only, except that ``openssl`` (present on
every CI runner) makes the throwaway certificate. It binds only ``127.0.0.1``
on an ephemeral port and removes its certificate, key, and install root on
exit, including on failure.

Examples
--------
::

    scripts/verify_binstall_local.py --dist dist \\
        --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml

    # Prove the check can fail, by corrupting bin-dir in the synthesized table.
    scripts/verify_binstall_local.py --dist dist \\
        --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml \\
        --negative-control
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
import tomllib
import typing as typ
from dataclasses import dataclass
from pathlib import Path

from verify_binstall_artefacts import (
    PACKAGES,
    TARGETS,
    VerificationError,
    publish_dist,
    verify_dist,
)
from verify_binstall_runner import CaseTargets, RunContext, run_case
from verify_binstall_server import LocalServer, make_certificate

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence


@dataclass(frozen=True)
class VerifyRequest:
    """Everything one verification run needs beyond the archive directory."""

    manifests: dict[str, Path]
    versions: Sequence[str]
    targets: Sequence[str]
    binstall: Sequence[str]
    negative_control: bool


def _unique_versions(versions: Sequence[str]) -> tuple[str, ...]:
    """Return versions in first-seen order with repeats removed."""
    return tuple(dict.fromkeys(versions))


def verify(dist: Path, request: VerifyRequest) -> None:
    """Run every package, target, and version against the local server.

    Parameters
    ----------
    dist
        The directory holding the packaged archives.
    request
        The manifests, versions, targets, binstall command, and whether this
        is the negative control.
    """
    manifests = request.manifests
    versions = _unique_versions(request.versions)
    targets = request.targets
    binstall = request.binstall
    negative_control = request.negative_control
    for version in versions:
        _reject_build_metadata(version)
        verify_dist(dist, version, targets)

    work_root = Path(tempfile.mkdtemp(prefix="verify-binstall-local-"))
    try:
        cert, key = make_certificate(work_root)
        served = work_root / "served"
        for version in versions:
            publish_dist(dist, version, targets, served)
        context = RunContext(
            dist=dist,
            work=work_root,
            cert=cert,
            binstall=binstall,
            negative_control=negative_control,
        )
        with LocalServer(served, cert, key) as server:
            for version in versions:
                for package in PACKAGES:
                    for target in targets:
                        run_case(
                            context,
                            server,
                            CaseTargets(
                                package=package,
                                version=version,
                                target=target,
                                source_manifest=manifests[package],
                            ),
                        )
    finally:
        shutil.rmtree(work_root, ignore_errors=True)


def _reject_build_metadata(version: str) -> None:
    """Reject a version carrying SemVer build metadata.

    ``cargo binstall`` strips ``+`` before rendering its URL, so it can never
    fetch an archive named with build metadata. Rejecting the version here
    gives a clear failure instead of letting the tool 404 and fall back.

    Parameters
    ----------
    version
        The release version, without a leading ``v``.

    Raises
    ------
    VerificationError
        If ``version`` contains ``+``.
    """
    if "+" in version:
        raise VerificationError(
            f"version {version!r} contains SemVer build metadata ('+'); "
            "cargo binstall strips it, so the archive cannot be fetched"
        )


def manifest_version(manifest: Path) -> str:
    """Return a manifest's package version, inherited or literal.

    Parameters
    ----------
    manifest
        A workspace root ``Cargo.toml`` (which declares the version literally)
        or a member manifest that inherits ``[workspace.package].version``.

    Returns
    -------
    str
        The package's version.

    Raises
    ------
    VerificationError
        If the manifest cannot be read or parsed, or declares no usable
        version.
    """
    try:
        document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise VerificationError(f"cannot read {manifest}: {error}") from error
    match document:
        case {"package": {"version": str() as version}}:
            return version
        case {"workspace": {"package": {"version": str() as version}}}:
            return version
        case _:
            raise VerificationError(f"{manifest} declares no version")


def build_parser() -> argparse.ArgumentParser:
    """Return the command-line parser for the local binstall check.

    Returns
    -------
    argparse.ArgumentParser
        The parser for the distribution, manifest, version, target, binstall
        command, and negative-control options.
    """
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--root-manifest", type=Path, required=True)
    parser.add_argument("--installer-manifest", type=Path, required=True)
    parser.add_argument(
        "--version",
        action="append",
        dest="versions",
        metavar="VERSION",
        help="a version to check; repeat for several (default: the manifest version)",
    )
    parser.add_argument(
        "--target",
        action="append",
        dest="targets",
        metavar="TRIPLE",
        help="a target to resolve; repeat for several (default: all five)",
    )
    parser.add_argument(
        "--binstall",
        default="cargo binstall",
        help="the command that runs binstall (default: 'cargo binstall')",
    )
    parser.add_argument(
        "--negative-control",
        action="store_true",
        help="corrupt bin-dir and require binstall to fail after a fetch",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    """Run the local binstall check and return its exit code.

    Parameters
    ----------
    argv
        The arguments to parse, defaulting to ``sys.argv[1:]``.

    Returns
    -------
    int
        ``0`` on success, ``1`` when the check reveals a defect, ``2`` on a
        usage error.
    """
    args = build_parser().parse_args(argv)
    manifests = {
        "whitaker": args.root_manifest,
        "whitaker-installer": args.installer_manifest,
    }
    try:
        versions = _unique_versions(
            args.versions or [manifest_version(args.root_manifest)]
        )
        targets = tuple(args.targets) if args.targets else TARGETS
        verify(
            args.dist,
            VerifyRequest(
                manifests=manifests,
                versions=versions,
                targets=targets,
                binstall=tuple(args.binstall.split()),
                negative_control=args.negative_control,
            ),
        )
    except VerificationError as error:
        print(f"verify_binstall_local: {error}", file=sys.stderr)
        return 1
    outcome = "negative control passed" if args.negative_control else "installed"
    print(f"verify_binstall_local: {outcome} for {', '.join(PACKAGES)} at {versions}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
