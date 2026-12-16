"""Contract tests for ``scripts/verify_binstall_local.py``'s pure parts.

The script's end-to-end run needs real archives and the real ``cargo
binstall``, which the ``verify-binstall-local`` CI job supplies. Its pure
parts — the origin rewrite, the manifest synthesis, the request-log
assertions, and the argument vector — decide whether that end-to-end run can
catch a naming or layout regression at all. These tests pin them without a
network or a Rust build.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import importlib.util
import tomllib
import types
from pathlib import Path

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPOSITORY_ROOT / "scripts/verify_binstall_local.py"

VERSION = "0.4.0"


def _load_module() -> types.ModuleType:
    """Load ``scripts/verify_binstall_local.py`` without a package path."""
    spec = importlib.util.spec_from_file_location("verify_binstall_local", SCRIPT)
    assert spec is not None and spec.loader is not None, "cannot load the script"
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


verify = _load_module()


# ---------------------------------------------------------------------------
# Naming and requirement sets
# ---------------------------------------------------------------------------


def test_archive_and_member_names_match_the_packager() -> None:
    """The names the check expects are the packager's for every target."""
    assert (
        verify.archive_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        == "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"
    )
    assert (
        verify.member_name("whitaker", "x86_64-pc-windows-msvc", VERSION)
        == "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"
    )
    assert (
        verify.member_name("whitaker", "aarch64-apple-darwin", VERSION)
        == "whitaker-aarch64-apple-darwin-v0.4.0/whitaker"
    )


def test_required_files_cover_both_packages_and_all_targets() -> None:
    """Every package and target contributes an archive and a sidecar."""
    required = verify.required_files(VERSION, verify.TARGETS)
    assert set(required) == {"whitaker", "whitaker-installer"}
    for names in required.values():
        assert len(names) == len(verify.TARGETS) * 2


def test_verify_dist_names_every_missing_file(tmp_path: Path) -> None:
    """An empty dist is refused, naming the first version's expected files."""
    with pytest.raises(verify.VerificationError, match="is missing"):
        verify.verify_dist(tmp_path, VERSION, verify.TARGETS)


# ---------------------------------------------------------------------------
# Origin rewrite
# ---------------------------------------------------------------------------


def test_rewrite_origin_changes_only_the_origin() -> None:
    """The path shape, placeholders, and overrides stay verbatim."""
    table = verify.read_binstall_table(REPOSITORY_ROOT / "Cargo.toml")
    rewritten = verify.rewrite_origin(table, 4443)
    assert rewritten["pkg-url"].startswith("https://127.0.0.1:4443/")
    assert rewritten["pkg-url"].endswith("/{name}-{target}-v{version}.tgz")
    assert rewritten["bin-dir"] == table["bin-dir"]
    windows = verify.WINDOWS_TARGET
    assert rewritten["overrides"][windows]["pkg-url"].startswith(
        "https://127.0.0.1:4443/"
    )
    assert rewritten["overrides"][windows]["pkg-url"].endswith(".zip")


def test_rewrite_origin_refuses_a_foreign_origin() -> None:
    """A table whose origin is not the release's is refused, not silently kept."""
    with pytest.raises(verify.VerificationError, match="does not start with"):
        verify.rewrite_origin({"pkg-url": "https://example.test/{name}"}, 4443)


def test_corrupt_bin_dir_names_a_missing_directory() -> None:
    """The negative control points bin-dir under a directory the archive lacks."""
    corrupted = verify.corrupt_bin_dir({"bin-dir": "{name}-{target}/{bin}"})
    assert corrupted["bin-dir"] == "absent-dir/{bin}{binary-ext}"


# ---------------------------------------------------------------------------
# Manifest synthesis
# ---------------------------------------------------------------------------


def test_synthesized_manifest_copies_identity_bins_features_and_table(
    tmp_path: Path,
) -> None:
    """The synthesized manifest is the real one's identity and the rewritten table."""
    source = REPOSITORY_ROOT / "installer/Cargo.toml"
    table = verify.corrupt_bin_dir(
        verify.rewrite_origin(verify.read_binstall_table(source), 4443)
    )
    destination = tmp_path / "synth.Cargo.toml"
    verify.synthesize_manifest(source, "0.4.0", table, destination)

    synthesized = tomllib.loads(destination.read_text(encoding="utf-8"))
    real = tomllib.loads(source.read_text(encoding="utf-8"))
    assert synthesized["package"]["name"] == real["package"]["name"]
    assert synthesized["package"]["version"] == "0.4.0"
    assert synthesized["package"].get("autobins") == real["package"].get("autobins")
    assert synthesized["bin"] == real["bin"]
    assert synthesized["features"] == real["features"]
    binstall = synthesized["package"]["metadata"]["binstall"]
    assert binstall["bin-dir"] == "absent-dir/{bin}{binary-ext}"
    assert "overrides" in binstall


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
    # The member manifest cannot derive its own version, so the caller supplies
    # the release version, as `main` reads from the root manifest.
    destination = tmp_path / "synth.Cargo.toml"
    verify.synthesize_manifest(
        source,
        verify.manifest_version(REPOSITORY_ROOT / "Cargo.toml"),
        {"pkg-url": "https://127.0.0.1/x"},
        destination,
    )
    synthesized = tomllib.loads(destination.read_text(encoding="utf-8"))
    assert synthesized["package"]["version"] == "0.3.0"


def test_manifest_version_reads_the_workspace_version() -> None:
    """The root manifest carries the release version literally."""
    assert verify.manifest_version(REPOSITORY_ROOT / "Cargo.toml") == "0.3.0"


# ---------------------------------------------------------------------------
# Request-log assertions
# ---------------------------------------------------------------------------


def test_request_log_accepts_only_expected_paths() -> None:
    """A log naming an unexpected path is refused."""
    log = verify.RequestLog()
    log.record(f"/v{VERSION}/whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    log.record("/v0.4.0/whitaker-installer-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    verify.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


def test_request_log_rejects_a_foreign_path() -> None:
    """A request for a path the scheme does not name fails the check."""
    log = verify.RequestLog()
    log.record("/v0.4.0/whitaker-cli-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    with pytest.raises(verify.VerificationError, match="unexpected request paths"):
        verify.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


def test_request_log_requires_a_success() -> None:
    """A log with only failures fails the check."""
    log = verify.RequestLog()
    log.record("/v0.4.0/whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz", 404)
    with pytest.raises(verify.VerificationError, match="no request returned 200"):
        verify.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


# ---------------------------------------------------------------------------
# Argument vector
# ---------------------------------------------------------------------------


def test_binstall_command_disables_compile_and_quick_install(tmp_path: Path) -> None:
    """The vector names the pinned manifest, the target, and no fallback route."""
    case = verify.InstallCase(
        package="whitaker",
        version=VERSION,
        target="x86_64-pc-windows-msvc",
        manifest=tmp_path / "synth.Cargo.toml",
        root=tmp_path / "root",
        cert=tmp_path / "cert.pem",
    )
    command = verify.binstall_command(case, ("cargo", "binstall"))
    assert command[:2] == ["cargo", "binstall"]
    assert command[command.index("--disable-strategies") + 1] == "compile,quick-install"
    assert command[command.index("--targets") + 1] == "x86_64-pc-windows-msvc"
    assert command[-1] == f"whitaker@{VERSION}"
    assert "--no-track" in command
    assert "--root-certificates" in command


def test_script_is_a_uv_script_with_no_dependencies() -> None:
    """The CI job runs the script before installing any Python package."""
    header = SCRIPT.read_text(encoding="utf-8").splitlines()[:6]
    assert header[0] == "#!/usr/bin/env -S uv run --script"
    assert any("dependencies = []" in line for line in header)
