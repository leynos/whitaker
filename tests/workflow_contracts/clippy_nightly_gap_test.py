"""Contract tests for the scheduled Clippy nightly-gap monitor.

The monitor is deliberately outside the pull-request lane. Whitaker already
lags Clippy's pinned nightly, so a PR-blocking version would turn every pull
request red until the coordinated move lands, and an external fetch would add
a network dependency to unrelated work.

These tests hold that isolation and the monitor's minimal footprint: one
hosted runner, read-only permissions, a bounded timeout, no Rust toolchain or
build, and a checker pinned to an executable uv script. The closure is
exercised in both directions, because a test that only asserts absence passes
just as well when the reader cannot see the file at all.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import stat
import tomllib
import typing as typ

from pull_request_reach import pull_request_closure
from suite_lanes import _workflow_documents
from ubicloud_workflow_support import REPOSITORY_ROOT, load_workflow, parse_workflow

WORKFLOW_NAME = "clippy-nightly-gap.yml"
WORKFLOW_PATH = REPOSITORY_ROOT / ".github" / "workflows" / WORKFLOW_NAME
SCRIPT = REPOSITORY_ROOT / "scripts" / "check_clippy_nightly_gap.py"

#: The only runner the monitor needs: no compiler, no cache, no paid lane.
HOSTED_RUNNER = "ubuntu-24.04"

#: The monitor fetches one small file, so its ceiling is short.
MAXIMUM_TIMEOUT_MINUTES = 5

#: A `uses:` reference must name an action and a full commit SHA.
SHA_PIN = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")

#: Text that would mean the monitor had gained a Rust toolchain or a build.
FORBIDDEN_TEXT = ("setup-rust", "cargo", "rustup", "NEXTEST_PROFILE")


def _workflow() -> dict[str, typ.Any]:
    """Return the monitor workflow."""
    return load_workflow(WORKFLOW_NAME)


def _triggers(workflow: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return the `on:` mapping (PyYAML reads the key as True)."""
    triggers = workflow.get("on", workflow.get(True))
    assert isinstance(triggers, dict), "the monitor must declare an on: mapping"
    return triggers


def _job(workflow: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return the monitor's single job."""
    jobs = workflow.get("jobs")
    assert isinstance(jobs, dict), "the monitor must declare a jobs mapping"
    assert list(jobs) == ["check"], f"expected one job named 'check'; got {jobs}"
    job = jobs["check"]
    assert isinstance(job, dict), "jobs.check must be a mapping"
    return job


def _steps(job: dict[str, typ.Any]) -> list[dict[str, typ.Any]]:
    """Return the job's step mappings."""
    steps = job.get("steps")
    assert isinstance(steps, list), "jobs.check must declare a step list"
    return [step for step in steps if isinstance(step, dict)]


def _script_metadata() -> dict[str, typ.Any]:
    """Return the checker's inline uv script metadata."""
    text = SCRIPT.read_text(encoding="utf-8")
    marker = "# /// script\n"
    start = text.find(marker)
    assert start >= 0, "the checker has no uv script block"
    remainder = text[start + len(marker) :]
    end = remainder.find("# ///\n")
    assert end >= 0, "the uv script block is unterminated"
    lines = [line.removeprefix("#").strip() for line in remainder[:end].splitlines()]
    return tomllib.loads("\n".join(lines))


def test_the_monitor_runs_only_on_a_schedule_and_dispatch() -> None:
    """One weekly off-peak cron and manual dispatch; nothing else."""
    triggers = _triggers(_workflow())
    assert set(triggers) == {"schedule", "workflow_dispatch"}, triggers
    schedule = triggers["schedule"]
    assert isinstance(schedule, list), schedule
    assert len(schedule) == 1, schedule
    cron = schedule[0].get("cron")
    assert isinstance(cron, str), cron
    minute, hour, day_of_month, month, day_of_week = cron.split()
    assert re.fullmatch(r"\d{1,2}", minute), cron
    assert re.fullmatch(r"\d{1,2}", hour), cron
    assert day_of_month == "*", cron
    assert month == "*", cron
    assert re.fullmatch(r"[0-6]", day_of_week), (
        f"a weekly cron names one weekday: {cron!r}"
    )
    assert int(hour) < 6, f"the weekly run must be off-peak: {cron!r}"


def test_the_monitor_is_not_reachable_from_a_pull_request() -> None:
    """No pull request can start the monitor, directly or through a call."""
    documents = _workflow_documents()
    assert WORKFLOW_NAME in documents, sorted(documents)
    assert WORKFLOW_NAME not in pull_request_closure(documents), sorted(
        pull_request_closure(documents)
    )


def test_a_pull_request_trigger_would_put_the_monitor_in_the_lane() -> None:
    """The closure sees the file, so the absence above is evidence."""
    documents = dict(_workflow_documents())
    monitor = dict(documents[WORKFLOW_NAME])
    monitor["on"] = {"pull_request": {}, "workflow_dispatch": {}}
    documents[WORKFLOW_NAME] = monitor
    assert WORKFLOW_NAME in pull_request_closure(documents)


def test_a_local_reusable_call_would_put_the_monitor_in_the_lane() -> None:
    """A pull-request workflow calling it would make it PR-reachable."""
    documents = dict(_workflow_documents())
    caller = parse_workflow(
        "on: pull_request\njobs:\n  call:\n"
        f"    uses: ./.github/workflows/{WORKFLOW_NAME}\n"
    )
    assert isinstance(caller, dict), caller
    documents["probe.yml"] = caller
    assert WORKFLOW_NAME in pull_request_closure(documents)


def test_the_monitor_requests_read_only_permissions() -> None:
    """The workflow, and its job, grant only ``contents: read``."""
    workflow = _workflow()
    assert workflow.get("permissions") == {"contents": "read"}, workflow.get(
        "permissions"
    )
    assert _job(workflow).get("permissions") is None, "the job must not override"


def test_the_monitor_uses_one_hosted_runner_with_a_bounded_timeout() -> None:
    """One GitHub-hosted job, and a timeout short enough to bound a hang."""
    job = _job(_workflow())
    assert job.get("runs-on") == HOSTED_RUNNER, job.get("runs-on")
    timeout = job.get("timeout-minutes")
    assert isinstance(timeout, int), timeout
    assert 0 < timeout <= MAXIMUM_TIMEOUT_MINUTES, timeout


def test_every_action_is_pinned_to_a_full_commit_sha() -> None:
    """A branch or tag can move; every `uses:` names a 40-character SHA."""
    for step in _steps(_job(_workflow())):
        uses = step.get("uses")
        if uses is None:
            continue
        assert isinstance(uses, str), uses
        assert SHA_PIN.fullmatch(uses), f"{uses!r} is not pinned to a full commit SHA"


def test_the_checkout_keeps_no_credentials() -> None:
    """The monitor needs no push access, so checkout persists no token."""
    checkouts = [
        step
        for step in _steps(_job(_workflow()))
        if str(step.get("uses", "")).startswith("actions/checkout@")
    ]
    assert len(checkouts) == 1, checkouts
    with_values = checkouts[0].get("with") or {}
    assert with_values.get("persist-credentials") is False, with_values


def test_the_monitor_needs_no_rust_toolchain_or_build() -> None:
    """No Rust setup, Cargo, rustup, or nextest profile appears."""
    text = WORKFLOW_PATH.read_text(encoding="utf-8")
    for word in FORBIDDEN_TEXT:
        assert word not in text, word


def test_the_only_command_is_the_checker_without_overrides() -> None:
    """The monitor runs the script with its own defaults, and nothing else."""
    runs = [
        str(step["run"]).strip() for step in _steps(_job(_workflow())) if "run" in step
    ]
    assert runs == ["scripts/check_clippy_nightly_gap.py"], runs
    assert not any("--clippy-url" in run for run in runs), runs
    assert not any("--toolchain" in run for run in runs), runs


def test_the_script_is_an_executable_uv_script() -> None:
    """The workflow invokes the file directly, so it must carry its runtime."""
    mode = stat.S_IMODE(SCRIPT.stat().st_mode)
    assert mode == 0o755, oct(mode)
    first_line = SCRIPT.read_text(encoding="utf-8").splitlines()[0]
    assert first_line == "#!/usr/bin/env -S uv run --script", first_line


def test_the_script_requires_python_3_13_or_newer() -> None:
    """The inline metadata declares a supported interpreter and Cyclopts."""
    metadata = _script_metadata()
    requirement = metadata.get("requires-python")
    assert isinstance(requirement, str), requirement
    match = re.fullmatch(r">=\s*(\d+)\.(\d+)", requirement)
    assert match is not None, requirement
    assert (int(match[1]), int(match[2])) >= (3, 13), requirement
    dependencies = metadata.get("dependencies")
    assert isinstance(dependencies, list), dependencies
    assert any(str(item).startswith("cyclopts") for item in dependencies), dependencies
