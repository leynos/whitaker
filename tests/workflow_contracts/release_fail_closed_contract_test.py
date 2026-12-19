"""Contract for fail-closed release build matrices before publication.

If either build matrix fails, ``release-compatibility`` must fail
explicitly and ``publish`` must not run, because a partial set of archives
must never reach a release. These tests read the checked-in workflows as
data and assert that guard stays wired.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

from ubicloud_workflow_support import load_workflow


def _job(name: str, workflow: str = "release.yml") -> dict[str, typ.Any]:
    """Return one job mapping, failing when it is absent."""
    jobs = load_workflow(workflow).get("jobs") or {}
    assert name in jobs, f"{workflow} has no {name} job"
    return jobs[name]


def test_failed_build_matrix_blocks_compatibility_and_publication() -> None:
    """A failed producer fails compatibility, and publish requires both producers."""
    compatibility = _job("release-compatibility")
    steps = compatibility.get("steps") or []
    guard = next(
        (
            step
            for step in steps
            if step.get("name") == "Require successful build matrices"
        ),
        None,
    )
    assert guard is not None, (
        "release-compatibility must check both build matrices explicitly"
    )
    script = str(guard.get("run", ""))
    assert "needs.build-installer.result" in script
    assert "needs.build-dependency-binaries.result" in script
    assert "exit 1" in script
    all_runs = "\n".join(str(step.get("run", "")) for step in steps if "run" in step)
    assert "No x86_64 Linux artefacts were produced" not in all_runs, (
        "compatibility must not silently skip a missing x86_64 set"
    )

    publish_condition = str(_job("publish").get("if", ""))
    for producer in ("build-installer", "build-dependency-binaries"):
        assert f"needs.{producer}.result == 'success'" in publish_condition, (
            f"publish must require {producer} to succeed"
        )
    assert "needs.release-compatibility.result == 'success'" in publish_condition


def test_compatibility_steps_fail_when_a_producer_failed() -> None:
    """The guard sits before checkout and the compatibility steps."""
    steps = _job("release-compatibility").get("steps") or []
    names = [str(step.get("name", "")) for step in steps]
    guard_index = names.index("Require successful build matrices")
    assert guard_index == 0, "the guard must run before any checkout or download"
    guard = str(steps[guard_index].get("run", ""))
    assert "exit 1" in guard, "the guard must fail closed, not warn"
