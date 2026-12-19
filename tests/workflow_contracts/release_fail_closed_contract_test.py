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


def test_publish_downloads_fail_closed_and_completeness_requires_all_targets() -> None:
    """A missing download fails publish, and completeness checks all five targets."""
    steps = _job("publish").get("steps") or []
    for name in ("Download all artefacts", "Download dependency artefacts"):
        step = next((item for item in steps if item.get("name") == name), None)
        assert step is not None, f"publish is missing the step {name!r}"
        assert "continue-on-error" not in step, (
            f"{name} must fail rather than tolerate a missing producer artefact"
        )
    check = next(
        (
            item
            for item in steps
            if item.get("name") == "Verify the release set is complete"
        ),
        None,
    )
    assert check is not None, "publish must verify the release set is complete"
    script = str(check.get("run", ""))
    assert "scripts/release_assets.py check-complete dist" in script
    assert "--host-target" not in script, (
        "publication must require every supported target, not the dry run's host"
    )


def test_build_leg_requires_a_v_prefixed_tag() -> None:
    """An unprefixed dispatch tag is rejected before the build matrix runs."""
    installer_steps = _job("build-installer").get("steps") or []
    version_step = next(
        (
            step
            for step in installer_steps
            if step.get("name") == "Read version from Cargo.toml"
        ),
        None,
    )
    assert version_step is not None, "build-installer must read the workspace version"
    script = str(version_step.get("run", ""))
    assert 'if [[ "$RELEASE_TAG" != v* ]]; then' in script, (
        "the build leg must require a v-prefixed tag before building"
    )
    assert "must start with 'v'" in script, (
        "the build leg's tag rejection must explain the required prefix"
    )


def test_release_boundaries_reject_build_metadata_versions() -> None:
    """The build leg, publish tag check, and local check reject '+' versions."""
    installer_steps = _job("build-installer").get("steps") or []
    version_step = next(
        (
            step
            for step in installer_steps
            if step.get("name") == "Read version from Cargo.toml"
        ),
        None,
    )
    assert version_step is not None, "build-installer must read the workspace version"
    assert "build metadata" in str(version_step.get("run", "")), (
        "the build leg must reject SemVer build metadata before packaging"
    )
    publish_steps = _job("publish").get("steps") or []
    tag_step = next(
        (
            step
            for step in publish_steps
            if step.get("name") == "Verify tag matches every crate version"
        ),
        None,
    )
    assert tag_step is not None, "publish must check the tag against the crates"
    assert "build metadata" in str(tag_step.get("run", "")), (
        "the publish tag check must reject SemVer build metadata"
    )
    local_scripts = "\n".join(
        str(step.get("run", ""))
        for step in (
            _job("verify-binstall-local", "verify-binstall.yml").get("steps") or []
        )
    )
    assert "build metadata" in local_scripts, (
        "the local binstall job must reject a build-metadata workspace version"
    )
