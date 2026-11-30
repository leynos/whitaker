"""Shared helper utilities for rolling-release workflow tests.

This module centralizes the workflow parsing, Cargo-metadata and lint-crate
helpers. The `act` execution helpers live in ``act_runtime`` so each module
stays inside the repository's file-size limit.

Typical usage:
Tests import these helpers to read the workflow's crate list, compare it with
Cargo metadata, and inspect the install-components step.

Examples
--------
>>> from tests.workflows.workflow_test_helpers import _normalize_lint_crates_value
>>> _normalize_lint_crates_value("alpha  beta")
['alpha', 'beta']
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess

from ruamel.yaml import YAML

from tests.workflows.workflow_paths import (
    REPO_ROOT,
    RESOLUTION_PATH,
    WORKFLOW_PATH,
)

CARGO_METADATA_TIMEOUT_SECONDS = 30


def _cargo_metadata() -> dict[str, object]:
    """Return parsed workspace metadata from `cargo metadata --no-deps`."""
    cargo_executable = shutil.which("cargo")
    assert cargo_executable is not None, "cargo executable must be available in PATH"

    completed = subprocess.run(  # noqa: S603  # FIXME: https://github.com/leynos/whitaker/issues/101 uses trusted test-only tool
        [cargo_executable, "metadata", "--format-version", "1", "--no-deps"],
        cwd=REPO_ROOT,
        check=False,
        capture_output=True,
        text=True,
        timeout=CARGO_METADATA_TIMEOUT_SECONDS,
    )
    assert completed.returncode == 0, (
        f"cargo metadata failed while resolving workspace metadata:\n{completed.stderr}"
    )

    metadata = json.loads(completed.stdout)
    assert isinstance(metadata, dict), "cargo metadata must return a JSON object"
    return metadata


def _workspace_package_metadata(package_name: str) -> dict[str, object]:
    """Return Cargo metadata for a named workspace package."""
    metadata = _cargo_metadata()
    packages = metadata.get("packages")
    assert isinstance(packages, list), "cargo metadata must include a packages list"

    package = next(
        (
            package
            for package in packages
            if isinstance(package, dict) and package.get("name") == package_name
        ),
        None,
    )
    assert package is not None, f"workspace package '{package_name}' is missing"
    return package


def _find_lint_crates_value(parsed: dict[str, object]) -> str | list[str] | None:
    """Return the raw `LINT_CRATES` value from workflow or build-lints env."""
    workflow_env = None
    jobs = None
    match parsed:
        case {"env": workflow_env_candidate, "jobs": jobs_candidate}:
            workflow_env = workflow_env_candidate
            jobs = jobs_candidate
        case {"env": workflow_env_candidate}:
            workflow_env = workflow_env_candidate
        case {"jobs": jobs_candidate}:
            jobs = jobs_candidate
        case _:
            return None

    build_lints = None
    match jobs:
        case {"build-lints": build_lints_candidate}:
            build_lints = build_lints_candidate

    build_lints_env = None
    match build_lints:
        case {"env": build_lints_env_candidate}:
            build_lints_env = build_lints_env_candidate

    for env in (workflow_env, build_lints_env):
        match env:
            case {"LINT_CRATES": lint_value} if lint_value is not None:
                return lint_value
            case _:
                continue

    return None


def _normalize_lint_crates_value(lint_value: str | list[str] | None) -> list[str]:
    """Normalize a raw `LINT_CRATES` value into a list of crate names."""
    match lint_value:
        case list() as crates:
            return [str(crate).strip() for crate in crates if str(crate).strip()]
        case str() as crates:
            return [crate for crate in crates.split() if crate]
        case None:
            return []
        case _:
            return [crate for crate in str(lint_value).split() if crate]


def _extract_lint_crates_from_text(workflow_text: str) -> list[str]:
    """Return the list of crate names from workflow text."""
    yaml = YAML()
    parsed = yaml.load(workflow_text)
    match parsed:
        case dict():
            parsed_dict = parsed
        case _:
            parsed_dict = {}
    lint_value = _find_lint_crates_value(parsed_dict)

    assert lint_value is not None, (
        f"{WORKFLOW_PATH} is missing a LINT_CRATES declaration"
    )

    return _normalize_lint_crates_value(lint_value)


def install_components_script(workflow_text: str) -> str:
    """Return the run script for the install-components workflow step.

    Parameters
    ----------
    workflow_text : str
        Raw YAML text for the rolling-release workflow.

    Returns
    -------
    str
        The shell script configured under the
        `Install pinned toolchain components` step.

    Raises
    ------
    AssertionError
        Raised when the install-components run step is absent.
    """
    yaml = YAML()
    parsed = yaml.load(workflow_text)
    run_script: str | None = None
    match parsed:
        case {"jobs": {"build-lints": {"steps": list() as steps}}}:
            for step in steps:
                match step:
                    case {
                        "name": "Install pinned toolchain components",
                        "run": str() as candidate_script,
                    }:
                        run_script = candidate_script
                        break
        case _:
            pass
    assert run_script is not None, (
        "rolling-release workflow is missing the install-components run step"
    )
    return run_script


def lint_crates_from_workflow() -> list[str]:
    """Return lint crates declared in the rolling release workflow.

    Returns
    -------
    list[str]
        Workflow lint crate names in declaration order.
    """
    workflow_text = WORKFLOW_PATH.read_text(encoding="utf-8")
    lint_crates = _extract_lint_crates_from_text(workflow_text)
    assert lint_crates, "rolling-release workflow must define at least one lint crate"
    return lint_crates


def lint_crates_from_resolution_constants() -> list[str]:
    """Return canonical lint crate names from installer constants.

    Returns
    -------
    list[str]
        Canonical lint crate names from `LINT_CRATES` plus `SUITE_CRATE`.
    """
    source = RESOLUTION_PATH.read_text(encoding="utf-8")
    lint_match = re.search(
        r"pub(?:\(crate\))?\s+const\s+LINT_CRATES\s*:\s*&\[\s*&str\s*\]\s*=\s*&\[(.*?)\];",
        source,
        flags=re.DOTALL,
    )
    assert lint_match, f"unable to parse LINT_CRATES from {RESOLUTION_PATH}"
    lint_crates = re.findall(r'"([^"]+)"', lint_match.group(1))
    assert lint_crates, f"{RESOLUTION_PATH} LINT_CRATES is unexpectedly empty"

    suite_match = re.search(
        r'pub(?:\(crate\))?\s+const\s+SUITE_CRATE\s*:\s*&str\s*=\s*"([^"]+)";',
        source,
    )
    assert suite_match, f"unable to parse SUITE_CRATE from {RESOLUTION_PATH}"
    return [*lint_crates, suite_match.group(1)]


def workspace_package_names() -> set[str]:
    """Resolve package names from Cargo workspace metadata.

    Returns
    -------
    set[str]
        Package names reported by `cargo metadata --no-deps`.
    """
    metadata = _cargo_metadata()
    packages = metadata.get("packages")
    assert isinstance(packages, list), "cargo metadata must include a packages list"
    return {
        package["name"]
        for package in packages
        if isinstance(package, dict) and isinstance(package.get("name"), str)
    }


def package_binary_target_names(package_name: str) -> set[str]:
    """Return explicit Cargo binary target names for a workspace package.

    Parameters
    ----------
    package_name : str
        Cargo package name to inspect in workspace metadata.

    Returns
    -------
    set[str]
        Binary target names declared for the package.

    Raises
    ------
    AssertionError
        Raised when Cargo metadata fails or the package is missing.

    Examples
    --------
    >>> "whitaker-installer" in package_binary_target_names("whitaker-installer")
    True
    """
    package = _workspace_package_metadata(package_name)
    targets = package.get("targets")
    assert isinstance(targets, list), (
        f"workspace package '{package_name}' must include a targets list"
    )
    return {
        target["name"]
        for target in targets
        if isinstance(target, dict)
        and isinstance(target.get("name"), str)
        and target.get("kind") == ["bin"]
    }
