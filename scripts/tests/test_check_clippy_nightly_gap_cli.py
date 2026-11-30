"""Test the nightly-gap checker as the scheduled workflow runs it.

The unit tests exercise the boundaries in-process; this module runs the real
script with the test interpreter against a loopback server, so the annotations,
summaries and exit status are the ones a workflow would see. No test reaches
the live network.

Run with ``make test-clippy-nightly-gap``.
"""

from __future__ import annotations

import dataclasses
from pathlib import Path

import pytest

from clippy_nightly_gap_support import document, run_script, serve, write_toolchain


@dataclasses.dataclass(frozen=True)
class _Verdict:
    """One expected verdict for a local and an upstream channel."""

    local: str
    upstream: str
    status: int
    annotations: tuple[str, ...]


@pytest.mark.parametrize(
    "case",
    [
        pytest.param(
            _Verdict("nightly-2031-01-01", "nightly-2031-01-01", 0, ()),
            id="gap-zero",
        ),
        pytest.param(
            _Verdict("nightly-2031-01-01", "nightly-2031-02-15", 0, ("::warning::",)),
            id="warn-45",
        ),
        pytest.param(
            _Verdict(
                "nightly-2031-01-01",
                "nightly-2031-03-03",
                1,
                ("::warning::", "::error::"),
            ),
            id="fail-61",
        ),
    ],
)
def test_the_script_reports_the_verdict_it_earns(
    tmp_path: Path, case: _Verdict
) -> None:
    """A real run prints the summary and annotations a workflow reads."""
    toolchain = write_toolchain(tmp_path / "rust-toolchain.toml", case.local)
    with serve(document(case.upstream)) as url:
        result = run_script("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == case.status, (result.stdout, result.stderr)
    assert case.local in output, output
    assert case.upstream in output, output
    if not case.annotations:
        assert "::warning::" not in output, output
        assert "::error::" not in output, output
    for annotation in case.annotations:
        assert annotation in output, output


def test_a_failing_gap_states_the_limits_of_the_signal(tmp_path: Path) -> None:
    """Failure names lag only, refuses to prove a move safe, and cites #561."""
    toolchain = write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with serve(document("nightly-2031-03-03")) as url:
        result = run_script("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::warning::" in output, output
    assert "::error::" in output, output
    assert "lag only" in output, output
    assert "does not prove a move is safe" in output, output
    assert "#561" in output, output


def test_a_redirect_fails_without_being_followed(tmp_path: Path) -> None:
    """A redirect cannot carry the fetch to a URL outside the policy."""
    toolchain = write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    target_requests: list[str] = []
    with serve(document(), requests=target_requests) as target:
        with serve(b"", status=302, headers={"Location": target}) as redirect:
            result = run_script("--toolchain", str(toolchain), "--clippy-url", redirect)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert "redirect" in output, output
    assert target_requests == [], target_requests


def test_an_upstream_error_fails_with_a_clear_message(tmp_path: Path) -> None:
    """A 500 is reported with its status, never read as a pass."""
    toolchain = write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with serve(document(), status=500) as url:
        result = run_script("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert "HTTP 500" in output, output
    assert "re-run" in output, output


def test_malformed_upstream_content_fails_closed(tmp_path: Path) -> None:
    """An upstream file without a dated nightly is an error."""
    toolchain = write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with serve(b'[toolchain]\nchannel = "stable"\n') as url:
        result = run_script("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert "dated nightly" in output, output


def test_a_missing_local_file_fails_closed(tmp_path: Path) -> None:
    """A missing Whitaker pin is an error naming the path."""
    missing = tmp_path / "absent.toml"
    with serve(document()) as url:
        result = run_script("--toolchain", str(missing), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert str(missing) in output, output
