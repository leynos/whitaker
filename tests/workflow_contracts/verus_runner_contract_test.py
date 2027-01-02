"""Test that run-verus.sh runs the proofs through the pinned prover tool."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path
from typing import NamedTuple

import pytest

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
RUN_VERUS = REPOSITORY_ROOT / "scripts" / "run-verus.sh"


def _run_without_make(tmp_path: Path, *arguments: str) -> tuple[int, list[str]]:
    """Run the script with no PROVER_TOOLS, a fake `uv`, and return its arguments."""
    bin_directory = tmp_path / "bin"
    bin_directory.mkdir()
    capture = tmp_path / "uv-arguments.log"
    fake_uv = bin_directory / "uv"
    fake_uv.write_text(
        "#!/bin/sh\n"
        'printf \'%s\\n\' "$@" > "$UV_CAPTURE_FILE"\n'
        'exit "${UV_STUB_EXIT:-0}"\n',
        encoding="utf-8",
    )
    fake_uv.chmod(0o755)
    environment = {
        key: value for key, value in os.environ.items() if key != "PROVER_TOOLS"
    }
    environment["PATH"] = f"{bin_directory}{os.pathsep}{environment['PATH']}"
    environment["UV_CAPTURE_FILE"] = str(capture)
    result = subprocess.run(
        ["/bin/bash", str(RUN_VERUS), *arguments],
        cwd=REPOSITORY_ROOT,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
    )
    lines = capture.read_text(encoding="utf-8").splitlines() if capture.exists() else []
    return result.returncode, lines


def test_default_command_is_the_pinned_tool_and_selects_the_group(
    tmp_path: Path,
) -> None:
    """Resolve the tool from the REF file and pass the group's proof file."""
    pin = next(
        line.split()[1]
        for line in (REPOSITORY_ROOT / "tools/rust-prover-tools/REF")
        .read_text(encoding="utf-8")
        .splitlines()
        if line.startswith("ref:")
    )

    status, arguments = _run_without_make(tmp_path, "string-literals", "--time")

    assert status == 0
    assert f"git+https://github.com/leynos/rust-prover-tools@{pin}" in arguments
    assert arguments[arguments.index("verus") + 1] == "run"
    assert "--no-install-missing" in arguments, "the run must install nothing"
    proof = str(REPOSITORY_ROOT / "verus" / "string_continuation_rewrite.rs")
    assert arguments[arguments.index("--proof-file") + 1] == proof
    assert "--extra-arg=--time" in arguments, "extra flags reach Verus"


def test_the_brain_type_group_selects_its_proof(tmp_path: Path) -> None:
    """Select the brain_type gate proof when the group is named."""
    status, arguments = _run_without_make(tmp_path, "brain-type")

    assert status == 0
    proof = str(REPOSITORY_ROOT / "verus" / "brain_type_gate" / "mod.rs")
    assert arguments[arguments.index("--proof-file") + 1] == proof


def test_the_brain_trait_group_selects_its_proof(tmp_path: Path) -> None:
    """Select the brain_trait gate proof when the group is named."""
    status, arguments = _run_without_make(tmp_path, "brain-trait")

    assert status == 0
    proof = str(REPOSITORY_ROOT / "verus" / "brain_trait_gate" / "mod.rs")
    assert arguments[arguments.index("--proof-file") + 1] == proof


def test_the_brain_trait_group_forwards_no_cheating(tmp_path: Path) -> None:
    """Forward `--no-cheating` to Verus when the group is named with it."""
    status, arguments = _run_without_make(tmp_path, "brain-trait", "--no-cheating")

    assert status == 0
    assert "--extra-arg=--no-cheating" in arguments


def test_a_failing_run_exits_one_with_the_install_hint(tmp_path: Path) -> None:
    """Fail closed, naming the install target, when the tool reports failure."""
    bin_directory = tmp_path / "bin"
    bin_directory.mkdir()
    (bin_directory / "uv").write_text("#!/bin/sh\nexit 3\n", encoding="utf-8")
    (bin_directory / "uv").chmod(0o755)
    result = subprocess.run(
        ["/bin/bash", str(RUN_VERUS), "cli"],
        cwd=REPOSITORY_ROOT,
        env={
            **{k: v for k, v in os.environ.items() if k != "PROVER_TOOLS"},
            "PATH": f"{bin_directory}{os.pathsep}{os.environ['PATH']}",
        },
        capture_output=True,
        check=False,
        text=True,
    )

    assert result.returncode == 1
    assert "make install-verus" in result.stderr


def _run_with_pinned_tool(
    tmp_path: Path, tool_body: str, *arguments: str, expected: str
) -> subprocess.CompletedProcess[str]:
    """Run the script with a fake prover tool and an expected count pin."""
    tool = tmp_path / "fake-verus"
    tool.write_text(f"#!/bin/sh\n{tool_body}\n", encoding="utf-8")
    tool.chmod(0o755)
    environment = {
        key: value for key, value in os.environ.items() if key != "PROVER_TOOLS"
    }
    environment["PROVER_TOOLS"] = str(tool)
    environment["VERUS_EXPECTED_VERIFIED"] = expected
    return subprocess.run(
        ["/bin/bash", str(RUN_VERUS), *arguments],
        cwd=REPOSITORY_ROOT,
        env=environment,
        capture_output=True,
        check=False,
        text=True,
    )


class PinnedCase(NamedTuple):
    """One expected outcome for a pinned Verus run."""

    tool_body: str
    status: int
    needle: str
    stream: str


@pytest.mark.parametrize(
    "case",
    [
        PinnedCase(
            'echo "verification results:: 27 verified, 0 errors"',
            0,
            "verification results:: 27 verified, 0 errors",
            "stdout",
        ),
        PinnedCase(
            'echo "verification results:: 26 verified, 0 errors"',
            1,
            'expected "verification results:: 27 verified, 0 errors"',
            "stderr",
        ),
        PinnedCase(
            'echo "error: proof failed"\nexit 3', 1, "make install-verus", "stderr"
        ),
    ],
)
def test_the_count_pin_enforces_the_pinned_summary(
    tmp_path: Path, case: PinnedCase
) -> None:
    """Accept the pin, reject a changed count, and keep the failure hint."""
    result = _run_with_pinned_tool(
        tmp_path, case.tool_body, "brain-type", expected="27"
    )

    assert result.returncode == case.status, result.stderr
    output = result.stdout if case.stream == "stdout" else result.stderr
    assert case.needle in output
