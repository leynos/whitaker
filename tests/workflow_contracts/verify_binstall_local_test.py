"""Contract tests for ``scripts/verify_binstall_local.py``'s pure parts.

The script's end-to-end run needs real archives and the real ``cargo
binstall``, which the ``verify-binstall-local`` CI job supplies. These tests
pin the archive naming, manifest synthesis, and CLI request shaping without a
network or a Rust build. The runner's request-log and negative-control checks
live in ``verify_binstall_runner_test.py``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import importlib
import sys
import tomllib
import types
from pathlib import Path

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = REPOSITORY_ROOT / "scripts"
SCRIPT = SCRIPTS / "verify_binstall_local.py"

# The script imports its sibling modules by name. Direct execution puts the
# script's directory on sys.path; an importlib load in this test must add it.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

VERSION = "0.4.0"

artefacts: types.ModuleType = importlib.import_module("verify_binstall_artefacts")
verify: types.ModuleType = importlib.import_module("verify_binstall_local")


# ---------------------------------------------------------------------------
# Naming and requirement sets
# ---------------------------------------------------------------------------


def test_archive_and_member_names_match_the_packager() -> None:
    """The names the check expects are the packager's for every target."""
    assert (
        artefacts.archive_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        == "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"
    ), "the Linux archive name must match the packager"
    assert (
        artefacts.member_name("whitaker", "x86_64-pc-windows-msvc", VERSION)
        == "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"
    ), "the Windows member must end in .exe"
    assert (
        artefacts.member_name("whitaker", "aarch64-apple-darwin", VERSION)
        == "whitaker-aarch64-apple-darwin-v0.4.0/whitaker"
    ), "the macOS member must have no executable suffix"


def test_required_files_cover_both_packages_and_all_targets() -> None:
    """Every package and target contributes an archive and a sidecar."""
    required = artefacts.required_files(VERSION, artefacts.TARGETS)
    assert set(required) == {"whitaker", "whitaker-installer"}, (
        "both release executables must be required"
    )
    for names in required.values():
        assert len(names) == len(artefacts.TARGETS) * 2, (
            "each package must require an archive and sidecar for every target"
        )


def test_verify_dist_names_every_missing_file(tmp_path: Path) -> None:
    """An empty dist is refused, naming the first version's expected files."""
    with pytest.raises(artefacts.VerificationError, match="is missing"):
        artefacts.verify_dist(tmp_path, VERSION, artefacts.TARGETS)


@pytest.mark.parametrize(
    "document",
    [
        '[package]\nname = "whitaker"\n',
        '[package]\nname = "whitaker"\n[package.metadata]\nbinstall = "not-a-table"\n',
    ],
)
def test_read_binstall_table_rejects_missing_or_scalar_tables(
    tmp_path: Path, document: str
) -> None:
    """A missing or non-mapping binstall value is refused with the manifest path."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(document, encoding="utf-8")
    with pytest.raises(
        artefacts.VerificationError, match=r"no \[package\.metadata\.binstall\] table"
    ):
        artefacts.read_binstall_table(manifest)


def test_render_table_keeps_scalars_and_recurses_into_overrides() -> None:
    """Scalars render directly and nested tables render under section headers."""
    table = {
        "pkg-url": "https://example.test/{name}",
        "bin-dir": "{name}-{target}/{bin}",
        "overrides": {
            artefacts.WINDOWS_TARGET: {
                "pkg-url": "https://example.test/{name}.zip",
                "bin-dir": "{name}-{target}/{bin}{binary-ext}",
            }
        },
    }
    lines = artefacts._render_table(table, prefix="package.metadata.binstall.")
    assert lines == [
        'pkg-url = "https://example.test/{name}"',
        'bin-dir = "{name}-{target}/{bin}"',
        "[package.metadata.binstall.overrides]",
        "[package.metadata.binstall.overrides.x86_64-pc-windows-msvc]",
        'pkg-url = "https://example.test/{name}.zip"',
        'bin-dir = "{name}-{target}/{bin}{binary-ext}"',
    ], "the renderer must keep scalars and recursively render nested overrides"


# ---------------------------------------------------------------------------
# Origin rewrite
# ---------------------------------------------------------------------------


def test_rewrite_origin_changes_only_the_origin() -> None:
    """The path shape, placeholders, and overrides stay verbatim."""
    table = artefacts.read_binstall_table(REPOSITORY_ROOT / "Cargo.toml")
    rewritten = artefacts.rewrite_origin(table, 4443)
    assert rewritten["pkg-url"].startswith("https://127.0.0.1:4443/"), (
        "the pkg-url origin must be rewritten to localhost"
    )
    assert rewritten["pkg-url"].endswith("/{name}-{target}-v{version}.tgz"), (
        "the pkg-url template suffix must stay unchanged"
    )
    assert rewritten["bin-dir"] == table["bin-dir"], (
        "the bin-dir template must stay verbatim"
    )
    windows = artefacts.WINDOWS_TARGET
    assert rewritten["overrides"][windows]["pkg-url"].startswith(
        "https://127.0.0.1:4443/"
    ), "the Windows pkg-url override origin must be rewritten"
    assert rewritten["overrides"][windows]["pkg-url"].endswith(".zip"), (
        "the Windows pkg-url override must keep its zip suffix"
    )


def test_rewrite_origin_refuses_a_foreign_origin() -> None:
    """A table whose origin is not the release's is refused, not silently kept."""
    with pytest.raises(artefacts.VerificationError, match="does not start with"):
        artefacts.rewrite_origin({"pkg-url": "https://example.test/{name}"}, 4443)


def test_corrupt_bin_dir_names_a_missing_directory() -> None:
    """The negative control points bin-dir under a directory the archive lacks."""
    corrupted = artefacts.corrupt_bin_dir({"bin-dir": "{name}-{target}/{bin}"})
    assert corrupted["bin-dir"] == "absent-dir/{bin}{binary-ext}", (
        "the negative control must point bin-dir at absent-dir"
    )


# ---------------------------------------------------------------------------
# Manifest synthesis
# ---------------------------------------------------------------------------


def test_synthesized_manifest_copies_identity_bins_features_and_table(
    tmp_path: Path,
) -> None:
    """The synthesized manifest is the real one's identity and the rewritten table."""
    source = REPOSITORY_ROOT / "installer/Cargo.toml"
    table = artefacts.corrupt_bin_dir(
        artefacts.rewrite_origin(artefacts.read_binstall_table(source), 4443)
    )
    destination = tmp_path / "synth.Cargo.toml"
    artefacts.synthesize_manifest(source, "0.4.0", table, destination)

    synthesized = tomllib.loads(destination.read_text(encoding="utf-8"))
    real = tomllib.loads(source.read_text(encoding="utf-8"))
    assert synthesized["package"]["name"] == real["package"]["name"], (
        "the synthesized manifest must keep the package identity"
    )
    assert synthesized["package"]["version"] == "0.4.0", (
        "the synthesized manifest must carry the concrete release version"
    )
    assert synthesized["package"].get("autobins") == real["package"].get("autobins"), (
        "the synthesized manifest must keep the autobins setting"
    )
    assert synthesized["bin"] == real["bin"], (
        "the synthesized manifest must keep the binary targets"
    )
    assert synthesized["features"] == real["features"], (
        "the synthesized manifest must keep the feature table"
    )
    binstall = synthesized["package"]["metadata"]["binstall"]
    assert binstall["bin-dir"] == "absent-dir/{bin}{binary-ext}", (
        "the synthesized manifest must carry the corrupted bin-dir"
    )
    assert "overrides" in binstall, (
        "the synthesized manifest must keep the binstall overrides"
    )


def test_synthesized_manifest_inherits_the_workspace_version(tmp_path: Path) -> None:
    """A member manifest that inherits its version gets the concrete string."""
    source = tmp_path / "member.Cargo.toml"
    source.write_text(
        '[package]\nname = "whitaker"\nversion.workspace = true\n\n'
        '[[bin]]\nname = "whitaker"\npath = "src/main.rs"\n\n'
        '[workspace.package]\nversion = "0.4.0"\n\n'
        '[package.metadata.binstall]\npkg-url = "x"\n',
        encoding="utf-8",
    )
    root = tmp_path / "Cargo.toml"
    root.write_text('[workspace.package]\nversion = "0.4.0"\n', encoding="utf-8")
    # The member manifest cannot derive its own version, so the caller supplies
    # the release version, as `main` reads from the root manifest.
    destination = tmp_path / "synth.Cargo.toml"
    release_version = verify.manifest_version(root)
    assert release_version == "0.4.0", (
        "the root manifest must supply the workspace release version"
    )
    artefacts.synthesize_manifest(
        source,
        release_version,
        {"pkg-url": "https://127.0.0.1/x"},
        destination,
    )
    synthesized = tomllib.loads(destination.read_text(encoding="utf-8"))
    assert synthesized["package"]["version"] == "0.4.0", (
        "the member manifest must be synthesized with the workspace version"
    )


def test_manifest_version_reads_the_workspace_version() -> None:
    """The root manifest carries the workspace version literally."""
    document = tomllib.loads(
        (REPOSITORY_ROOT / "Cargo.toml").read_text(encoding="utf-8")
    )
    expected = document["workspace"]["package"]["version"]
    assert verify.manifest_version(REPOSITORY_ROOT / "Cargo.toml") == expected, (
        "manifest_version must read the workspace package version"
    )


# ---------------------------------------------------------------------------
# Build metadata
# ---------------------------------------------------------------------------


def test_verify_rejects_build_metadata_versions(tmp_path: Path) -> None:
    """A version carrying '+' is refused before any archive is served."""
    with pytest.raises(artefacts.VerificationError, match="build metadata"):
        verify.verify(
            tmp_path,
            verify.VerifyRequest(
                manifests={},
                versions=[f"{VERSION}+b.5"],
                targets=("x86_64-unknown-linux-gnu",),
                binstall=("cargo", "binstall"),
                negative_control=False,
            ),
        )


# ---------------------------------------------------------------------------
# CLI wiring
# ---------------------------------------------------------------------------


def _capture_requests(monkeypatch: pytest.MonkeyPatch) -> list[object]:
    """Stub ``verify`` and return the requests ``main`` passes it."""
    captured: list[object] = []

    def fake_verify(_dist: Path, request: object) -> None:
        """Capture the request instead of starting a server."""
        captured.append(request)

    monkeypatch.setattr(verify, "verify", fake_verify)
    return captured


def test_script_is_a_uv_script_with_no_dependencies() -> None:
    """The CI job runs the script before installing any Python package."""
    header = SCRIPT.read_text(encoding="utf-8").splitlines()[:6]
    assert header[0] == "#!/usr/bin/env -S uv run --script", (
        "the script must declare its uv run shebang"
    )
    assert any("dependencies = []" in line for line in header), (
        "the script must declare no external dependencies"
    )


def test_main_defaults_to_every_supported_target(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """Without ``--target`` the CLI verifies every supported target triple."""
    captured = _capture_requests(monkeypatch)
    root = tmp_path / "Cargo.toml"
    root.write_text(
        '[package]\nname = "whitaker"\nversion = "0.4.0"\n', encoding="utf-8"
    )
    result = verify.main(
        [
            "--dist",
            str(tmp_path),
            "--root-manifest",
            str(root),
            "--installer-manifest",
            str(tmp_path / "installer.Cargo.toml"),
        ]
    )
    assert result == 0, "the default-target run should succeed"
    assert getattr(captured[0], "targets") == artefacts.TARGETS, (
        "the local check must resolve all five supported targets"
    )


def test_main_deduplicates_repeated_versions(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """Passing the workspace version and pre-release twice runs it once."""
    captured = _capture_requests(monkeypatch)
    root = tmp_path / "Cargo.toml"
    root.write_text(
        '[package]\nname = "whitaker"\nversion = "0.4.0-rc.1"\n',
        encoding="utf-8",
    )
    result = verify.main(
        [
            "--dist",
            str(tmp_path),
            "--root-manifest",
            str(root),
            "--installer-manifest",
            str(tmp_path / "installer.Cargo.toml"),
            "--version",
            "0.4.0-rc.1",
            "--version",
            "0.4.0-rc.1",
        ]
    )
    assert result == 0, "the deduplicated run should succeed"
    assert getattr(captured[0], "versions") == ("0.4.0-rc.1",), (
        "a repeated version must run once, not install into the same root twice"
    )


def test_main_reports_a_missing_root_manifest(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A missing root manifest is reported through the CLI error handler."""
    missing = tmp_path / "missing.toml"
    result = verify.main(
        [
            "--dist",
            str(tmp_path),
            "--root-manifest",
            str(missing),
            "--installer-manifest",
            str(tmp_path / "installer.Cargo.toml"),
        ]
    )
    assert result == 1, "a missing root manifest must exit 1"
    error = capsys.readouterr().err
    assert "verify_binstall_local: cannot read" in error, (
        f"the diagnostic must name the unreadable manifest: {error}"
    )
    assert str(missing) in error, (
        f"the diagnostic must include the manifest path: {error}"
    )
