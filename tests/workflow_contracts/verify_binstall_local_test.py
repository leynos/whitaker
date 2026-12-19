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

import importlib
import subprocess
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
runner: types.ModuleType = importlib.import_module("verify_binstall_runner")
verify: types.ModuleType = importlib.import_module("verify_binstall_local")


# ---------------------------------------------------------------------------
# Naming and requirement sets
# ---------------------------------------------------------------------------


def test_archive_and_member_names_match_the_packager() -> None:
    """The names the check expects are the packager's for every target."""
    assert (
        artefacts.archive_name("whitaker", "x86_64-unknown-linux-gnu", VERSION)
        == "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"
    )
    assert (
        artefacts.member_name("whitaker", "x86_64-pc-windows-msvc", VERSION)
        == "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"
    )
    assert (
        artefacts.member_name("whitaker", "aarch64-apple-darwin", VERSION)
        == "whitaker-aarch64-apple-darwin-v0.4.0/whitaker"
    )


def test_required_files_cover_both_packages_and_all_targets() -> None:
    """Every package and target contributes an archive and a sidecar."""
    required = artefacts.required_files(VERSION, artefacts.TARGETS)
    assert set(required) == {"whitaker", "whitaker-installer"}
    for names in required.values():
        assert len(names) == len(artefacts.TARGETS) * 2


def test_verify_dist_names_every_missing_file(tmp_path: Path) -> None:
    """An empty dist is refused, naming the first version's expected files."""
    with pytest.raises(artefacts.VerificationError, match="is missing"):
        artefacts.verify_dist(tmp_path, VERSION, artefacts.TARGETS)


# ---------------------------------------------------------------------------
# Origin rewrite
# ---------------------------------------------------------------------------


def test_rewrite_origin_changes_only_the_origin() -> None:
    """The path shape, placeholders, and overrides stay verbatim."""
    table = artefacts.read_binstall_table(REPOSITORY_ROOT / "Cargo.toml")
    rewritten = artefacts.rewrite_origin(table, 4443)
    assert rewritten["pkg-url"].startswith("https://127.0.0.1:4443/")
    assert rewritten["pkg-url"].endswith("/{name}-{target}-v{version}.tgz")
    assert rewritten["bin-dir"] == table["bin-dir"]
    windows = artefacts.WINDOWS_TARGET
    assert rewritten["overrides"][windows]["pkg-url"].startswith(
        "https://127.0.0.1:4443/"
    )
    assert rewritten["overrides"][windows]["pkg-url"].endswith(".zip")


def test_rewrite_origin_refuses_a_foreign_origin() -> None:
    """A table whose origin is not the release's is refused, not silently kept."""
    with pytest.raises(artefacts.VerificationError, match="does not start with"):
        artefacts.rewrite_origin({"pkg-url": "https://example.test/{name}"}, 4443)


def test_corrupt_bin_dir_names_a_missing_directory() -> None:
    """The negative control points bin-dir under a directory the archive lacks."""
    corrupted = artefacts.corrupt_bin_dir({"bin-dir": "{name}-{target}/{bin}"})
    assert corrupted["bin-dir"] == "absent-dir/{bin}{binary-ext}"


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
    root = tmp_path / "Cargo.toml"
    root.write_text('[workspace.package]\nversion = "0.4.0"\n', encoding="utf-8")
    # The member manifest cannot derive its own version, so the caller supplies
    # the release version, as `main` reads from the root manifest.
    destination = tmp_path / "synth.Cargo.toml"
    release_version = verify.manifest_version(root)
    assert release_version == "0.4.0"
    artefacts.synthesize_manifest(
        source,
        release_version,
        {"pkg-url": "https://127.0.0.1/x"},
        destination,
    )
    synthesized = tomllib.loads(destination.read_text(encoding="utf-8"))
    assert synthesized["package"]["version"] == "0.4.0"


def test_manifest_version_reads_the_workspace_version() -> None:
    """The root manifest carries the workspace version literally."""
    document = tomllib.loads(
        (REPOSITORY_ROOT / "Cargo.toml").read_text(encoding="utf-8")
    )
    expected = document["workspace"]["package"]["version"]
    assert verify.manifest_version(REPOSITORY_ROOT / "Cargo.toml") == expected


# ---------------------------------------------------------------------------
# Request-log assertions
# ---------------------------------------------------------------------------


def test_request_log_accepts_only_expected_paths() -> None:
    """A log naming an unexpected path is refused."""
    log = runner.RequestLog()
    log.record(f"/v{VERSION}/whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    log.record("/v0.4.0/whitaker-installer-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    runner.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


def test_request_log_rejects_a_foreign_path() -> None:
    """A request for a path the scheme does not name fails the check."""
    log = runner.RequestLog()
    log.record("/v0.4.0/whitaker-cli-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    with pytest.raises(artefacts.VerificationError, match="unexpected request paths"):
        runner.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


def test_request_log_requires_a_success() -> None:
    """A log with only failures fails the check."""
    log = runner.RequestLog()
    log.record("/v0.4.0/whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz", 404)
    with pytest.raises(artefacts.VerificationError, match="no request returned 200"):
        runner.assert_requests(log, VERSION, ("x86_64-unknown-linux-gnu",))


# ---------------------------------------------------------------------------
# Negative control
# ---------------------------------------------------------------------------


def _selected(package: str = "whitaker") -> runner.CaseTargets:
    """Return the selected case for one package and Linux target."""
    return runner.CaseTargets(
        package=package,
        version=VERSION,
        target="x86_64-unknown-linux-gnu",
        source_manifest=Path("Cargo.toml"),
    )


def _completed(
    returncode: int, stdout: str = "", stderr: str = ""
) -> subprocess.CompletedProcess[bytes]:
    """Return a finished-process record with UTF-8 output."""
    return subprocess.CompletedProcess(
        [], returncode, stdout=stdout.encode(), stderr=stderr.encode()
    )


def _selected_log(package: str = "whitaker", status: int = 200) -> runner.RequestLog:
    """Return a request log holding one selected-archive request."""
    log = runner.RequestLog()
    archive = artefacts.archive_name(package, "x86_64-unknown-linux-gnu", VERSION)
    log.record(f"/v{VERSION}/{archive}", status)
    return log


def test_negative_control_requires_the_selected_archive_success() -> None:
    """A request for another package's archive does not satisfy the control."""
    log = runner.RequestLog()
    log.record("/v0.4.0/whitaker-installer-x86_64-unknown-linux-gnu-v0.4.0.tgz", 200)
    with pytest.raises(artefacts.VerificationError, match="selected archive"):
        runner.assert_negative_control(
            log, _completed(94, "absent-dir/whitaker"), _selected()
        )


def test_negative_control_rejects_a_successful_install() -> None:
    """The negative control fails when binstall exits zero."""
    with pytest.raises(artefacts.VerificationError, match="installed successfully"):
        runner.assert_negative_control(
            _selected_log(), _completed(0, "absent-dir/whitaker"), _selected()
        )


def test_negative_control_rejects_an_unrelated_exit() -> None:
    """A non-94 failure exit does not prove the disabled-strategy path."""
    with pytest.raises(artefacts.VerificationError, match="expected 94"):
        runner.assert_negative_control(
            _selected_log(),
            _completed(1, "TLS handshake failed"),
            _selected(),
        )


def test_negative_control_rejects_a_failure_without_the_corrupt_path() -> None:
    """A failure that never names absent-dir is not attributed to bin-dir."""
    with pytest.raises(artefacts.VerificationError, match="corrupted bin-dir"):
        runner.assert_negative_control(
            _selected_log(),
            _completed(94, "ERROR Fatal error: Fallback to cargo-install is disabled"),
            _selected(),
        )


def test_negative_control_rejects_separated_corrupt_path_fragments() -> None:
    """Absent-dir and the binary name in unrelated places do not pass."""
    with pytest.raises(artefacts.VerificationError, match="corrupted bin-dir"):
        runner.assert_negative_control(
            _selected_log(),
            _completed(94, "note absent-dir elsewhere; whitaker was mentioned"),
            _selected(),
        )


def test_negative_control_accepts_the_corrupt_bin_dir_failure() -> None:
    """The real corrupt-bin-dir failure names absent-dir and exits 94."""
    runner.assert_negative_control(
        _selected_log(),
        _completed(
            94,
            "ERROR Error while downloading and extracting: bin file "
            ".../absent-dir/whitaker not found",
        ),
        _selected(),
    )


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
# Argument vector
# ---------------------------------------------------------------------------


def test_binstall_command_disables_compile_and_quick_install(tmp_path: Path) -> None:
    """The vector names the pinned manifest, the target, and no fallback route."""
    case = runner.InstallCase(
        package="whitaker",
        version=VERSION,
        target="x86_64-pc-windows-msvc",
        manifest=tmp_path / "synth.Cargo.toml",
        root=tmp_path / "root",
        cert=tmp_path / "cert.pem",
    )
    command = runner.binstall_command(case, ("cargo", "binstall"))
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


def test_main_defaults_to_every_supported_target(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """Without ``--target`` the CLI verifies every supported target triple."""
    captured: list[object] = []

    def fake_verify(_dist: Path, request: object) -> None:
        """Capture the request instead of starting a server."""
        captured.append(request)

    monkeypatch.setattr(verify, "verify", fake_verify)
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
    captured: list[object] = []

    def fake_verify(_dist: Path, request: object) -> None:
        """Capture the request instead of starting a server."""
        captured.append(request)

    monkeypatch.setattr(verify, "verify", fake_verify)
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
