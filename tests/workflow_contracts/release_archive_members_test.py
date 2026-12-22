"""Contract tests for strict release-archive member validation.

``check_archive`` must accept exactly one regular file at the expected path.
These tests construct tar and ZIP archives carrying directories, symlinks,
GNU sparse entries, and non-regular ZIP modes, and assert that each is refused
while the matching archive is otherwise valid.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import hashlib
import importlib
import io
import stat
import sys
import tarfile
import types
import zipfile
from pathlib import Path

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = REPOSITORY_ROOT / "scripts"

# The script imports its sibling modules by name. Direct execution puts the
# script's directory on sys.path; a test import must add it too.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

release_assets: types.ModuleType = importlib.import_module("release_assets")
ReleaseAssetError = release_assets.ReleaseAssetError
check_archive = release_assets.check_archive
member_name = release_assets.member_name

VERSION = "0.4.0"
TARGET = "x86_64-unknown-linux-gnu"
WINDOWS_TARGET = release_assets.WINDOWS_TARGET
REJECTED = "exactly one regular file"


def _write_sidecar(archive: Path) -> None:
    """Write the ``.sha256`` sidecar matching ``archive``."""
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_name(f"{archive.name}.sha256").write_text(
        f"{digest}  {archive.name}\n", encoding="ascii"
    )


def _member_name(target: str = TARGET) -> str:
    """Return the expected member path for the CLI on ``target``."""
    return member_name("whitaker", target, VERSION)


def _assert_rejected(path: Path, member: str) -> None:
    """Assert ``check_archive`` refuses ``path`` for ``member``."""
    with pytest.raises(ReleaseAssetError, match=REJECTED):
        check_archive(path, member)


def _write_tar_entries(
    path: Path, entries: list[tuple[tarfile.TarInfo, bytes]]
) -> None:
    """Write a ``.tgz`` containing ``entries`` and its sidecar."""
    with tarfile.open(path, "w:gz") as archive:
        for info, payload in entries:
            info.size = len(payload)
            archive.addfile(info, io.BytesIO(payload))
    _write_sidecar(path)


def _write_zip_entries(path: Path, entries: list[zipfile.ZipInfo]) -> None:
    """Write a ``.zip`` containing metadata-only ``entries`` and its sidecar."""
    with zipfile.ZipFile(path, "w") as archive:
        for entry in entries:
            archive.writestr(entry, b"" if entry.is_dir() else b"binary")
    _write_sidecar(path)


def _tar_info(name: str, entry_type: bytes) -> tarfile.TarInfo:
    """Return a tar entry of ``entry_type`` at ``name``."""
    info = tarfile.TarInfo(name)
    info.type = entry_type
    return info


def _zip_info(name: str, *, system: int, attributes: int) -> zipfile.ZipInfo:
    """Return a ZIP entry with explicit ``system`` and ``attributes``."""
    info = zipfile.ZipInfo(name)
    info.create_system = system
    info.external_attr = attributes
    return info


@pytest.mark.parametrize("entry_type", [tarfile.DIRTYPE, tarfile.SYMTYPE])
def test_check_archive_rejects_an_extra_non_file_tar_member(
    tmp_path: Path, entry_type: bytes
) -> None:
    """A non-file tar member beside the expected file is refused."""
    path = tmp_path / "extra.tgz"
    member = _member_name()
    extra = _tar_info("extra", entry_type)
    if entry_type == tarfile.SYMTYPE:
        extra.linkname = member
    _write_tar_entries(path, [(tarfile.TarInfo(member), b"binary"), (extra, b"")])
    _assert_rejected(path, member)


@pytest.mark.parametrize(
    ("entry_type", "payload"),
    [(tarfile.DIRTYPE, b""), (tarfile.GNUTYPE_SPARSE, b"binary")],
    ids=["directory-at-member", "gnu-sparse-member"],
)
def test_check_archive_rejects_a_non_regular_tar_member(
    tmp_path: Path, entry_type: bytes, payload: bytes
) -> None:
    """A lone directory or sparse entry at the expected path is refused."""
    path = tmp_path / "non-regular.tgz"
    member = _member_name()
    _write_tar_entries(path, [(_tar_info(member, entry_type), payload)])
    _assert_rejected(path, member)


def test_check_archive_rejects_a_zip_symlink(tmp_path: Path) -> None:
    """A ZIP entry carrying a Unix symlink mode is not a regular file."""
    path = tmp_path / "link.zip"
    member = _member_name(WINDOWS_TARGET)
    link = _zip_info("extra-link", system=3, attributes=(stat.S_IFLNK | 0o777) << 16)
    _write_zip_entries(path, [zipfile.ZipInfo(member), link])
    _assert_rejected(path, member)


@pytest.mark.parametrize(
    ("system", "attributes"),
    [
        (3, (stat.S_IFDIR | 0o755) << 16),
        (0, 0x10),
        (3, (stat.S_IFLNK | 0o777) << 16),
    ],
    ids=[
        "unix-directory-mode",
        "dos-directory-attribute",
        "unix-symlink-mode",
    ],
)
def test_check_archive_rejects_a_non_regular_zip_member(
    tmp_path: Path, system: int, attributes: int
) -> None:
    """A ZIP member that is not a regular file mode is refused."""
    path = tmp_path / "non-regular.zip"
    member = _member_name(WINDOWS_TARGET)
    _write_zip_entries(path, [_zip_info(member, system=system, attributes=attributes)])
    _assert_rejected(path, member)
