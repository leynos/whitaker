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
A pull-request job packages only the host target, so it passes ``--target`` for
that triple; the Windows ``.zip`` override and ``.exe`` member are covered by
the naming property test and by the three-OS ``verify-binstall-cli`` job after
release. Passing ``--version`` more than once runs the same check for each
version, so a pre-release version such as ``0.4.0-rc.1`` proves that a ``-``
pre-release survives binstall's rendering. Build metadata (``+build``) is not
part of a version's precedence and binstall strips it, so it is not tested.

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
import subprocess  # noqa: S404 - cargo binstall is the tool under test.
import sys
import tarfile
import tempfile
import tomllib
import typing as typ
import zipfile
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

from verify_binstall_artefacts import (
    PACKAGES,
    TARGETS,
    WINDOWS_TARGET,
    VerificationError,
    archive_name,
    corrupt_bin_dir,
    member_name,
    publish_dist,
    read_binstall_table,
    rewrite_origin,
    synthesize_manifest,
    verify_dist,
)
from verify_binstall_server import LocalServer, RequestLog, make_certificate

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence

#: binstall's exit code when every strategy it may use is disabled and none
#: applies; the negative control requires a non-zero outcome.
DISABLED_STRATEGY_EXIT: typ.Final[int] = 94

#: The hash buffer size; large enough to keep syscalls low without loading an
#: archive into memory.
READ_BUFFER_SIZE: typ.Final[int] = 64 * 1024


@dataclass(frozen=True)
class InstallCase:
    """One package, version, and target to install, and where its files live."""

    package: str
    version: str
    target: str
    manifest: Path
    root: Path
    cert: Path


def binstall_command(case: InstallCase, binstall: Sequence[str]) -> list[str]:
    """Return the ``cargo binstall`` argument vector for one case.

    Parameters
    ----------
    case
        The package, version, target, and paths to install.
    binstall
        The command prefix that runs binstall.

    Returns
    -------
    list[str]
        The full argument vector, with compile and quick-install disabled.
    """
    return [
        *binstall,
        "--no-confirm",
        "--no-track",
        "--disable-strategies",
        "compile,quick-install",
        "--root-certificates",
        str(case.cert),
        "--manifest-path",
        str(case.manifest),
        "--root",
        str(case.root),
        "--install-path",
        str(case.root / "bin"),
        "--targets",
        case.target,
        f"{case.package}@{case.version}",
    ]


def installed_binary(root: Path, package: str, target: str) -> Path:
    """Return the path binstall installs the binary to."""
    suffix = ".exe" if target == WINDOWS_TARGET else ""
    return root / "bin" / f"{package}{suffix}"


def file_digest(path: Path) -> str:
    """Return the SHA-256 digest of a file."""
    hasher = sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(READ_BUFFER_SIZE):
            hasher.update(chunk)
    return hasher.hexdigest()


def extract_member(archive: Path, member: str, destination: Path) -> Path:
    """Extract one member of an archive to ``destination``.

    Parameters
    ----------
    archive
        A ``.tgz`` or ``.zip`` archive.
    member
        The member path to extract.
    destination
        Where to write the extracted member.

    Returns
    -------
    Path
        ``destination``.

    Raises
    ------
    VerificationError
        If the member is absent.
    """
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as handle, handle.open(member) as source:
            destination.write_bytes(source.read())
        return destination
    with tarfile.open(archive, "r:gz") as handle:
        extracted = handle.extractfile(member)
        if extracted is None:
            raise VerificationError(f"{archive.name} has no member {member!r}")
        with extracted:
            destination.write_bytes(extracted.read())
    return destination


def assert_requests(log: RequestLog, version: str, targets: Sequence[str]) -> None:
    """Assert every request was for an expected archive and one succeeded.

    Parameters
    ----------
    log
        The server's request log.
    version
        The version served.
    targets
        The targets the check resolves.

    Raises
    ------
    VerificationError
        If a request path is unexpected or none returned 200.
    """
    allowed = {
        f"/v{version}/{archive_name(package, target, version)}"
        for package in PACKAGES
        for target in targets
    }
    unexpected = sorted({path for path in log.paths() if path not in allowed})
    if unexpected:
        raise VerificationError(f"unexpected request paths: {unexpected}")
    if not log.succeeded():
        raise VerificationError("no request returned 200")


@dataclass(frozen=True)
class RunContext:
    """The shared state every case in one run uses."""

    dist: Path
    work: Path
    cert: Path
    binstall: Sequence[str]
    negative_control: bool


@dataclass(frozen=True)
class CaseTargets:
    """The package, version, target, and real manifest one case installs from."""

    package: str
    version: str
    target: str
    source_manifest: Path


def run_case(context: RunContext, server: LocalServer, selected: CaseTargets) -> None:
    """Run one binstall case against the running local server.

    Parameters
    ----------
    context
        The archives, scratch directory, certificate, and run options.
    server
        The running local server.
    selected
        The package, version, target, and manifest to install from.
    """
    table = rewrite_origin(read_binstall_table(selected.source_manifest), server.port)
    if context.negative_control:
        table = corrupt_bin_dir(table)
    case = InstallCase(
        package=selected.package,
        version=selected.version,
        target=selected.target,
        # Each version needs its own manifest and install root: binstall
        # refuses to overwrite an existing binary (os error 17), so two
        # versions sharing one root would collide.
        manifest=context.work
        / f"{selected.package}-{selected.target}-{selected.version}.Cargo.toml",
        root=context.work
        / f"root-{selected.package}-{selected.target}-{selected.version}",
        cert=context.cert,
    )
    synthesize_manifest(
        selected.source_manifest, selected.version, table, case.manifest
    )

    before = len(server.log.entries)
    completed = subprocess.run(  # noqa: S603 - a fixed argument vector.
        binstall_command(case, context.binstall),
        check=False,
        capture_output=True,
    )
    case_log = RequestLog(entries=server.log.entries[before:])

    if context.negative_control:
        _check_negative_control(case_log, completed)
    else:
        _check_positive_case(context, selected, case, case_log, completed)


def _check_negative_control(
    case_log: RequestLog, completed: subprocess.CompletedProcess[bytes]
) -> None:
    """Require a fetched archive and a non-zero exit from the negative control.

    Parameters
    ----------
    case_log
        The requests this case made.
    completed
        The finished ``cargo binstall`` process.

    Raises
    ------
    VerificationError
        If nothing was fetched or the install unexpectedly succeeded.
    """
    if not case_log.succeeded():
        raise VerificationError("the negative control fetched nothing")
    if completed.returncode == 0:
        raise VerificationError("the negative control installed successfully")


def _check_positive_case(
    context: RunContext,
    selected: CaseTargets,
    case: InstallCase,
    case_log: RequestLog,
    completed: subprocess.CompletedProcess[bytes],
) -> None:
    """Require a successful install whose bytes match the packaged member.

    Parameters
    ----------
    context
        The archives, scratch directory, certificate, and run options.
    selected
        The package, version, target, and manifest the case installed from.
    case
        The rendered install case, holding the install root.
    case_log
        The requests this case made.
    completed
        The finished ``cargo binstall`` process.

    Raises
    ------
    VerificationError
        If the install failed, a request path was unexpected, or the installed
        bytes differ from the packaged member.
    """
    package, version, target = selected.package, selected.version, selected.target
    if completed.returncode != 0:
        # binstall logs to standard output, so both streams go in the message.
        detail = (completed.stdout + completed.stderr).decode(errors="replace")
        raise VerificationError(
            f"binstall failed for {package}@{version} {target} "
            f"(exit {completed.returncode}): {detail}"
        )
    assert_requests(case_log, version, (target,))
    installed = installed_binary(case.root, package, target)
    reference = extract_member(
        context.dist / archive_name(package, target, version),
        member_name(package, target, version),
        context.work / f"reference-{package}-{target}.bin",
    )
    if file_digest(installed) != file_digest(reference):
        raise VerificationError(
            f"{package}@{version} {target}: installed bytes differ from "
            "the packaged member"
        )


@dataclass(frozen=True)
class VerifyRequest:
    """Everything one verification run needs beyond the archive directory."""

    manifests: dict[str, Path]
    versions: Sequence[str]
    targets: Sequence[str]
    binstall: Sequence[str]
    negative_control: bool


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
    versions = request.versions
    targets = request.targets
    binstall = request.binstall
    negative_control = request.negative_control
    for version in versions:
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
        If the manifest declares no usable version.
    """
    document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    version = document.get("package", {}).get("version")
    if isinstance(version, str):
        return version
    inherited = document.get("workspace", {}).get("package", {}).get("version")
    if isinstance(inherited, str):
        return inherited
    raise VerificationError(f"{manifest} declares no version")


def build_parser() -> argparse.ArgumentParser:
    """Return the command-line parser for the local binstall check."""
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
    versions = args.versions or [manifest_version(args.root_manifest)]
    targets = tuple(args.targets) if args.targets else TARGETS
    try:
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
