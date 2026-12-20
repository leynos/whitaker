"""Contract for fail-closed release build matrices before publication.

If either build matrix fails, ``release-compatibility`` must fail
explicitly and ``publish`` must not run, because a partial set of archives
must never reach a release. These tests read the checked-in workflows as
data and assert that guard stays wired.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import os
import subprocess
import typing as typ
from pathlib import Path

import pytest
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
    assert "needs.build-installer.result" in script, (
        "the guard must inspect the installer producer result"
    )
    assert "needs.build-dependency-binaries.result" in script, (
        "the guard must inspect the dependency producer result"
    )
    assert "exit 1" in script, "the guard must exit non-zero on a failed producer"
    all_runs = "\n".join(str(step.get("run", "")) for step in steps if "run" in step)
    assert "No x86_64 Linux artefacts were produced" not in all_runs, (
        "compatibility must not silently skip a missing x86_64 set"
    )

    publish_condition = str(_job("publish").get("if", ""))
    for producer in ("build-installer", "build-dependency-binaries"):
        assert f"needs.{producer}.result == 'success'" in publish_condition, (
            f"publish must require {producer} to succeed"
        )
    assert "needs.release-compatibility.result == 'success'" in publish_condition, (
        "publish must require compatibility to succeed"
    )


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
    assert "scripts/release_assets.py check-complete dist" in script, (
        "publish must run the release-set completeness check"
    )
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


def _named_step(
    job: str, name: str, workflow: str = "release.yml"
) -> dict[str, typ.Any]:
    """Return one named step from a workflow job."""
    steps = _job(job, workflow).get("steps") or []
    step = next((item for item in steps if item.get("name") == name), None)
    assert step is not None, f"{job} is missing the step {name!r}"
    return step


def _run_shell(
    script: str,
    *,
    env: dict[str, str] | None = None,
    cwd: Path | None = None,
) -> subprocess.CompletedProcess[str]:
    """Execute a workflow shell script with bash and return its result."""
    return subprocess.run(
        ["bash", "-c", script],
        check=False,
        capture_output=True,
        text=True,
        env=env,
        cwd=cwd,
    )


def _guard_stubs(tmp_path: Path, version: str) -> Path:
    """Write cargo and jq stubs for the version guard and return the bin dir."""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir(parents=True, exist_ok=True)
    cargo = bin_dir / "cargo"
    cargo.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    cargo.chmod(0o755)
    jq = bin_dir / "jq"
    jq.write_text(f"#!/bin/sh\necho '{version}'\n", encoding="utf-8")
    jq.chmod(0o755)
    return bin_dir


def _guard_env(bin_dir: Path, tag: str, github_output: Path) -> dict[str, str]:
    """Return an environment carrying the tag and stubbed tools."""
    return {
        **os.environ,
        "RELEASE_TAG": tag,
        "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}",
        "GITHUB_OUTPUT": str(github_output),
    }


@pytest.mark.parametrize(
    ("installer", "dependency", "expected_code"),
    [
        pytest.param("success", "success", 0, id="both-succeed"),
        pytest.param("failure", "success", 1, id="installer-fails"),
        pytest.param("success", "failure", 1, id="dependency-fails"),
        pytest.param("failure", "failure", 1, id="both-fail"),
    ],
)
def test_producer_guard_uses_both_matrix_results(
    installer: str, dependency: str, expected_code: int
) -> None:
    """The guard fails unless both producer matrices succeeded."""
    step = _named_step("release-compatibility", "Require successful build matrices")
    script = str(step.get("run", ""))
    rendered = script.replace("${{ needs.build-installer.result }}", installer).replace(
        "${{ needs.build-dependency-binaries.result }}", dependency
    )
    assert "${{" not in rendered, "all expressions must be substituted before execution"
    completed = _run_shell(rendered)
    assert completed.returncode == expected_code, (
        f"producer guard should exit {expected_code} for {installer}/{dependency}; "
        f"stdout: {completed.stdout}\nstderr: {completed.stderr}"
    )
    combined = completed.stdout + completed.stderr
    if expected_code:
        assert "refusing to publish a partial release" in combined, (
            "a failed producer must produce the partial-release refusal"
        )
    else:
        assert "refusing to publish a partial release" not in combined, (
            "successful producers must not trigger the refusal"
        )


def test_build_leg_tag_and_build_metadata_guards_execute(tmp_path: Path) -> None:
    """The build-leg version guard rejects bad tags and accepts a valid one."""
    version_step = _named_step("build-installer", "Read version from Cargo.toml")
    script = str(version_step.get("run", ""))
    output = tmp_path / "github-output"

    unprefixed = _run_shell(
        script,
        env=_guard_env(_guard_stubs(tmp_path / "unprefixed", "0.4.0"), "0.4.0", output),
    )
    assert unprefixed.returncode != 0, "an unprefixed tag must be rejected"
    assert "must start with 'v'" in unprefixed.stdout + unprefixed.stderr, (
        "the tag guard must explain the required v prefix"
    )

    metadata_dir = _guard_stubs(tmp_path / "metadata", "0.4.0+b.5")
    metadata = _run_shell(
        script,
        env=_guard_env(metadata_dir, "v0.4.0+b.5", output),
    )
    assert metadata.returncode != 0, "a build-metadata version must be rejected"
    assert "build metadata" in metadata.stdout + metadata.stderr, (
        "the guard must name SemVer build metadata"
    )

    valid_dir = _guard_stubs(tmp_path / "valid", "0.4.0")
    valid_output = tmp_path / "valid-output"
    valid = _run_shell(
        script,
        env=_guard_env(valid_dir, "v0.4.0", valid_output),
    )
    assert valid.returncode == 0, (
        f"a valid tag must pass; stdout: {valid.stdout}\nstderr: {valid.stderr}"
    )
    assert "version=0.4.0" in valid_output.read_text(encoding="utf-8"), (
        "the version guard must publish the parsed version to GITHUB_OUTPUT"
    )


def test_publish_tag_check_executes_tag_and_build_metadata_guards(
    tmp_path: Path,
) -> None:
    """The publish tag check rejects bad tags and accepts a matching version."""
    script = str(
        _named_step("publish", "Verify tag matches every crate version").get("run", "")
    )
    output = tmp_path / "github-output"
    stubs = _guard_stubs(tmp_path / "stubs", "0.4.0")

    unprefixed = _run_shell(
        script,
        env=_guard_env(stubs, "0.4.0", output),
    )
    assert unprefixed.returncode != 0, "an unprefixed tag must be rejected"
    assert "must start with 'v'" in unprefixed.stdout + unprefixed.stderr, (
        "the publish guard must explain the required v prefix"
    )

    metadata = _run_shell(
        script,
        env=_guard_env(stubs, "v0.4.0+b.5", output),
    )
    assert metadata.returncode != 0, "a build-metadata tag must be rejected"
    assert "build metadata" in metadata.stdout + metadata.stderr, (
        "the publish guard must name SemVer build metadata"
    )

    valid = _run_shell(
        script,
        env=_guard_env(stubs, "v0.4.0", output),
    )
    assert valid.returncode == 0, (
        f"a matching tag must pass; stdout: {valid.stdout}\nstderr: {valid.stderr}"
    )


def test_local_binstall_job_rejects_a_build_metadata_version(tmp_path: Path) -> None:
    """The local binstall packaging step refuses a '+' workspace version."""
    script = str(
        _named_step(
            "verify-binstall-local",
            "Package both archives for every supported target",
            "verify-binstall.yml",
        ).get("run", "")
    )
    scripts_dir = tmp_path / "scripts"
    scripts_dir.mkdir()
    version_script = scripts_dir / "release_assets.py"
    version_script.write_text(
        "#!/bin/sh\nprintf 'version=0.4.0+b.5\\n'\n", encoding="utf-8"
    )
    version_script.chmod(0o755)
    completed = _run_shell(
        script,
        env={**os.environ, "GITHUB_OUTPUT": str(tmp_path / "github-output")},
        cwd=tmp_path,
    )
    assert completed.returncode != 0, (
        "the local packaging step must reject a build-metadata version"
    )
    assert "build metadata" in completed.stdout + completed.stderr, (
        "the local guard must name SemVer build metadata"
    )
