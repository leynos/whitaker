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

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = REPOSITORY_ROOT / "scripts"
SCRIPT = SCRIPTS / "release_assets.py"

# The script imports its sibling modules by name. Direct execution puts the
# script's directory on sys.path; an importlib load in this test must add it.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))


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
member_name = release_assets.member_name
member_path = release_assets.member_path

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
    assert archive_name(package, target, VERSION) == expected, (
        f"archive_name({package!r}, {target!r}) must match the packager"
    )


def test_member_name_appends_exe_only_on_windows() -> None:
    """The member path carries ``.exe`` for the Windows target only."""
    assert (
        member_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        == "whitaker-x86_64-unknown-linux-gnu-v0.4.0/whitaker"
    ), "non-Windows members must not carry an executable suffix"
    assert (
        member_name("whitaker", WINDOWS_TARGET, VERSION)
        == "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"
    ), "Windows members must carry the .exe suffix"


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
    assert member_path(info) == "nested/whitaker.exe", (
        "zip member paths must drop the leading ./ normalization"
    )


@pytest.mark.parametrize(
    "raw",
    [
        pytest.param("nested/./whitaker.exe", id="inner-dot"),
        pytest.param("nested//whitaker.exe", id="double-slash"),
        pytest.param("././nested/whitaker.exe", id="repeated-leading-dot"),
        pytest.param("nested/whitaker.exe/", id="trailing-slash"),
    ],
)
def test_member_path_does_not_normalize_crafted_aliases(raw: str) -> None:
    """Non-canonical archive paths must not alias the expected member."""
    info = zipfile.ZipInfo(raw)
    assert member_path(info) == raw, (
        "only a single leading ./ may be stripped from an archive member path"
    )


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
    assert targets == len(TARGETS), "every supported target must be checked"
    assert archives == len(TARGETS) * len(PACKAGES), (
        "every target must contribute both packages' archives"
    )
    assert sidecars == archives, "every archive must have a sidecar"


def test_check_complete_requires_every_supported_target(tmp_path: Path) -> None:
    """A publication set missing a supported target fails the gate."""
    _complete_dist(tmp_path, targets=TARGETS[:-1])
    with pytest.raises(ReleaseAssetError, match="missing or half-built"):
        check_complete(tmp_path, VERSION)


def test_check_complete_host_only_mode_requires_just_the_host_target(
    tmp_path: Path,
) -> None:
    """The dry run's host-only mode checks its host target alone."""
    host = "x86_64-unknown-linux-gnu"
    _complete_dist(tmp_path, targets=(host,))
    targets, archives, _ = check_complete(tmp_path, VERSION, targets=(host,))
    assert targets == 1, "host-only mode must check one target"
    assert archives == len(PACKAGES), (
        "host-only mode must check both packages' archives"
    )


def test_check_complete_rejects_a_half_built_target(tmp_path: Path) -> None:
    """A target carrying one package's archive but not the other fails."""
    _complete_dist(tmp_path)
    archive = tmp_path / archive_name("whitaker", "aarch64-apple-darwin", VERSION)
    archive.unlink()
    archive.with_name(f"{archive.name}.sha256").unlink()
    with pytest.raises(ReleaseAssetError, match="half-built"):
        check_complete(tmp_path, VERSION)


def test_check_complete_rejects_build_metadata_versions(tmp_path: Path) -> None:
    """A version carrying SemVer build metadata cannot be installed by binstall."""
    with pytest.raises(ReleaseAssetError, match="build metadata"):
        check_complete(tmp_path, f"{VERSION}+b.5")


def test_check_complete_rejects_a_missing_sidecar(tmp_path: Path) -> None:
    """A complete archive set with one sidecar missing is refused."""
    host = "x86_64-unknown-linux-gnu"
    _complete_dist(tmp_path, targets=(host,))
    sidecar = tmp_path / f"{archive_name('whitaker', host, VERSION)}.sha256"
    sidecar.unlink()
    with pytest.raises(ReleaseAssetError, match="missing checksum sidecar"):
        check_complete(tmp_path, VERSION, targets=(host,))


def test_check_complete_rejects_a_wrong_sidecar(tmp_path: Path) -> None:
    """A sidecar whose digest does not verify blocks the set."""
    host = "x86_64-unknown-linux-gnu"
    _complete_dist(tmp_path, targets=(host,))
    archive = tmp_path / archive_name("whitaker", host, VERSION)
    archive.write_bytes(archive.read_bytes() + b"tampered")
    with pytest.raises(ReleaseAssetError, match="checksum mismatch"):
        check_complete(tmp_path, VERSION, targets=(host,))


def test_check_complete_rejects_an_empty_dist(tmp_path: Path) -> None:
    """A directory with no archives is refused."""
    with pytest.raises(ReleaseAssetError, match="missing or half-built"):
        check_complete(tmp_path, VERSION)


# ---------------------------------------------------------------------------
# Command-line surface
# ---------------------------------------------------------------------------


def test_cli_reports_a_complete_set(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The host-only mode checks the dry run's host target."""
    host = "x86_64-unknown-linux-gnu"
    _complete_dist(tmp_path, targets=(host,))
    assert (
        release_assets.main(
            [
                "check-complete",
                str(tmp_path),
                "--version",
                VERSION,
                "--host-target",
                host,
            ]
        )
        == 0
    ), "a complete host-target set must exit 0"
    assert "complete (1 target(s)" in capsys.readouterr().out, (
        "the CLI must report the checked target and archive counts"
    )


def test_cli_defaults_to_every_supported_target(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """Without --host-target the CLI requires all five targets."""
    _complete_dist(tmp_path, targets=("x86_64-unknown-linux-gnu",))
    assert (
        release_assets.main(["check-complete", str(tmp_path), "--version", VERSION])
        == 1
    ), "a set missing supported targets must exit 1"
    assert "missing or half-built" in capsys.readouterr().err, (
        "the CLI must name the incomplete archive set"
    )


def test_dry_run_uses_host_only_completeness_mode() -> None:
    """The dry run scopes completeness to its host triple."""
    makefile = (REPOSITORY_ROOT / "Makefile").read_text(encoding="utf-8")
    assert (
        'release_assets.py check-complete "$$DIST_DIR" \\\n'
        '\t\t--version "$$VERSION" --host-target "$$HOST_TRIPLE"'
    ) in makefile, "release-installer-dry-run must pass --host-target HOST_TRIPLE"


def test_publishing_guide_names_the_dry_run_tools() -> None:
    """The publishing guide matches the Makefile's required dry-run tools."""
    makefile = (REPOSITORY_ROOT / "Makefile").read_text(encoding="utf-8")
    assert "for tool in awk jq mktemp rustc uv; do" in makefile, (
        "release-installer-dry-run must check its required tools"
    )
    guide = (REPOSITORY_ROOT / "docs" / "publishing.md").read_text(encoding="utf-8")
    paragraph = guide.split("make release-installer-dry-run", 1)[1].split(
        "## Linux compatibility baseline", 1
    )[0]
    for tool in ("awk", "jq", "mktemp", "rustc", "uv"):
        assert f"`{tool}`" in paragraph, (
            f"docs/publishing.md must name the dry-run prerequisite {tool}"
        )
    assert "`python`" not in paragraph, (
        "docs/publishing.md must not name python where the recipe checks uv"
    )


def test_script_is_a_uv_script_with_no_dependencies() -> None:
    """The release runs before any Python package is installed."""
    header = SCRIPT.read_text(encoding="utf-8").splitlines()[:6]
    assert header[0] == "#!/usr/bin/env -S uv run --script", (
        "the script must declare its uv run shebang"
    )
    assert any("dependencies = []" in line for line in header), (
        "the script must declare no external dependencies"
    )
