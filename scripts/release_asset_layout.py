"""Release-artefact layout, checksum, and archive checks.

The release workflow and the Makefile share one definition of the archive
names, the single regular-file member each archive must hold, and the
completeness rules for a release set. This module owns those rules and uses
only the standard library so the release can run before any Python package is
installed.
"""

from __future__ import annotations

import stat
import tarfile
import typing as typ
import zipfile
from hashlib import sha256
from pathlib import Path

#: The two release executables, whose package names lead their archive names.
PACKAGES: typ.Final[tuple[str, ...]] = ("whitaker", "whitaker-installer")

#: The targets the release builds, matching the README's supported set.
TARGETS: typ.Final[tuple[str, ...]] = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)

#: The one target whose archives use the ``zip`` format.
WINDOWS_TARGET: typ.Final[str] = "x86_64-pc-windows-msvc"

#: The buffer size used to hash an archive without loading it into memory.
READ_BUFFER_SIZE: typ.Final[int] = 64 * 1024


class ReleaseAssetError(Exception):
    """A release-artefact invariant was violated."""


def archive_extension(target: str) -> str:
    """Return the archive extension a target uses.

    Parameters
    ----------
    target
        A target triple from :data:`TARGETS`.

    Returns
    -------
    str
        ``"zip"`` for the Windows target and ``"tgz"`` for every other target.

    Examples
    --------
    >>> archive_extension("x86_64-pc-windows-msvc")
    'zip'
    >>> archive_extension("aarch64-apple-darwin")
    'tgz'
    """
    return "zip" if target == WINDOWS_TARGET else "tgz"


def archive_name(package: str, target: str, version: str) -> str:
    """Return the release archive filename for one package, target, and version.

    Parameters
    ----------
    package
        A package name from :data:`PACKAGES`.
    target
        A target triple from :data:`TARGETS`.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    str
        ``<package>-<target>-v<version>.<ext>``, matching the Rust packager.

    Examples
    --------
    >>> archive_name("whitaker", "x86_64-unknown-linux-gnu", "0.4.0")
    'whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz'
    """
    return f"{package}-{target}-v{version}.{archive_extension(target)}"


def member_name(package: str, target: str, version: str) -> str:
    """Return the single archive member path for one package and target.

    Parameters
    ----------
    package
        A package name from :data:`PACKAGES`.
    target
        A target triple from :data:`TARGETS`.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    str
        ``<package>-<target>-v<version>/<package>[.exe]``.

    Examples
    --------
    >>> member_name("whitaker", "x86_64-pc-windows-msvc", "0.4.0")
    'whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe'
    """
    suffix = ".exe" if target == WINDOWS_TARGET else ""
    return f"{package}-{target}-v{version}/{package}{suffix}"


def compute_sha256(path: Path) -> str:
    """Return the hexadecimal SHA-256 digest of a file.

    Parameters
    ----------
    path
        The file to hash.

    Returns
    -------
    str
        The lowercase hexadecimal digest.
    """
    hasher = sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(READ_BUFFER_SIZE):
            hasher.update(chunk)
    return hasher.hexdigest()


def sidecar_digest(path: Path) -> str:
    """Return the digest recorded in an archive's ``.sha256`` sidecar.

    Parameters
    ----------
    path
        The archive whose sidecar (``<name>.sha256``) is read.

    Returns
    -------
    str
        The digest field of the sidecar, which ``sha256sum`` writes first.
    """
    sidecar = path.with_name(f"{path.name}.sha256")
    if not sidecar.is_file():
        raise ReleaseAssetError(f"missing checksum sidecar: {sidecar.name}")
    first_line = sidecar.read_text(encoding="ascii").splitlines()
    if not first_line:
        raise ReleaseAssetError(f"empty checksum sidecar: {sidecar.name}")
    return first_line[0].split()[0]


def verify_sidecar(path: Path) -> None:
    """Assert an archive's sidecar exists and matches the archive's digest.

    Parameters
    ----------
    path
        The archive to verify.

    Raises
    ------
    ReleaseAssetError
        If the sidecar is missing or its digest differs.
    """
    recorded = sidecar_digest(path)
    actual = compute_sha256(path)
    if recorded != actual:
        raise ReleaseAssetError(
            f"checksum mismatch for {path.name}: recorded {recorded}, actual {actual}"
        )


def archive_members(path: Path) -> list[tarfile.TarInfo | zipfile.ZipInfo]:
    """Return the members of a ``.tgz`` or ``.zip`` archive.

    Parameters
    ----------
    path
        The archive to read.

    Returns
    -------
    list
        The archive members, in archive order.
    """
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            return archive.infolist()
    with tarfile.open(path, "r:gz") as archive:
        return archive.getmembers()


def is_regular_file_member(member: tarfile.TarInfo | zipfile.ZipInfo) -> bool:
    """Return whether an archive member is a regular file.

    Parameters
    ----------
    member
        A member returned by :func:`archive_members`.

    Returns
    -------
    bool
        ``True`` for a tar regular file or a zip entry carrying a regular-file
        mode (or no Unix mode bits), and ``False`` for directories (including
        the DOS directory attribute), symlinks, sparse entries, and other
        special entries.
    """
    if isinstance(member, tarfile.TarInfo):
        # Python counts GNU sparse entries as regular; binstall skips them.
        return member.isreg() and member.type != tarfile.GNUTYPE_SPARSE
    if member.is_dir() or (member.external_attr & 0x10):
        return False
    if member.create_system != 3:  # Unix; other systems carry no Unix mode.
        return True
    file_type = stat.S_IFMT(member.external_attr >> 16)
    return file_type in (0, stat.S_IFREG)


def member_path(member: tarfile.TarInfo | zipfile.ZipInfo) -> str:
    """Return an archive member's stored path.

    Parameters
    ----------
    member
        A member returned by :func:`archive_members`.

    Returns
    -------
    str
        The member's path, without a leading ``./``.
    """
    if isinstance(member, zipfile.ZipInfo):
        name = member.filename
    else:
        name = member.name
    return name[2:] if name.startswith("./") else name


def check_archive(path: Path, expected_member: str) -> None:
    """Assert an archive holds exactly one regular file at ``expected_member``.

    Parameters
    ----------
    path
        The archive to inspect.
    expected_member
        The single member path the archive must hold.

    Raises
    ------
    ReleaseAssetError
        If the archive does not hold exactly one regular file at the expected
        path, or if its sidecar is missing or does not match.
    """
    if not path.is_file():
        raise ReleaseAssetError(f"missing archive: {path}")
    members = archive_members(path)
    paths = [member_path(member) for member in members]
    _require_single_file(path, members, paths, expected_member)
    verify_sidecar(path)


def _require_single_file(
    path: Path,
    members: list[tarfile.TarInfo | zipfile.ZipInfo],
    paths: list[str],
    expected_member: str,
) -> None:
    """Raise unless ``members`` is one regular file at ``expected_member``."""
    sole_member_is_expected = (
        len(members) == 1
        and paths == [expected_member]
        and is_regular_file_member(members[0])
    )
    if not sole_member_is_expected:
        raise ReleaseAssetError(
            f"{path.name} must hold exactly one regular file at "
            f"{expected_member!r}, found {paths!r}"
        )


def check_complete(dist: Path, version: str) -> tuple[int, int, int]:
    """Assert the release set under ``dist`` is complete for ``version``.

    A target with no archive of either package is skipped: a partial release
    may have lost a whole leg, which the workflow reports separately. A target
    with one package's archive must have both packages' archives and both
    sidecars, so a half-built target fails here.

    Parameters
    ----------
    dist
        The directory holding the release artefacts.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    tuple[int, int, int]
        ``(targets_present, archives_verified, sidecars_verified)``.

    Raises
    ------
    ReleaseAssetError
        If a target is half-built, a sidecar is missing or wrong, or the
        directory holds no archives at all.
    """
    if not dist.is_dir():
        raise ReleaseAssetError(f"not a directory: {dist}")
    targets_present = 0
    archives_verified = 0
    for target in TARGETS:
        verified = _verified_for_target(dist, target, version)
        if verified is None:
            continue
        targets_present += 1
        archives_verified += verified
    if archives_verified == 0:
        raise ReleaseAssetError(f"no release archives for {version} under {dist}")
    return targets_present, archives_verified, archives_verified


def _verified_for_target(dist: Path, target: str, version: str) -> int | None:
    """Verify one target's archives, returning how many were present.

    Parameters
    ----------
    dist
        The directory holding the release artefacts.
    target
        A target triple from :data:`TARGETS`.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    int | None
        The number of archives verified, or ``None`` when the target has no
        archive of either package.

    Raises
    ------
    ReleaseAssetError
        If the target is half-built or a sidecar is missing or wrong.
    """
    names = [archive_name(package, target, version) for package in PACKAGES]
    present = [dist / name for name in names if (dist / name).is_file()]
    if not present:
        return None
    if len(present) != len(names):
        missing = sorted(set(names) - {path.name for path in present})
        raise ReleaseAssetError(
            f"target {target} is half-built for {version}; missing {missing}"
        )
    for path in present:
        verify_sidecar(path)
    return len(present)
