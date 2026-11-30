"""Run workflow jobs locally through `act` with deterministic inputs.

The `act` smoke tests share one command shape: select the workflow and job,
bind-mount a checkout, and optionally pin the event, one matrix leg, an
artefact export directory and extra environment entries. Keeping that shape
here, apart from the Cargo-metadata and lint-crate helpers, keeps each module
inside the repository's file-size limit and each function inside the argument
and complexity bounds.
"""

from __future__ import annotations

import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

from tests.workflows.workflow_paths import EVENT_PATH, REPO_ROOT, WORKFLOW_PATH
from tests.workflows.workflow_test_helpers import lint_crates_from_workflow

#: The single matrix leg the `build-lints` smoke test exercises. The label must
#: match the leg `rolling-release.yml` declares, or `act` drops the inclusion
#: and runs the job with no matrix at all.
MATRIX = {"os": "ubicloud-standard-2-ubuntu-2204", "target": "x86_64-unknown-linux-gnu"}
ACT_LIST_TIMEOUT_SECONDS = 60
ACT_RUN_TIMEOUT_SECONDS = 900


@dataclass(frozen=True)
class ActOptions:
    """Inputs beyond the workflow and job that one `act` run may need."""

    artefact_dir: Path | None = None
    event_path: Path | None = None
    matrix: dict[str, str] = field(default_factory=dict)
    env: dict[str, str] = field(default_factory=dict)
    platform: str = "ubuntu-latest"


def _act_command(
    workflow_path: Path, job_id: str, workdir: Path, options: ActOptions
) -> list[str]:
    """Return the argv for one `act` run."""
    command = [
        "act",
        "workflow_dispatch",
        "-W",
        str(workflow_path.relative_to(workdir)),
        "-j",
        job_id,
        "-P",
        f"{options.platform}=catthehacker/ubuntu:act-latest",
        "--json",
        "--bind",
    ]
    if options.artefact_dir is not None:
        options.artefact_dir.mkdir(parents=True, exist_ok=True)
        command.extend(["--artifact-server-path", str(options.artefact_dir)])
    if options.event_path is not None:
        command.extend(["-e", str(options.event_path.relative_to(workdir))])
    for key, value in options.matrix.items():
        command.extend(["--matrix", f"{key}:{value}"])
    for key, value in options.env.items():
        command.extend(["--env", f"{key}={value}"])
    return command


def run_act_job(
    *,
    workflow_path: Path,
    job_id: str,
    workdir: Path = REPO_ROOT,
    options: ActOptions | None = None,
) -> tuple[int, str]:
    """Run one workflow job through `act` from a chosen checkout.

    ``workflow_path`` must lie inside ``workdir`` because `act` reads it from
    the mounted checkout. The generated rehearsal workflow is at the checkout
    root rather than under ``.github/workflows``; that is allowed, but a path
    outside the checkout is not, and ``relative_to`` reports it as a
    ``ValueError`` rather than staging it.

    Returns
    -------
    tuple[int, str]
        A pair of `(return_code, logs)` containing the process exit status and
        combined standard output/error text.

    Raises
    ------
    subprocess.TimeoutExpired
        Raised if `act` does not complete within `ACT_RUN_TIMEOUT_SECONDS`.
    OSError
        Raised when the subprocess cannot be started (for example if `act` is
        unavailable).
    """
    command = _act_command(workflow_path, job_id, workdir, options or ActOptions())
    completed = subprocess.run(  # noqa: S603,S607  # FIXME: https://github.com/leynos/whitaker/issues/101 uses trusted test-only PATH-resolved tool
        command,
        cwd=workdir,
        check=False,
        capture_output=True,
        text=True,
        timeout=ACT_RUN_TIMEOUT_SECONDS,
    )
    return completed.returncode, f"{completed.stdout}\n{completed.stderr}"


def run_act_build_lints(*, artefact_dir: Path) -> tuple[int, str]:
    """Run the workflow `build-lints` job through `act`.

    The lint crate list is read from the workflow itself, so the smoke test
    always exercises the current matrix input.
    """
    return run_act_job(
        workflow_path=WORKFLOW_PATH,
        job_id="build-lints",
        options=ActOptions(
            artefact_dir=artefact_dir,
            event_path=EVENT_PATH,
            matrix=MATRIX,
            env={"LINT_CRATES": " ".join(lint_crates_from_workflow())},
            platform=MATRIX["os"],
        ),
    )


def workflow_runtime_is_ready(
    *,
    workflow_path: Path = WORKFLOW_PATH,
    job_id: str | None = None,
    workdir: Path = REPO_ROOT,
) -> bool:
    """Return whether `act --list` can run for a workflow.

    `act --list` does not filter by job, but naming the job keeps the
    readiness probe aligned with the run it precedes.
    """
    if shutil.which("act") is None:
        return False

    command = [
        "act",
        "workflow_dispatch",
        "-W",
        str(workflow_path.relative_to(workdir)),
        "--list",
    ]
    if job_id is not None:
        command.extend(["-j", job_id])
    completed = subprocess.run(  # noqa: S603,S607  # FIXME: https://github.com/leynos/whitaker/issues/101 uses trusted test-only PATH-resolved tool
        command,
        cwd=workdir,
        check=False,
        capture_output=True,
        text=True,
        timeout=ACT_LIST_TIMEOUT_SECONDS,
    )
    return completed.returncode == 0
