"""Release-artefact layout and binstall-table helpers for the local check.

The local binstall check serves the archives the real packager produced and
synthesizes manifests from the real binstall tables with only the origin
rewritten. This module owns the naming scheme, the manifest rewriting, and the
synthesized-manifest writer so the CLI script stays focused on orchestration.
"""

from __future__ import annotations

import shutil
import tomllib
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence


#: The two release executables, in release order.
PACKAGES: typ.Final[tuple[str, ...]] = ("whitaker-installer", "whitaker")

#: The targets the check resolves, matching the release matrix.
TARGETS: typ.Final[tuple[str, ...]] = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)

#: The one target whose member carries ``.exe`` and whose archive is a ``.zip``.
WINDOWS_TARGET: typ.Final[str] = "x86_64-pc-windows-msvc"

#: The release origin the real manifests name, and the local origin shape that
#: replaces it in the synthesized manifests.
REAL_ORIGIN: typ.Final[str] = "https://github.com/leynos/whitaker/releases/download/"
LOCAL_ORIGIN_TEMPLATE: typ.Final[str] = "https://127.0.0.1:{port}/"

#: The stanza every synthesized manifest carries in place of the real one's.
SYNTHETIC_DESCRIPTION: typ.Final[str] = "synthesized for the local binstall check"


class VerificationError(Exception):
    """A local binstall check could not establish what it set out to."""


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
    """
    return "zip" if target == WINDOWS_TARGET else "tgz"


def archive_name(package: str, target: str, version: str) -> str:
    """Return the archive filename for one package, target, and version.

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
        The archive filename the packager writes.

    Examples
    --------
    >>> archive_name("whitaker", "x86_64-unknown-linux-gnu", "0.4.0")
    'whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz'
    """
    return f"{package}-{target}-v{version}.{archive_extension(target)}"


def member_name(package: str, target: str, version: str) -> str:
    """Return the single archive member the packager writes.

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
        The member path inside the archive.

    Examples
    --------
    >>> member_name("whitaker", "x86_64-pc-windows-msvc", "0.4.0")
    'whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe'
    """
    suffix = ".exe" if target == WINDOWS_TARGET else ""
    return f"{package}-{target}-v{version}/{package}{suffix}"


def required_files(version: str, targets: Sequence[str]) -> dict[str, list[str]]:
    """Return the archive and sidecar names the check needs for ``version``.

    Parameters
    ----------
    version
        The release version, without a leading ``v``.
    targets
        The targets the check resolves.

    Returns
    -------
    dict[str, list[str]]
        Each package mapped to its archive and sidecar names.
    """
    required: dict[str, list[str]] = {}
    for package in PACKAGES:
        names: list[str] = []
        for target in targets:
            archive = archive_name(package, target, version)
            names.extend([archive, f"{archive}.sha256"])
        required[package] = names
    return required


def verify_dist(dist: Path, version: str, targets: Sequence[str]) -> None:
    """Assert ``dist`` holds exactly the archives and sidecars the check needs.

    Parameters
    ----------
    dist
        The directory holding the release artefacts.
    version
        The version those artefacts were built for.
    targets
        The targets the check resolves.

    Raises
    ------
    VerificationError
        If any expected file is absent.
    """
    missing = sorted(
        name
        for names in required_files(version, targets).values()
        for name in names
        if not (dist / name).is_file()
    )
    if missing:
        raise VerificationError(f"{dist} is missing {missing} for version {version}")


def read_binstall_table(manifest: Path) -> dict[str, typ.Any]:
    """Return the ``[package.metadata.binstall]`` table of a manifest.

    Parameters
    ----------
    manifest
        A ``Cargo.toml`` carrying binstall metadata.

    Returns
    -------
    dict[str, Any]
        The binstall table, verbatim.

    Raises
    ------
    VerificationError
        If the manifest carries no binstall table.
    """
    document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    match document:
        case {"package": {"metadata": {"binstall": dict() as table}}}:
            return table
        case _:
            raise VerificationError(
                f"{manifest} has no [package.metadata.binstall] table"
            )


def rewrite_origin(table: dict[str, typ.Any], port: int) -> dict[str, typ.Any]:
    """Return ``table`` with the GitHub origin replaced by the local server.

    Only the origin changes: the path shape, the placeholders, and the
    per-target overrides stay verbatim, so binstall renders exactly the names
    the real table produces.

    Parameters
    ----------
    table
        A binstall table read from a real manifest.
    port
        The local HTTPS server's port.

    Returns
    -------
    dict[str, Any]
        A copy whose ``pkg-url`` values point at ``127.0.0.1``.

    Raises
    ------
    VerificationError
        If a ``pkg-url`` does not start with the real origin.
    """
    local = LOCAL_ORIGIN_TEMPLATE.format(port=port)

    def rewrite(value: str) -> str:
        """Replace the GitHub origin in one URL with the local origin."""
        if not value.startswith(REAL_ORIGIN):
            raise VerificationError(f"{value!r} does not start with {REAL_ORIGIN!r}")
        return local + value[len(REAL_ORIGIN) :]

    rewritten = dict(table)
    if "pkg-url" in rewritten:
        rewritten["pkg-url"] = rewrite(rewritten["pkg-url"])
    overrides = {
        key: {**override, "pkg-url": rewrite(override["pkg-url"])}
        if "pkg-url" in override
        else override
        for key, override in (rewritten.get("overrides") or {}).items()
    }
    if overrides:
        rewritten["overrides"] = overrides
    return rewritten


def corrupt_bin_dir(table: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return ``table`` with a ``bin-dir`` that names a missing path.

    Parameters
    ----------
    table
        A binstall table, already origin-rewritten.

    Returns
    -------
    dict[str, Any]
        A copy whose ``bin-dir`` points under a directory the archive lacks.
    """
    return {**table, "bin-dir": "absent-dir/{bin}{binary-ext}"}


def synthesize_manifest(
    source: Path, version: str, table: dict[str, typ.Any], destination: Path
) -> None:
    """Write a manifest carrying ``source``'s identity and ``table``.

    The real ``[package]`` name and ``autobins``, every ``[[bin]]`` entry
    (with its ``required-features``), and ``[features]`` are copied, so
    binstall resolves the same binaries it would for the published crate. Only
    the binstall table's origin differs.

    Parameters
    ----------
    source
        The real manifest, whose identity is copied.
    version
        The release version to embed; a member manifest inherits it from the
        workspace, so it is supplied rather than derived.
    table
        The origin-rewritten binstall table to embed.
    destination
        Where to write the synthesized manifest.
    """
    document = tomllib.loads(source.read_text(encoding="utf-8"))
    package = document["package"]
    lines = [
        "[package]",
        f'name = "{package["name"]}"',
        f'version = "{version}"',
        'edition = "2024"',
        f'description = "{SYNTHETIC_DESCRIPTION}"',
    ]
    if package.get("autobins") is False:
        lines.append("autobins = false")
    for binary in document.get("bin", []):
        lines.extend(
            ["", "[[bin]]", f'name = "{binary["name"]}"', f'path = "{binary["path"]}"']
        )
        if "required-features" in binary:
            lines.append(
                f"required-features = {_toml_list(binary['required-features'])}"
            )
    if features := document.get("features"):
        lines.extend(["", "[features]"])
        lines.extend(
            f"{name} = {_toml_list(members)}" for name, members in features.items()
        )
    lines.extend(["", "[package.metadata.binstall]"])
    lines.extend(_render_table(table, prefix="package.metadata.binstall."))
    destination.write_text("\n".join(lines) + "\n", encoding="utf-8")


def _toml_list(values: Sequence[str]) -> str:
    """Render a list of strings as a TOML inline array."""
    return "[" + ", ".join(f'"{value}"' for value in values) + "]"


def _render_table(table: dict[str, typ.Any], prefix: str = "") -> list[str]:
    """Render a binstall table as TOML lines, recursing into overrides."""
    lines: list[str] = []
    for key, value in table.items():
        match value:
            case dict() as nested:
                lines.append(f"[{prefix}{key}]")
                lines.extend(_render_table(nested, prefix=f"{prefix}{key}."))
            case _:
                lines.append(f'{key} = "{value}"')
    return lines


def publish_dist(
    source: Path, version: str, targets: Sequence[str], served: Path
) -> None:
    """Copy one version's archives into a ``v<version>/`` folder to serve.

    Parameters
    ----------
    source
        The directory the packager wrote.
    version
        The version to serve.
    targets
        The targets whose archives to copy; only these are served.
    served
        The server's root directory.
    """
    target_dir = served / f"v{version}"
    target_dir.mkdir(parents=True, exist_ok=True)
    for names in required_files(version, targets).values():
        for name in names:
            shutil.copy2(source / name, target_dir / name)
