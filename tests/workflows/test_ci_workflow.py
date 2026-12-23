"""Validate CI workflow contracts for coverage, Linux, and Windows lanes.

This module treats `.github/workflows/ci.yml` as a behavioural contract rather
than a loose implementation detail. The tests ensure Linux remains the full
validation lane, Windows remains focused on compatibility and installer smoke
coverage, and shared workflow environment variables keep caching and warnings
policy consistent across all jobs.

The tests expect `WORKFLOW_PATH` to point at a readable GitHub Actions workflow
YAML file and return normal pytest pass/fail output. Run them directly with:

```sh
PYTHONPATH=. uv run pytest tests/workflows/test_ci_workflow.py
```

In CI, these checks are covered by the `linux-full` job's workflow-test gate.
"""

from __future__ import annotations

import tomllib
from collections.abc import Mapping
from pathlib import Path
from typing import Any

import pytest
from ruamel.yaml import YAML

WORKFLOW_PATH = Path(__file__).resolve().parents[2] / ".github/workflows/ci.yml"
UBICLOUD_LINUX_RUNNER = "ubicloud-standard-2-ubuntu-2404"


@pytest.fixture(scope="module")
def workflow() -> dict[str, Any]:
    """Load the CI workflow YAML and return it as a mapping."""
    parsed = YAML(typ="safe").load(WORKFLOW_PATH.read_text(encoding="utf-8"))
    match parsed:
        case dict() as workflow_mapping:
            return workflow_mapping
        case _:
            pytest.fail("CI workflow must parse to a mapping")


def _get_mapping_item(
    mapping: Mapping[str, Any],
    key: str,
    *,
    parent_name: str,
) -> dict[str, Any]:
    """Return a child mapping and fail with a targeted contract message."""
    match mapping.get(key):
        case dict() as child_mapping:
            return child_mapping
        case _:
            pytest.fail(f"{parent_name} must declare {key}")


def _step_names(job: Mapping[str, Any]) -> list[str]:
    """Return ordered workflow step names for the provided job mapping."""
    match job.get("steps"):
        case list() as steps:
            pass
        case _:
            pytest.fail("CI job must declare steps")

    names: list[str] = []
    for step in steps:
        match step:
            case {"name": str() as step_name}:
                names.append(step_name)
            case {"uses": str()}:
                pytest.fail("CI workflow steps must be named for contract tests")
            case _:
                pytest.fail("CI workflow step must be a mapping with a name")
    return names


def _assert_steps_in_order(
    step_names: list[str],
    required_steps: list[str],
    message: str,
) -> None:
    """Assert that the required workflow steps appear in order."""
    search_from = 0
    for required_step in required_steps:
        try:
            step_index = step_names.index(required_step, search_from)
        except ValueError:
            pytest.fail(message)
        search_from = step_index + 1






def _find_step(job: Mapping[str, Any], name: str) -> dict[str, Any]:
    """Return a named workflow step from the job mapping."""
    match job.get("steps"):
        case list() as steps:
            pass
        case _:
            pytest.fail("CI job must declare steps")

    for step in steps:
        match step:
            case {"name": str() as step_name} if step_name == name:
                return step
            case _:
                continue
    pytest.fail(f"CI job must include {name!r} step")


def test_ci_splits_linux_and_windows_jobs_by_purpose(
    workflow: Mapping[str, Any],
) -> None:
    """Ensure CI uses dedicated Linux and Windows jobs instead of a shared matrix."""
    jobs = _get_mapping_item(workflow, "jobs", parent_name="CI workflow")

    assert "build-test" not in jobs, (
        "CI workflow must no longer use the shared build-test matrix job"
    )

    linux_job = _get_mapping_item(jobs, "linux-full", parent_name="CI workflow jobs")
    windows_job = _get_mapping_item(
        jobs,
        "windows-compat",
        parent_name="CI workflow jobs",
    )

    assert linux_job.get("runs-on") == UBICLOUD_LINUX_RUNNER, (
        "linux-full must run on the reviewed Ubicloud Linux runner"
    )
    assert windows_job.get("runs-on") == "windows-latest", (
        "windows-compat must keep using the hosted Windows runner"
    )
    assert "strategy" not in linux_job, (
        "linux-full should be a purpose-built job, not a matrix include row"
    )
    assert "strategy" not in windows_job, (
        "windows-compat should be a purpose-built job, not a matrix include row"
    )


def test_ci_enables_sccache_and_debug_target_cache_scope(
    workflow: Mapping[str, Any],
) -> None:
    """Ensure the workflow enables sccache and narrows cache scope to debug builds."""
    env = _get_mapping_item(workflow, "env", parent_name="CI workflow")

    assert env.get("BUILD_PROFILE") == "debug", (
        "CI must set BUILD_PROFILE=debug so shared target caching does not "
        "expand to the entire target tree"
    )
    assert "SCCACHE_GHA_ENABLED" not in env, (
        "setup-rust, not the workflow, selects the sccache backend from the "
        "runner, and a workflow-level switch would override its choice"
    )
    assert "SCCACHE_BACKEND" not in env, (
        "the retired backend selector's switch must not return; setup-rust "
        "selects the backend from the runner"
    )
    assert str(env.get("LINUX_RUNNER_VCPUS")) == "2", (
        "CI must derive its concurrency bounds from the Ubicloud shape"
    )
    assert "RUSTC_WRAPPER" not in env, (
        "the shared Rust setup action exports the wrapper as the absolute path "
        "of the sccache it installed; a workflow-level value makes it stand "
        "aside and leaves the lane on whichever sccache is on PATH"
    )
    assert str(env.get("CARGO_INCREMENTAL")) == "0", (
        "CI must disable incremental Cargo builds when relying on sccache"
    )
    assert env.get("RUSTFLAGS") == "-D warnings", (
        "CI must treat all Rust compiler warnings as errors via RUSTFLAGS"
    )
    assert env.get("RUSTDOCFLAGS") == "-D warnings", (
        "CI must treat all rustdoc warnings as errors via RUSTDOCFLAGS"
    )


def _assert_pinned_checkout(job: Mapping[str, Any], job_name: str) -> None:
    """Assert a validation job pins the approved checkout action without creds."""
    checkout_step = _find_step(job, "Checkout")
    assert checkout_step.get("uses") == (
        "actions/checkout@9c091bb21b7c1c1d1991bb908d89e4e9dddfe3e0"
    ), f"{job_name} must use the repository-approved pinned checkout action"
    assert checkout_step.get("with", {}).get("persist-credentials") is False, (
        f"{job_name} must not retain checkout credentials"
    )


def test_validation_jobs_pin_the_checkout_action(
    workflow: Mapping[str, Any],
) -> None:
    """linux-full and windows-compat both pin the approved checkout action."""
    jobs = _get_mapping_item(workflow, "jobs", parent_name="CI workflow")
    for job_name in ("linux-full", "windows-compat"):
        job = _get_mapping_item(jobs, job_name, parent_name="CI workflow jobs")
        _assert_pinned_checkout(job, job_name)


def test_linux_full_keeps_the_full_linux_validation_stack(
    workflow: Mapping[str, Any],
) -> None:
    """Ensure Linux remains the single lane for Linux-shaped validation work."""
    jobs = _get_mapping_item(workflow, "jobs", parent_name="CI workflow")
    linux_job = _get_mapping_item(jobs, "linux-full", parent_name="CI workflow jobs")

    _assert_steps_in_order(
        _step_names(linux_job),
        [
            "Check formatting",
            "Setup uv",
            "Install Nixie",
            "Enforce en-GB-oxendict spelling",
            "Nixie",
            "Markdown lint",
            "Install Whitaker",
            "Lint",
            "Package the root CLI",
            "Publish dry run",
        ],
        (
            "linux-full must remain the only CI lane that runs format, Mermaid, "
            "Nixie, Markdown lint, Whitaker installation, the lint gate, root "
            "packaging, and "
            "publish-check"
        ),
    )
    assert _find_step(linux_job, "Package the root CLI").get("run") == (
        "make package-root-cli"
    ), "linux-full must package the root CLI before the publish dry run"
    assert _find_step(linux_job, "Publish dry run").get("run") == (
        'make publish-check PUBLISH_PACKAGES="whitaker-common whitaker-installer"'
    ), "linux-full must publish-check the release crates on Linux only"

    # The shared `install-nixie` action now owns Merman's checksum-verified
    # download; `ubicloud_tool_provenance_test.py` pins the installer contract.
    assert not any(name == "Install Merman CLI" for name in _step_names(linux_job)), (
        "Merman setup belongs to the shared install-nixie action"
    )
    assert (
        _find_step(linux_job, "Enforce en-GB-oxendict spelling").get("run")
        == "make spelling"
    ), "linux-full must run the spelling gate"
    assert (
        _find_step(linux_job, "Setup uv").get("with", {}).get("version") == "0.11.19"
    ), "linux-full must use the tested uv version"
    # The estate baseline moved per-directory exclusions into
    # `.markdownlint-cli2.jsonc`, so CI hands the action every Markdown file.
    markdown_globs = (
        _find_step(linux_job, "Markdown lint")
        .get("with", {})
        .get(
            "globs",
        )
    )
    assert markdown_globs == "**/*.md", (
        "Markdown lint must scan every tracked Markdown file; exclusions belong "
        "to .markdownlint-cli2.jsonc"
    )


def test_linux_full_runs_the_installer_msrv_check(
    workflow: Mapping[str, Any],
) -> None:
    """Ensure Linux checks the locked installer build under its declared MSRV."""
    jobs = _get_mapping_item(workflow, "jobs", parent_name="CI workflow")
    linux_job = _get_mapping_item(jobs, "linux-full", parent_name="CI workflow jobs")

    _assert_steps_in_order(
        _step_names(linux_job),
        ["Setup Rust for installer MSRV", "Installer MSRV check"],
        "linux-full must check the installer's declared MSRV",
    )
    msrv_setup = _find_step(linux_job, "Setup Rust for installer MSRV")
    assert msrv_setup.get("uses") == (
        "dtolnay/rust-toolchain@683b588c487a69d01f6c6ddf40f036ff682cc2c8"
    ), "linux-full must pin the installer MSRV toolchain action"
    declared = tomllib.loads(
        (WORKFLOW_PATH.parents[2] / "installer" / "Cargo.toml").read_text(
            encoding="utf-8"
        )
    )["package"]["rust-version"]
    assert msrv_setup.get("with", {}).get("toolchain") == f"{declared}.0", (
        "linux-full must install the installer's declared MSRV (rust-version)"
    )
    assert _find_step(linux_job, "Installer MSRV check").get("run") == (
        "make installer-msrv-check"
    ), "linux-full must run the locked installer MSRV check"


def test_windows_compat_stays_limited_to_windows_compatibility_checks(
    workflow: Mapping[str, Any],
) -> None:
    """Ensure Windows validates installer behaviour without Linux-only work."""
    jobs = _get_mapping_item(workflow, "jobs", parent_name="CI workflow")
    windows_job = _get_mapping_item(
        jobs,
        "windows-compat",
        parent_name="CI workflow jobs",
    )
    defaults = windows_job.get("defaults", {})
    if defaults.get("run", {}).get("shell") != "bash":
        pytest.fail("windows-compat must keep using Bash for POSIX make targets")

    step_names = _step_names(windows_job)
    _assert_steps_in_order(
        step_names,
        [
            "Setup Rust",
            "Install cargo-nextest",
            "Fetch dependencies and warm Dylint driver",
            "Test",
            "Installer smoke test",
            "Installer release dry run",
            "Record sccache effectiveness",
            "Upload sccache statistics",
        ],
        (
            "windows-compat must stay focused on Rust tests, installer smoke "
            "coverage, installer release validation, and cache diagnostics"
        ),
    )

    linux_only_steps = {
        "Check formatting",
        "Setup uv",
        "Install Merman CLI",
        "Install Nixie",
        "Enforce en-GB-oxendict spelling",
        "Nixie",
        "Markdown lint",
        "Lint",
        "Package the root CLI",
        "Publish dry run",
    }
    assert linux_only_steps.isdisjoint(step_names), (
        "windows-compat must not duplicate Linux-only validation work"
    )

    assert (
        _find_step(windows_job, "Test").get("run") == "make test NEXTEST_PROFILE=ci"
    ), "windows-compat must run the full CI test profile on Windows"
    assert (
        _find_step(windows_job, "Fetch dependencies and warm Dylint driver").get("run")
        == "make fetch"
    ), "windows-compat must prepare before the test command"
    assert _find_step(windows_job, "Installer smoke test").get("run") == (
        "make install-smoke"
    ), "windows-compat must install and execute the packaged installer"
    assert _find_step(windows_job, "Installer release dry run").get("run") == (
        "make release-installer-dry-run"
    ), "windows-compat must validate the host-platform installer release path"
