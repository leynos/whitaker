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
    target that has any archive has both packages' archives and both sidecars,
    and every sidecar verifies.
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
import tarfile
import tomllib
import typing as typ
import zipfile
from dataclasses import dataclass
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

#: The first release that carries ``whitaker-*`` archives (D-6).
FIRST_CLI_ARCHIVE_VERSION: typ.Final[str] = "0.4.0"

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
        ``True`` for a tar regular file or a zip entry that is not a directory.
    """
    if isinstance(member, tarfile.TarInfo):
        return member.isreg()
    return not member.is_dir()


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
    regular = [member for member in members if is_regular_file_member(member)]
    paths = [member_path(member) for member in regular]
    if paths != [expected_member]:
        raise ReleaseAssetError(
            f"{path.name} must hold exactly one regular file at "
            f"{expected_member!r}, found {paths!r}"
        )
    verify_sidecar(path)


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


def cli_archives_expected(version: str) -> bool:
    """Return whether ``version`` is at or above the first CLI-archive version.

    Parameters
    ----------
    version
        A release version, without a leading ``v``.

    Returns
    -------
    bool
        ``True`` for ``0.4.0`` and later, ``False`` below it.

    Raises
    ------
    ReleaseAssetError
        If ``version`` is not a parseable semantic version.

    Examples
    --------
    >>> cli_archives_expected("0.3.9")
    False
    >>> cli_archives_expected("0.4.0")
    True
    """
    return _semver_key(version) >= _semver_key(FIRST_CLI_ARCHIVE_VERSION)


@dataclass(frozen=True)
class SemVer:
    """A minimal semantic version, ordered by SemVer 2.0.0 precedence."""

    major: int
    minor: int
    patch: int
    pre_release: tuple[str, ...] = ()

    def precedence_key(
        self,
    ) -> tuple[int, int, int, bool, tuple[tuple[int, int, str], ...]]:
        """Return a tuple that compares by SemVer precedence.

        A version with a pre-release sorts before the same release, and its
        dotted identifiers compare numerically when both are numeric and
        lexically otherwise, with numeric identifiers ranking lower.
        """
        pre: list[tuple[int, int, str]] = []
        for identifier in self.pre_release:
            if identifier.isdigit():
                pre.append((0, int(identifier), ""))
            else:
                pre.append((1, 0, identifier))
        return (
            self.major,
            self.minor,
            self.patch,
            not self.pre_release,
            tuple(pre),
        )


def parse_semver(version: str) -> SemVer:
    """Parse ``version`` into a :class:`SemVer`, ignoring build metadata.

    Parameters
    ----------
    version
        A release version, without a leading ``v``.

    Returns
    -------
    SemVer
        The parsed version.

    Raises
    ------
    ReleaseAssetError
        If ``version`` is not ``MAJOR.MINOR.PATCH[-pre]`` arithmetically.
    """
    core_and_pre = version.split("+", 1)[0]
    core, _, pre = core_and_pre.partition("-")
    parts = core.split(".")
    if len(parts) != 3 or not all(part.isdigit() for part in parts):
        raise ReleaseAssetError(f"not a semantic version: {version!r}")
    pre_release = tuple(pre.split(".")) if pre else ()
    return SemVer(int(parts[0]), int(parts[1]), int(parts[2]), pre_release)


def _semver_key(
    version: str,
) -> tuple[int, int, int, bool, tuple[tuple[int, int, str], ...]]:
    """Return the precedence key of ``version``."""
    return parse_semver(version).precedence_key()


def _load_manifest(manifest: Path) -> dict[str, object]:
    """Return a manifest parsed as a table, reporting read errors."""
    try:
        return tomllib.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise ReleaseAssetError(f"cannot read {manifest}: {error}") from error


def _workspace_version_from(document: dict[str, object]) -> str | None:
    """Return the document's own ``[workspace.package].version``, if any."""
    workspace = document.get("workspace", {})
    package = workspace.get("package", {}) if isinstance(workspace, dict) else {}
    version = package.get("version") if isinstance(package, dict) else None
    return version if isinstance(version, str) else None


def _workspace_root(manifest: Path) -> Path | None:
    """Return the nearest ancestor manifest that declares the workspace version.

    A member manifest inherits ``version.workspace = true`` and carries no
    version itself, so the workspace root is where the release version lives.
    The root manifest may also be the member, which is why the search starts
    with the manifest's own directory.
    """
    directory = manifest.resolve().parent
    for ancestor in (directory, *directory.parents):
        candidate = ancestor / "Cargo.toml"
        if candidate.is_file() and _workspace_version_from(_load_manifest(candidate)):
            return candidate
    return None


def manifest_version(manifest: Path) -> str:
    """Return the workspace version a member manifest inherits.

    Parameters
    ----------
    manifest
        A workspace root or member ``Cargo.toml``. A member that sets
        ``package.version.workspace = true`` inherits the version from the
        nearest ancestor manifest that declares ``[workspace.package].version``.

    Returns
    -------
    str
        The ``[workspace.package].version`` the package resolves to.

    Raises
    ------
    ReleaseAssetError
        If a member does not inherit (a literal version defeats structural
        lockstep), no ancestor declares the workspace version, or a manifest is
        not valid TOML.
    """
    document = _load_manifest(manifest)
    _require_inherited_version(manifest, document)
    workspace_version = _workspace_version_from(document)
    if workspace_version is not None:
        return workspace_version
    return _resolve_ancestor_version(manifest)


def _require_inherited_version(manifest: Path, document: dict[str, object]) -> None:
    """Raise unless the package inherits its version from the workspace.

    Parameters
    ----------
    manifest
        The manifest being read, named in the diagnostic.
    document
        The parsed manifest.

    Raises
    ------
    ReleaseAssetError
        If the package sets a literal version, which defeats structural
        lockstep (D-3a).
    """
    package = document.get("package", {})
    inherited = package.get("version") if isinstance(package, dict) else None
    if isinstance(inherited, dict) and inherited.get("workspace") is True:
        return
    raise ReleaseAssetError(
        f"{manifest} must set package.version.workspace = true so the "
        "release version is structural (D-3a)"
    )


def _resolve_ancestor_version(manifest: Path) -> str:
    """Return the version declared by the nearest ancestor workspace manifest.

    Parameters
    ----------
    manifest
        A member manifest that declares no version of its own.

    Returns
    -------
    str
        The ``[workspace.package].version`` the member inherits.

    Raises
    ------
    ReleaseAssetError
        If no ancestor manifest declares the workspace version.
    """
    root = _workspace_root(manifest)
    if root is None:
        raise ReleaseAssetError(
            f"{manifest} inherits its version but no ancestor manifest declares "
            "[workspace.package].version"
        )
    resolved = _workspace_version_from(_load_manifest(root))
    if resolved is None:  # pragma: no cover - `_workspace_root` guarantees it.
        raise ReleaseAssetError(f"{root} declares no [workspace.package].version")
    return resolved


def _check_archive_command(args: argparse.Namespace) -> int:
    """Run ``check-archive`` and return its exit code."""
    check_archive(args.archive, args.member)
    print(f"release_assets: {args.archive.name} holds exactly {args.member!r}")
    return 0


def _check_complete_command(args: argparse.Namespace) -> int:
    """Run ``check-complete`` and return its exit code."""
    targets, archives, sidecars = check_complete(args.dist, args.version)
    print(
        f"release_assets: complete ({targets} target(s), {archives} archive(s), "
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
    """Return the command-line parser for the release-asset checks."""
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
