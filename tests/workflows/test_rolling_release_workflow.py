"""Validate the rolling release workflow with contract and smoke checks.

This module provides two complementary checks for
`.github/workflows/rolling-release.yml`:

1. A fast contract test that ensures every crate listed in `LINT_CRATES` is a
   real workspace package.
2. An opt-in black-box smoke test that runs the `build-lints` job with `act`.

The smoke test is intentionally gated behind `ACT_WORKFLOW_TESTS=1` because it
depends on a container runtime and can take several minutes.

Examples
--------
Run the contract check:
`python3 -m pytest tests/workflows/test_rolling_release_workflow.py -k lint`

Run the `act` smoke test with `ACT_WORKFLOW_TESTS=1` and pytest:
`python3 -m pytest tests/workflows/test_rolling_release_workflow.py`
"""

from __future__ import annotations

import os
import shlex
from pathlib import Path

import pytest

from tests.workflows.rolling_release_workflow_test_support import (
    _find_step_by_name,
    _get_job_dict,
    _get_needs_list,
    _github_expression_compares_operand_to_false,
    _github_expression_mentions_operand,
    _github_expression_negates_operand,
    _github_expression_value,
    _load_workflow_mapping,
)
from tests.workflows.act_runtime import (
    run_act_build_lints,
    workflow_runtime_is_ready,
)
from tests.workflows.workflow_test_helpers import (
    install_components_script,
    lint_crates_from_resolution_constants,
    lint_crates_from_workflow,
    package_binary_target_names,
    workspace_package_names,
)


def test_lint_crates_are_workspace_packages() -> None:
    """Ensure `LINT_CRATES` only references real workspace packages."""
    lint_crates = lint_crates_from_workflow()
    workspace_packages = workspace_package_names()
    missing = sorted(set(lint_crates) - workspace_packages)
    assert not missing, (
        "rolling-release workflow includes non-workspace lint crates: "
        + ", ".join(missing)
    )


def test_workflow_lint_crates_match_installer_constants() -> None:
    """Ensure workflow crate list matches installer canonical constants."""
    workflow_crates = lint_crates_from_workflow()
    canonical_crates = lint_crates_from_resolution_constants()
    # Ordering is part of this contract: both definitions should evolve in lock-step
    # for deterministic build logs and packaging expectations.
    assert workflow_crates == canonical_crates, (
        "rolling-release workflow LINT_CRATES drifted from installer constants:\n"
        f"workflow={workflow_crates}\n"
        f"installer={canonical_crates}"
    )


def test_installer_packaging_bins_match_release_workflow_contract() -> None:
    """Ensure workflow-invoked packaging helpers are real Cargo bin targets."""
    binary_targets = package_binary_target_names("whitaker-installer")

    assert "whitaker-installer" in binary_targets, (
        "installer package must expose primary whitaker-installer binary target "
        "to satisfy release workflow contract"
    )
    assert "whitaker-package-lints" in binary_targets, (
        "rolling-release workflow builds --bin whitaker-package-lints, but the "
        "installer package does not declare that binary target"
    )
    assert "whitaker-package-installer" in binary_targets, (
        "release workflow builds --bin whitaker-package-installer, but the "
        "installer package does not declare that binary target"
    )
    assert "whitaker-package-dependency-binary" in binary_targets, (
        "release and rolling-release workflows build --bin "
        "whitaker-package-dependency-binary, but the installer package does "
        "not declare that binary target"
    )
    assert "package_lints" not in binary_targets, (
        "installer packaging bins must use the workflow-facing target name, "
        "not the source filename-derived fallback"
    )
    assert "package_installer_bin" not in binary_targets, (
        "installer packaging bins must use the workflow-facing target name, "
        "not the source filename-derived fallback"
    )


def test_install_components_script_missing_step_raises() -> None:
    """Ensure helper fails when workflow lacks install-components step."""
    workflow_text = """name: Rolling Release
jobs:
  build-lints:
    steps:
      - name: Checkout
        uses: actions/checkout@v5
      - name: Install pinned toolchain (renamed)
        run: echo \"noop\"
"""
    with pytest.raises(
        AssertionError,
        match="missing the install-components run step",
    ):
        install_components_script(workflow_text)


def test_install_components_uses_only_matrix_target_rustc_dev(
    workflow_text: str,
) -> None:
    """Ensure install step avoids conflicting dual-target rustc-dev installs."""
    run_script = install_components_script(workflow_text)
    expected_target = "${{ matrix.target }}"
    install_lines = [
        line.strip()
        for line in run_script.splitlines()
        if line.strip().startswith("rustup component add")
    ]
    parsed_commands = []
    for line in install_lines:
        cleaned_line = line.rstrip()
        if cleaned_line.endswith("\\"):
            cleaned_line = cleaned_line[:-1].rstrip()
        parsed_commands.append(shlex.split(cleaned_line))

    rustc_dev_commands = [
        command for command in parsed_commands if "rustc-dev" in command
    ]
    assert len(rustc_dev_commands) == 1, (
        "install step must contain exactly one rustc-dev rustup install command"
    )

    rustc_dev_command = rustc_dev_commands[0]
    assert "--target" in rustc_dev_command, (
        "rustc-dev install command must include --target"
    )
    target_flag_index = rustc_dev_command.index("--target")
    assert target_flag_index + 1 < len(rustc_dev_command), (
        "rustc-dev install command must include a target value"
    )
    assert rustc_dev_command[target_flag_index + 1] == expected_target, (
        "rustc-dev install command must target the matrix target"
    )
    assert "llvm-tools-preview" in rustc_dev_command, (
        "rustc-dev install command must include llvm-tools-preview in the same command"
    )
    rust_src_commands = [
        command for command in parsed_commands if "rust-src" in command
    ]
    assert not rust_src_commands, (
        "install step must not install rust-src because it conflicts with "
        "targeted rustc-dev payloads on some runners"
    )


def test_publish_job_runs_even_if_build_lints_fails(workflow_text: str) -> None:
    """Ensure publish job still runs when some build-lints matrix legs fail."""
    workflow_mapping = _load_workflow_mapping(workflow_text)
    jobs = _get_job_dict(workflow_mapping, "jobs")
    publish_job = _get_job_dict(jobs, "publish")
    needs_list = _get_needs_list(publish_job)

    assert "build-lints" in needs_list, "publish job must depend on build-lints"
    assert _github_expression_value(publish_job.get("if")) == "always()", (
        "publish job must run even when build-lints has failing matrix legs"
    )

    download_step = _find_step_by_name(
        publish_job.get("steps"), "Download all artefacts"
    )
    if download_step is None:
        pytest.fail("publish job must download build artefacts before publish checks")
    assert download_step.get("continue-on-error") is True, (
        "download step must continue on error so zero-artefact runs can fall "
        "through to has_assets=false"
    )


def _assert_step_guard_gated_on_assets_and_recovery(
    steps: list,
    step_name: str,
    action: str,
) -> None:
    """Assert publication needs assets and a successful recovery preflight."""
    step = _find_step_by_name(steps, step_name)
    assert step is not None, (
        f"publish job must include {step_name!r} before rolling release {action}"
    )

    guard = _github_expression_value(step.get("if"))
    assert _github_expression_mentions_operand(
        guard,
        "steps.assets.outputs.has_assets",
    ), (
        f"rolling release {action} must be gated on collected assets, so "
        "successful dependency archives still publish when other matrix legs "
        "fail"
    )
    assert not _github_expression_negates_operand(
        guard,
        "steps.assets.outputs.has_assets",
    ), (
        f"rolling release {action} must treat has_assets as a positive guard, "
        "not a negated condition"
    )
    assert not _github_expression_compares_operand_to_false(
        guard,
        "steps.assets.outputs.has_assets",
    ), f"rolling release {action} must not compare has_assets to false"
    assert _github_expression_mentions_operand(
        guard,
        "steps.forced_rebuild.outcome",
    ), f"rolling release {action} must require the recovery preflight"
    assert not _github_expression_mentions_operand(
        guard,
        "needs.build-dependency-binaries.result",
    ), (
        f"rolling release {action} must not be gated on dependency build "
        "results, so successful dependency archives still publish when other "
        "matrix legs fail"
    )


def test_publish_release_does_not_require_full_dependency_matrix_success(
    workflow_text: str,
) -> None:
    """Ensure publish step releases partial dependency artefacts."""
    workflow_mapping = _load_workflow_mapping(workflow_text)
    jobs = _get_job_dict(workflow_mapping, "jobs")
    publish_job = _get_job_dict(jobs, "publish")
    needs_list = _get_needs_list(publish_job)

    assert "build-dependency-binaries" in needs_list, (
        "publish job must still depend on build-dependency-binaries so release "
        "publication waits for all successful dependency artefacts to be "
        "collected"
    )
    _assert_step_guard_gated_on_assets_and_recovery(
        publish_job.get("steps"),
        "Republish the rolling release in place",
        "republish",
    )


def test_the_publish_step_never_destroys_the_release(
    workflow_text: str,
) -> None:
    """Republishing must not empty the tag, and must not restore to re-upload.

    The workflow used to delete the release with `--cleanup-tag` and recreate
    it, which left the tag absent for the whole republish, and it downloaded
    the previous release's dependency archives so it could upload them again.
    Both are gone: the archives stay published when they are unchanged, and
    the release is updated in place. The commands are asserted rather than the
    step names, because a step renamed around a `gh release delete` would pass
    a name check while reopening the gap.
    """
    workflow_mapping = _load_workflow_mapping(workflow_text)
    jobs = _get_job_dict(workflow_mapping, "jobs")
    publish_job = _get_job_dict(jobs, "publish")
    steps = publish_job.get("steps")
    assert isinstance(steps, list), "publish job must declare steps"
    scripts = " ".join(
        str(step.get("run", "")) for step in steps if isinstance(step, dict)
    )

    assert "gh release delete " not in scripts, (
        "deleting the release empties the rolling tag for the whole republish"
    )
    assert "--cleanup-tag" not in scripts, (
        "removing the tag fails every consumer resolving it, not only those "
        "fetching an asset"
    )
    assert "gh release download rolling" not in scripts, (
        "downloading published dependency archives in order to upload them "
        "again replaces assets that never changed"
    )
    assert "scripts/publish-rolling-release.sh" in scripts, (
        "the publish job must delegate to the in-place republish script, whose "
        "own contract tests cover the ordering"
    )


def test_the_publish_step_requires_assets_and_recovery_gate(workflow_text: str) -> None:
    """Republishing needs assets and the forced-recovery preflight."""
    workflow_mapping = _load_workflow_mapping(workflow_text)
    jobs = _get_job_dict(workflow_mapping, "jobs")
    publish_job = _get_job_dict(jobs, "publish")
    _assert_step_guard_gated_on_assets_and_recovery(
        publish_job.get("steps"), "Republish the rolling release in place", "republish"
    )


@pytest.mark.skipif(
    os.getenv("ACT_WORKFLOW_TESTS") != "1",
    reason="set ACT_WORKFLOW_TESTS=1 to run act workflow smoke tests",
)
def test_build_lints_job_succeeds_under_act(tmp_path: Path) -> None:
    """Verify the `build-lints` job succeeds under `act`.

    The smoke test selects the real x86_64 Linux leg, whose `setup-rust` step
    requires Ubicloud's sccache proxy. A local `act` run provides only local
    disk, and the action deliberately fails rather than fall back, so that
    environment is reported as a skip instead of a vacuous pass.

    Parameters
    ----------
    tmp_path
        Pytest-provided temporary path used for artefact output.
    """
    if not workflow_runtime_is_ready():
        pytest.fail(
            "ACT_WORKFLOW_TESTS=1 was set but act runtime is unavailable or "
            "cannot reach the container socket"
        )

    artefact_dir = tmp_path / "act-artefacts"
    code, logs = run_act_build_lints(artefact_dir=artefact_dir)
    if "expect-cache is ubicloud" in logs:
        pytest.skip(
            "act runs the declared Ubicloud leg with local disk for sccache; "
            "setup-rust refuses that backend by design"
        )
    assert code == 0, f"act build-lints job failed:\n{logs}"
    assert "cannot specify features for packages outside of workspace" not in logs, (
        "Unexpected error message found in logs: "
        "cannot specify features for packages outside of workspace\n"
        f"{logs}"
    )
    assert any(path.is_file() for path in artefact_dir.rglob("*")), (
        "act did not export any artefact files"
    )
