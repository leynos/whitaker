"""One-case execution for the local ``cargo binstall`` verification.

This module owns the per-invocation helpers: constructing the ``cargo
binstall`` argument vector, extracting the packaged member, and checking the
server log and installed bytes. Keeping these rules out of the CLI script
leaves both modules under the repository's file-length limit.
"""

from __future__ import annotations

import subprocess  # noqa: S404 - cargo binstall is the tool under test.
import tarfile
import typing as typ
import zipfile
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path

from verify_binstall_artefacts import (
    PACKAGES,
    WINDOWS_TARGET,
    VerificationError,
    archive_name,
    corrupt_bin_dir,
    member_name,
    read_binstall_table,
    rewrite_origin,
    synthesize_manifest,
)
from verify_binstall_server import LocalServer, RequestLog

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence

#: binstall's exit code when every strategy it may use is disabled and none
#: applies; the negative control requires exactly this outcome.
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


def _copy_in_chunks(source: typ.BinaryIO, target: typ.BinaryIO) -> None:
    """Copy an open archive member in bounded chunks."""
    while chunk := source.read(READ_BUFFER_SIZE):
        target.write(chunk)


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
        with zipfile.ZipFile(archive) as handle:
            try:
                source = handle.open(member)
            except KeyError as error:
                raise VerificationError(
                    f"{archive.name} has no member {member!r}"
                ) from error
            with source, destination.open("wb") as target:
                _copy_in_chunks(source, target)
        return destination
    with tarfile.open(archive, "r:gz") as handle:
        try:
            extracted = handle.extractfile(member)
        except KeyError as error:
            raise VerificationError(
                f"{archive.name} has no member {member!r}"
            ) from error
        if extracted is None:
            raise VerificationError(f"{archive.name} has no member {member!r}")
        with extracted, destination.open("wb") as target:
            _copy_in_chunks(extracted, target)
    return destination


def assert_requests(
    log: RequestLog,
    version: str,
    targets: Sequence[str],
    *,
    packages: Sequence[str] = PACKAGES,
) -> None:
    """Assert every request was for an expected archive and one succeeded.

    Parameters
    ----------
    log
        The server's request log.
    version
        The version served.
    targets
        The targets the check resolves.
    packages
        The packages whose archives may be requested; defaults to both release
        executables.

    Raises
    ------
    VerificationError
        If a request path is unexpected or none returned 200.
    """
    allowed = {
        f"/v{version}/{archive_name(package, target, version)}"
        for package in packages
        for target in targets
    }
    unexpected = sorted({path for path in log.paths() if path not in allowed})
    if unexpected:
        raise VerificationError(f"unexpected request paths: {unexpected}")
    if not log.succeeded():
        raise VerificationError("no request returned 200")


def assert_archive_request(
    log: RequestLog, package: str, version: str, target: str
) -> None:
    """Assert the selected archive, and no other, returned HTTP 200.

    Parameters
    ----------
    log
        The server's request log.
    package
        The package whose archive the case must fetch.
    version
        The version served.
    target
        The target whose archive the case must fetch.

    Raises
    ------
    VerificationError
        If a request path was unexpected or the selected archive was not
        served with HTTP 200.
    """
    expected = f"/v{version}/{archive_name(package, target, version)}"
    if (expected, 200) not in log.entries:
        raise VerificationError(
            f"selected archive {expected} was not served with HTTP 200; "
            f"saw {log.entries}"
        )
    assert_requests(log, version, (target,), packages=(package,))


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
        assert_negative_control(case_log, completed, selected)
    else:
        _check_positive_case(context, selected, case, case_log, completed)


def assert_negative_control(
    case_log: RequestLog,
    completed: subprocess.CompletedProcess[bytes],
    selected: CaseTargets,
) -> None:
    """Require the corrupt ``bin-dir`` to cause the negative control failure.

    Parameters
    ----------
    case_log
        The requests this case made.
    completed
        The finished ``cargo binstall`` process.
    selected
        The package, version, and target this case installed from.

    Raises
    ------
    VerificationError
        If the selected archive was not served with HTTP 200, the process did
        not fail with binstall's disabled-strategy exit code, or the failure
        output does not name the corrupted ``bin-dir``.
    """
    assert_archive_request(
        case_log, selected.package, selected.version, selected.target
    )
    if completed.returncode == 0:
        raise VerificationError("the negative control installed successfully")
    detail = (completed.stdout + completed.stderr).decode(errors="replace")
    if completed.returncode != DISABLED_STRATEGY_EXIT:
        raise VerificationError(
            "the negative control exited "
            f"{completed.returncode}, expected {DISABLED_STRATEGY_EXIT} "
            f"after a fetch with the corrupted bin-dir: {detail}"
        )
    suffix = ".exe" if selected.target == WINDOWS_TARGET else ""
    missing = f"absent-dir/{selected.package}{suffix}"
    if missing not in detail:
        raise VerificationError(
            "the negative control failed without naming the corrupted "
            f"bin-dir path {missing!r}: {detail}"
        )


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
    assert_archive_request(case_log, package, version, target)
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
