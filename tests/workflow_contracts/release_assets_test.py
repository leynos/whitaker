"""Contract tests for ``scripts/release_assets.py``.

The release workflow and the Makefile both ask this script whether a release
artefact set is complete, so a wrong answer either passes a half-built release
or blocks a good one. These tests drive the script's subcommands against a
scratch ``dist/`` with fake archives and sidecars, and pin its naming scheme and
version floor.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import hashlib
import importlib.util
import io
import sys
import tarfile
import types
import typing as typ
import zipfile
from pathlib import Path

import pytest
from hypothesis import given
from hypothesis import strategies as st

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPOSITORY_ROOT / "scripts/release_assets.py"


def _load_release_assets() -> types.ModuleType:
    """Load ``scripts/release_assets.py`` as a module without a package path."""
    spec = importlib.util.spec_from_file_location("release_assets", SCRIPT)
    assert spec is not None and spec.loader is not None, "cannot load release_assets"
    module = importlib.util.module_from_spec(spec)
    # A dataclass looks its own module up by name while decorating, so the
    # module must be registered before it executes.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


release_assets = _load_release_assets()
PACKAGES = release_assets.PACKAGES
TARGETS = release_assets.TARGETS
WINDOWS_TARGET = release_assets.WINDOWS_TARGET
ReleaseAssetError = release_assets.ReleaseAssetError
archive_name = release_assets.archive_name
check_archive = release_assets.check_archive
check_complete = release_assets.check_complete
cli_archives_expected = release_assets.cli_archives_expected
manifest_version = release_assets.manifest_version
member_name = release_assets.member_name
member_path = release_assets.member_path
parse_semver = release_assets.parse_semver

VERSION = "0.4.0"


def _write_sidecar(archive: Path) -> None:
    """Write the ``.sha256`` sidecar ``generate_checksums.py`` would write."""
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_name(f"{archive.name}.sha256").write_text(
        f"{digest}  {archive.name}\n", encoding="ascii"
    )


def _write_tgz(path: Path, member: str, payload: bytes = b"binary") -> None:
    """Write a one-member ``.tgz`` archive at ``path``."""
    with tarfile.open(path, "w:gz") as archive:
        info = tarfile.TarInfo(member)
        info.size = len(payload)
        archive.addfile(info, io.BytesIO(payload))
    _write_sidecar(path)


def _write_zip(path: Path, member: str, payload: bytes = b"binary") -> None:
    """Write a one-member ``.zip`` archive at ``path``."""
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr(member, payload)
    _write_sidecar(path)


def _write_archive(dist: Path, package: str, target: str, version: str) -> Path:
    """Write the archive and sidecar the naming scheme expects for one case."""
    path = dist / archive_name(package, target, version)
    member = member_name(package, target, version)
    if target == WINDOWS_TARGET:
        _write_zip(path, member)
    else:
        _write_tgz(path, member)
    return path


def _complete_dist(
    dist: Path, version: str = VERSION, *, targets: typ.Sequence[str] = TARGETS
) -> None:
    """Populate ``dist`` with a complete, self-consistent release set."""
    for target in targets:
        for package in PACKAGES:
            _write_archive(dist, package, target, version)


# ---------------------------------------------------------------------------
# Naming scheme
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("package", "target", "expected"),
    [
        pytest.param(
            "whitaker",
            "x86_64-unknown-linux-gnu",
            "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz",
            id="cli-linux",
        ),
        pytest.param(
            "whitaker-installer",
            "aarch64-apple-darwin",
            "whitaker-installer-aarch64-apple-darwin-v0.4.0.tgz",
            id="installer-macos",
        ),
        pytest.param(
            "whitaker",
            "x86_64-pc-windows-msvc",
            "whitaker-x86_64-pc-windows-msvc-v0.4.0.zip",
            id="cli-windows",
        ),
    ],
)
def test_archive_name_matches_the_packager(
    package: str, target: str, expected: str
) -> None:
    """The script's archive name is the packager's for the same inputs."""
    assert archive_name(package, target, VERSION) == expected


def test_member_name_appends_exe_only_on_windows() -> None:
    """The member path carries ``.exe`` for the Windows target only."""
    assert (
        member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        == "whitaker-x86_64-unknown-linux-gnu-v0.4.0/whitaker"
    )
    assert (
        member_name("whitaker", WINDOWS_TARGET, VERSION)
        == "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"
    )


# ---------------------------------------------------------------------------
# check-archive
# ---------------------------------------------------------------------------


def test_check_archive_accepts_a_single_expected_member(tmp_path: Path) -> None:
    """A one-member archive with a matching sidecar passes."""
    path = _write_archive(tmp_path, "whitaker", "x86_64-unknown-linux-gnu", VERSION)
    check_archive(path, member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION))


def test_member_path_reads_zip_entries() -> None:
    """Zip members expose their path through ``filename``, not ``name``."""
    info = zipfile.ZipInfo("./nested/whitaker.exe")
    assert member_path(info) == "nested/whitaker.exe"


def test_check_archive_accepts_a_windows_zip_member(tmp_path: Path) -> None:
    """A one-member Windows zip with a matching sidecar passes."""
    path = _write_archive(tmp_path, "whitaker", WINDOWS_TARGET, VERSION)
    check_archive(path, member_name("whitaker", WINDOWS_TARGET, VERSION))


def test_check_archive_rejects_a_wrong_member(tmp_path: Path) -> None:
    """An archive holding the installer's member is refused for the CLI."""
    path = _write_archive(
        tmp_path, "whitaker-installer", "x86_64-unknown-linux-gnu", VERSION
    )
    with pytest.raises(ReleaseAssetError, match="exactly one regular file"):
        check_archive(
            path, member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        )


def test_check_archive_rejects_two_members(tmp_path: Path) -> None:
    """An archive holding more than one member is refused."""
    path = tmp_path / "both.tgz"
    with tarfile.open(path, "w:gz") as archive:
        for name in ("a/whitaker", "b/whitaker"):
            info = tarfile.TarInfo(name)
            info.size = 0
            archive.addfile(info, io.BytesIO(b""))
    _write_sidecar(path)
    with pytest.raises(ReleaseAssetError, match="found"):
        check_archive(path, "a/whitaker")


def test_check_archive_rejects_a_mismatched_sidecar(tmp_path: Path) -> None:
    """A sidecar whose digest differs from the archive is refused."""
    path = _write_archive(tmp_path, "whitaker", "x86_64-unknown-linux-gnu", VERSION)
    path.write_bytes(path.read_bytes() + b"tampered")
    with pytest.raises(ReleaseAssetError, match="checksum mismatch"):
        check_archive(
            path, member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        )


def test_check_archive_rejects_a_missing_sidecar(tmp_path: Path) -> None:
    """An archive with no sidecar is refused."""
    path = tmp_path / archive_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
    _write_tgz(path, member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION))
    path.with_name(f"{path.name}.sha256").unlink()
    with pytest.raises(ReleaseAssetError, match="missing checksum sidecar"):
        check_archive(
            path, member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        )


# ---------------------------------------------------------------------------
# check-complete
# ---------------------------------------------------------------------------


def test_check_complete_accepts_a_complete_set(tmp_path: Path) -> None:
    """A full release set passes and reports its counts."""
    _complete_dist(tmp_path)
    targets, archives, sidecars = check_complete(tmp_path, VERSION)
    assert targets == len(TARGETS)
    assert archives == len(TARGETS) * len(PACKAGES)
    assert sidecars == archives


def test_check_complete_accepts_an_absent_target_but_not_a_half_built_one(
    tmp_path: Path,
) -> None:
    """A target with neither package is skipped; a half-built one fails."""
    _complete_dist(tmp_path, targets=("x86_64-unknown-linux-gnu",))
    targets, archives, _ = check_complete(tmp_path, VERSION)
    assert targets == 1
    assert archives == len(PACKAGES)

    _write_archive(tmp_path, "whitaker", "aarch64-apple-darwin", VERSION)
    with pytest.raises(ReleaseAssetError, match="half-built"):
        check_complete(tmp_path, VERSION)


def test_check_complete_rejects_a_missing_sidecar(tmp_path: Path) -> None:
    """A complete archive set with one sidecar missing is refused."""
    _complete_dist(tmp_path, targets=("x86_64-unknown-linux-gnu",))
    sidecar = (
        tmp_path
        / f"{archive_name('whitaker', 'x86_64-unknown-linux-gnu', VERSION)}.sha256"
    )
    sidecar.unlink()
    with pytest.raises(ReleaseAssetError, match="missing checksum sidecar"):
        check_complete(tmp_path, VERSION)


def test_check_complete_rejects_a_wrong_sidecar(tmp_path: Path) -> None:
    """A sidecar whose digest does not verify blocks the set."""
    _complete_dist(tmp_path, targets=("x86_64-unknown-linux-gnu",))
    archive = tmp_path / archive_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
    archive.write_bytes(archive.read_bytes() + b"tampered")
    with pytest.raises(ReleaseAssetError, match="checksum mismatch"):
        check_complete(tmp_path, VERSION)


def test_check_complete_rejects_an_empty_dist(tmp_path: Path) -> None:
    """A directory with no archives is refused."""
    with pytest.raises(ReleaseAssetError, match="no release archives"):
        check_complete(tmp_path, VERSION)


# ---------------------------------------------------------------------------
# cli-archives-expected (version floor)
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("version", "expected"),
    [
        pytest.param("0.3.0", False, id="below"),
        pytest.param("0.3.9", False, id="just-below"),
        pytest.param("0.4.0-rc.1", False, id="pre-release-below"),
        pytest.param("0.4.0", True, id="floor"),
        pytest.param("0.4.1", True, id="above"),
        pytest.param("1.0.0", True, id="major"),
    ],
)
def test_cli_archives_expected_honours_the_floor(version: str, expected: bool) -> None:
    """The floor follows SemVer precedence, not a string comparison."""
    assert cli_archives_expected(version) is expected


def _reference_precedence(left: str, right: str) -> int:
    """Return -1, 0, or 1 for ``left`` against ``right`` by SemVer precedence."""

    def key(version: str) -> tuple[int, int, int, bool, list[tuple[int, int, str]]]:
        """Return a precedence key for ``version`` per SemVer 2.0.0."""
        core, _, pre = version.split("+", 1)[0].partition("-")
        major, minor, patch = (int(part) for part in core.split("."))
        identifiers = (
            [
                (0, int(item), "") if item.isdigit() else (1, 0, item)
                for item in pre.split(".")
            ]
            if pre
            else []
        )
        return (major, minor, patch, not pre, identifiers)

    left_key, right_key = key(left), key(right)
    return (left_key > right_key) - (left_key < right_key)


_SEMVER = st.builds(
    lambda major, minor, patch, pre: f"{major}.{minor}.{patch}{pre}",
    st.integers(min_value=0, max_value=99999),
    st.integers(min_value=0, max_value=99999),
    st.integers(min_value=0, max_value=99999),
    st.one_of(
        st.just(""),
        st.from_regex(r"-[0-9A-Za-z.]+", fullmatch=True),
    ),
)


@given(left=_SEMVER, right=_SEMVER)
def test_parse_semver_agrees_with_a_reference_comparator(left: str, right: str) -> None:
    """The floor's comparison agrees with an independent precedence oracle."""
    floor = cli_archives_expected(right)
    reference = _reference_precedence(right, "0.4.0") >= 0
    assert floor is reference, f"{left=} {right=}"
    # And the key comparison is antisymmetric, so no version ranks both ways.
    left_key = parse_semver(left).precedence_key()
    right_key = parse_semver(right).precedence_key()
    forward = (left_key > right_key) - (left_key < right_key)
    backward = (right_key > left_key) - (right_key < left_key)
    assert forward == -backward


# ---------------------------------------------------------------------------
# manifest-version
# ---------------------------------------------------------------------------


def test_manifest_version_reads_an_inherited_version(tmp_path: Path) -> None:
    """A manifest whose package inherits the workspace version reports it."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "whitaker"\nversion.workspace = true\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    assert manifest_version(manifest) == "0.4.0"


def test_member_manifest_resolves_the_workspace_version(tmp_path: Path) -> None:
    """A member with no version of its own reads the workspace root's."""
    (tmp_path / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["installer"]\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    member = tmp_path / "installer" / "Cargo.toml"
    member.parent.mkdir()
    member.write_text(
        '[package]\nname = "whitaker-installer"\nversion.workspace = true\n',
        encoding="utf-8",
    )
    assert manifest_version(member) == "0.4.0"


def test_member_without_a_workspace_root_is_refused(tmp_path: Path) -> None:
    """A member whose tree declares no workspace version is refused."""
    member = tmp_path / "Cargo.toml"
    member.write_text(
        '[package]\nname = "whitaker"\nversion.workspace = true\n',
        encoding="utf-8",
    )
    with pytest.raises(ReleaseAssetError, match="no ancestor manifest"):
        manifest_version(member)


def test_manifest_version_rejects_a_literal_version(tmp_path: Path) -> None:
    """A literal package version is refused, because lockstep must be structural."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "whitaker"\nversion = "0.3.0"\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    with pytest.raises(ReleaseAssetError, match="version.workspace"):
        manifest_version(manifest)


# ---------------------------------------------------------------------------
# Command-line surface
# ---------------------------------------------------------------------------


def test_cli_prints_expected_false_below_the_floor(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The subcommand prints ``expected=false`` below the floor and exits 0."""
    assert release_assets.main(["cli-archives-expected", "0.3.0"]) == 0
    assert capsys.readouterr().out.strip() == "expected=false"


def test_cli_exits_one_with_a_named_reason(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A violated invariant exits 1 and names the reason on stderr."""
    assert (
        release_assets.main(["check-complete", str(tmp_path), "--version", VERSION])
        == 1
    )
    assert "no release archives" in capsys.readouterr().err


def test_cli_reports_a_complete_set(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The check-complete subcommand reports the counts on success."""
    _complete_dist(tmp_path, targets=("x86_64-unknown-linux-gnu",))
    assert (
        release_assets.main(["check-complete", str(tmp_path), "--version", VERSION])
        == 0
    )
    assert "complete" in capsys.readouterr().out


def test_script_is_a_uv_script_with_no_dependencies() -> None:
    """The release runs before any Python package is installed."""
    header = SCRIPT.read_text(encoding="utf-8").splitlines()[:6]
    assert header[0] == "#!/usr/bin/env -S uv run --script"
    assert any("dependencies = []" in line for line in header)
