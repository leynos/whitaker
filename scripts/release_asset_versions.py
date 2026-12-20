"""Semantic-version floor and manifest-version helpers for release assets.

The release-asset checks need SemVer precedence for the first CLI-archive
version and a structural read of each package's inherited version. Keeping
these helpers beside the archive layout keeps the ``release_assets`` CLI small
and its rules importable by tests and other release scripts.
"""

from __future__ import annotations

import tomllib
import typing as typ
from dataclasses import dataclass
from pathlib import Path

from release_asset_layout import ReleaseAssetError

#: The first release that carries ``whitaker-*`` archives (D-6).
FIRST_CLI_ARCHIVE_VERSION: typ.Final[str] = "0.4.0"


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

        Returns
        -------
        tuple[int, int, int, bool, tuple[tuple[int, int, str], ...]]
            A sortable key ordered by major, minor, patch, release status, and
            pre-release identifiers.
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

    Build metadata is validated against SemVer 2.0.0 and then excluded from
    precedence comparison.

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
        If ``version`` is not a valid ``MAJOR.MINOR.PATCH[-pre][+build]``
        semantic version.
    """
    core_and_pre, has_build, build = version.partition("+")
    if has_build:
        _validate_build_metadata(version, build)
    core, separator, pre = core_and_pre.partition("-")
    parts = core.split(".")
    if len(parts) != 3 or not all(_is_valid_core_number(part) for part in parts):
        raise ReleaseAssetError(f"not a semantic version: {version!r}")
    pre_release = _pre_release_identifiers(version, pre) if separator else ()
    return SemVer(int(parts[0]), int(parts[1]), int(parts[2]), pre_release)


def _is_valid_core_number(part: str) -> bool:
    """Return whether ``part`` is an ASCII SemVer core number."""
    if not _is_ascii_digits(part):
        return False
    return part == "0" or not part.startswith("0")


def _is_ascii_digits(text: str) -> bool:
    """Return whether ``text`` is nonempty and all ASCII decimal digits."""
    if not text:
        return False
    return all(_is_ascii_digit(ch) for ch in text)


def _is_ascii_digit(ch: str) -> bool:
    """Return whether ``ch`` is an ASCII decimal digit."""
    return "0" <= ch <= "9"


def _validate_build_metadata(version: str, build: str) -> None:
    """Validate SemVer build metadata or refuse the version."""
    identifiers = build.split(".")
    if any(not _has_only_identifier_characters(item) for item in identifiers):
        raise ReleaseAssetError(f"not a semantic version: {version!r}")


def _pre_release_identifiers(version: str, pre: str) -> tuple[str, ...]:
    """Return validated SemVer pre-release identifiers or refuse the version."""
    if not pre:
        raise ReleaseAssetError(f"not a semantic version: {version!r}")
    identifiers = tuple(pre.split("."))
    if any(not _is_valid_pre_release_identifier(item) for item in identifiers):
        raise ReleaseAssetError(f"not a semantic version: {version!r}")
    return identifiers


def _is_valid_pre_release_identifier(identifier: str) -> bool:
    """Return whether ``identifier`` is a valid SemVer pre-release identifier."""
    if not _has_only_identifier_characters(identifier):
        return False
    return not _has_numeric_leading_zero(identifier)


def _has_only_identifier_characters(identifier: str) -> bool:
    """Return whether ``identifier`` is nonempty and uses allowed characters."""
    if not identifier:
        return False
    return all(_is_identifier_character(ch) for ch in identifier)


def _is_identifier_character(ch: str) -> bool:
    """Return whether ``ch`` is an ASCII alphanumeric or hyphen."""
    return ch.isascii() and (ch.isalnum() or ch == "-")


def _has_numeric_leading_zero(identifier: str) -> bool:
    """Return whether a numeric identifier starts with a forbidden zero."""
    if not _is_ascii_digits(identifier):
        return False
    return identifier != "0" and identifier.startswith("0")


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
    match document.get("workspace"):
        case {"package": {"version": str() as version}}:
            return version
        case _:
            return None


def _workspace_root(manifest: Path) -> Path | None:
    """Return the nearest ancestor manifest that declares the workspace version."""
    # A member manifest inherits version.workspace = true and carries no
    # version itself, so the workspace root is where the release version
    # lives. The root manifest may also be the member, which is why the
    # search starts with the manifest's own directory.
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
    """Raise unless the package inherits its version from the workspace."""
    # A literal package version defeats structural lockstep (D-3a).
    match document.get("package"):
        case {"version": {"workspace": True}}:
            return
        case _:
            raise ReleaseAssetError(
                f"{manifest} must set package.version.workspace = true so the "
                "release version is structural (D-3a)"
            )


def _resolve_ancestor_version(manifest: Path) -> str:
    """Return the version declared by the nearest ancestor workspace manifest."""
    # The member manifest declares no version of its own, so the nearest
    # ancestor with [workspace.package].version supplies it.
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
