"""Contract tests for ``scripts/verify_binstall_runner.py``'s pure helpers.

The end-to-end ``cargo binstall`` run lives in the ``verify-binstall-local`` CI
job. These tests pin the request-log assertions, negative-control requirements,
and command vector so a naming, layout, or failure-classification regression is
caught without a network or a Rust build.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import importlib
import subprocess
import sys
import types
from pathlib import Path

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = REPOSITORY_ROOT / "scripts"

# The script imports its sibling modules by name. Direct execution puts the
# script's directory on sys.path; an importlib load in this test must add it.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

VERSION = "0.4.0"

artefacts: types.ModuleType = importlib.import_module("verify_binstall_artefacts")
runner: types.ModuleType = importlib.import_module("verify_binstall_runner")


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
