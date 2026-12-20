"""Contract tests for the release-pipeline healing changes (issue #288).

These checks lock in the behaviours that restore dependency-binary
publication after the failures documented in issue #288:

1. Every build leg runs on a native runner — no ``cross: true`` legs remain
   in either workflow, so ``openssl-sys`` cross builds and cross-architecture
   ``rustc-dev`` installs cannot recur.
2. Dependency tools install under the repository's pinned nightly
   (``cargo install``): the release builds as an application, with no stable
   exemption.
3. The rolling gate self-heals: when the manifest is unchanged it probes the
   rolling release for every expected dependency archive and rebuilds on any
   absence.
4. The tagged release is fail-closed on build failures (roadmap 3.5.3): both
   build matrices must succeed before compatibility verification and publication.

Examples
--------
Run these checks:
`python3 -m pytest tests/workflows/test_release_workflow_healing.py`
"""

from __future__ import annotations

from pathlib import Path

from tests.workflows.rolling_release_workflow_test_support import (
    _find_step_by_name,
    _get_job_dict,
    _load_workflow_mapping,
)
from tests.workflows.workflow_paths import REPO_ROOT, WORKFLOW_PATH

RELEASE_WORKFLOW_PATH = REPO_ROOT / ".github/workflows/release.yml"

DEPENDENCY_TARGETS = {
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
}

NATIVE_RUNNERS = {
    "x86_64-unknown-linux-gnu": "ubuntu-22.04",
    "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
    "x86_64-apple-darwin": "macos-15-intel",
}


def _job_from(workflow_path: Path, job_name: str) -> dict[str, object]:
    """Return a job mapping from a workflow file."""
    workflow = _load_workflow_mapping(workflow_path.read_text(encoding="utf-8"))
    jobs = _get_job_dict(workflow, "jobs")
    return _get_job_dict(jobs, job_name)


def _matrix_entries(workflow_path: Path, job_name: str) -> list[dict[str, object]]:
    """Return the include-matrix entries for a job."""
    job = _job_from(workflow_path, job_name)
    return job["strategy"]["matrix"]["include"]


def _assert_native_runners(workflow_path: Path, job_name: str) -> None:
    """Assert the target set, no cross builds, and native runners where mapped."""
    entries = _matrix_entries(workflow_path, job_name)
    targets = {entry["target"] for entry in entries}
    assert targets == DEPENDENCY_TARGETS, (
        f"{workflow_path.name}:{job_name} must cover the published target set"
    )
    for entry in entries:
        assert "cross" not in entry, (
            f"{workflow_path.name}:{job_name} must not cross-compile "
            f"{entry['target']}; cross builds broke openssl-sys and "
            "rustc-dev installs (issue #288)"
        )
        expected = NATIVE_RUNNERS.get(entry["target"])
        if expected is not None:
            assert entry["os"] == expected, (
                f"{workflow_path.name}:{job_name} must build "
                f"{entry['target']} natively on {expected}"
            )


def test_all_build_legs_run_on_native_runners() -> None:
    """No workflow leg cross-compiles; former cross legs use native runners."""
    for job_name in ("build-installer", "build-dependency-binaries"):
        _assert_native_runners(RELEASE_WORKFLOW_PATH, job_name)
    for job_name in ("build-lints", "build-dependency-binaries"):
        _assert_native_runners(WORKFLOW_PATH, job_name)


def _dependency_install_script(workflow_path: Path) -> str:
    """Return the shell script of the dependency build step in the workflow."""
    job = _job_from(workflow_path, "build-dependency-binaries")
    step = _find_step_by_name(job["steps"], "Build and package dependency binaries")
    assert step is not None, (
        f"{workflow_path.name} is missing the dependency install step"
    )
    return step["run"]


def test_dependency_installs_use_the_pinned_nightly() -> None:
    """Install host tools under the pinned nightly.

    An application takes no stable exemption, and the pinned nightly is new
    enough for the tools.
    """
    for workflow_path in (RELEASE_WORKFLOW_PATH, WORKFLOW_PATH):
        script = _dependency_install_script(workflow_path)
        assert "cargo install" in script, (
            f"{workflow_path.name} must install dependency tools with `cargo install`"
        )
        assert "+stable" not in script, (
            f"{workflow_path.name} must not select the stable toolchain"
        )
        job = _job_from(workflow_path, "build-dependency-binaries")
        assert (
            _find_step_by_name(job["steps"], "Install stable toolchain for host tools")
            is None
        ), f"{workflow_path.name} must not install a stable toolchain"


def test_rolling_gate_probes_release_assets() -> None:
    """The gate rebuilds when expected rolling assets are missing."""
    job = _job_from(WORKFLOW_PATH, "dependency-manifest-changes")
    step = _find_step_by_name(job["steps"], "Check whether dependency manifest changed")
    assert step is not None
    script = step["run"]
    assert "scripts/check_dependency_binary_assets.py" in script, (
        "the gate must probe the rolling release via the asset-check script "
        "so it can self-heal after a failed publish (issue #288)"
    )
    env = step.get("env", {})
    assert "GH_TOKEN" in env, "the asset probe needs GH_TOKEN to query gh"
    probe_script = REPO_ROOT / "scripts/check_dependency_binary_assets.py"
    assert probe_script.exists(), "the asset-check script must exist"


def test_release_publish_fails_closed_on_build_leg_failures() -> None:
    """Publish refuses a release when either build matrix failed."""
    job = _job_from(RELEASE_WORKFLOW_PATH, "publish")
    condition = str(job.get("if", ""))
    assert "!cancelled()" in condition, (
        "publish must still be able to report a named failure after a failed need"
    )
    for producer in ("build-installer", "build-dependency-binaries"):
        assert f"needs.{producer}.result == 'success'" in condition, (
            f"publish must require {producer} to succeed (roadmap 3.5.3 fail-closed)"
        )
    for step_name in ("Download all artefacts", "Download dependency artefacts"):
        step = _find_step_by_name(job["steps"], step_name)
        assert step is not None, f"publish is missing the step '{step_name}'"
        assert "continue-on-error" not in step, (
            f"'{step_name}' must fail rather than tolerate a missing producer artefact"
        )


def _step_names(workflow_path: Path, job_name: str) -> list[str]:
    """Return the ordered names for a workflow job's steps."""
    job = _job_from(workflow_path, job_name)
    return [step["name"] for step in job["steps"]]


def test_linux_release_legs_check_glibc_before_upload() -> None:
    """Each Linux artefact lane checks the conservative glibc baseline first."""
    expected_jobs = {
        RELEASE_WORKFLOW_PATH: (
            "build-installer",
            "build-dependency-binaries",
        ),
        WORKFLOW_PATH: (
            "build-lints",
            "build-dependency-binaries",
        ),
    }
    upload_names = {
        "build-installer": "Upload artefact",
        "build-lints": "Upload artefact",
        "build-dependency-binaries": "Upload dependency artefact",
    }
    for workflow_path, job_names in expected_jobs.items():
        for job_name in job_names:
            names = _step_names(workflow_path, job_name)
            assert names.index("Check glibc baseline") < names.index(
                upload_names[job_name]
            ), f"{workflow_path.name}:{job_name} must check glibc before upload"
            check = _find_step_by_name(
                _job_from(workflow_path, job_name)["steps"],
                "Check glibc baseline",
            )
            assert check is not None
            check_script = check.get("run")
            assert isinstance(check_script, str)
            assert "check_glibc_baseline.py" in check_script
            assert "GLIBC_2.35" in check_script


def test_rolling_dependency_glibc_check_reads_the_manifest() -> None:
    """The rolling check covers every dependency binary selected for packaging."""
    job = _job_from(WORKFLOW_PATH, "build-dependency-binaries")
    check = _find_step_by_name(job["steps"], "Check glibc baseline")
    assert check is not None, "rolling dependency job must check the glibc baseline"
    match check.get("run"):
        case str() as script:
            assert (
                "dependency_binaries_manifest.py --output /tmp/dependency-binaries.tsv"
                in script
            ), "rolling check must regenerate the dependency manifest"
            assert "binaries=()" in script, (
                "rolling check must collect manifest-derived binaries"
            )
            assert "while IFS=$'\\t' read -r _package binary _version; do" in script, (
                "rolling check must read every manifest record"
            )
            assert 'binaries+=("dependency-root/bin/${binary}")' in script, (
                "rolling check must check each manifest binary"
            )
            assert "done < /tmp/dependency-binaries.tsv" in script, (
                "rolling check must consume the regenerated manifest"
            )
            assert '"${binaries[@]}"' in script, (
                "rolling check must pass every manifest binary to the checker"
            )
        case value:
            raise AssertionError(
                f"rolling glibc check must be a shell script, got {value!r}"
            )


def _assert_compatibility_job(compatibility: dict[str, object]) -> None:
    """Check the compatibility job waits for both producer builds."""
    assert compatibility["runs-on"] == "ubuntu-22.04"
    assert compatibility["needs"] == ["build-installer", "build-dependency-binaries"]
    condition = str(compatibility["if"])
    assert "!cancelled()" in condition
    failure_guard = _find_step_by_name(
        compatibility["steps"], "Require successful build matrices"
    )
    assert failure_guard is not None, (
        "compatibility must fail with a named error when a build matrix failed"
    )
    guard_script = str(failure_guard.get("run", ""))
    assert "needs.build-installer.result" in guard_script, (
        "the compatibility guard must inspect the installer producer result"
    )
    assert "needs.build-dependency-binaries.result" in guard_script, (
        "the compatibility guard must inspect the dependency producer result"
    )
    assert "refusing to publish a partial release" in guard_script, (
        "the compatibility guard must refuse a partial release explicitly"
    )
    verification = _find_step_by_name(
        compatibility["steps"], "Verify x86 packaged compatibility"
    )
    assert "No x86_64 Linux artefacts were produced" not in str(verification or {}), (
        "compatibility must not use the obsolete skip fallback for missing artefacts"
    )
    checkout = _find_step_by_name(compatibility["steps"], "Checkout")
    assert checkout is not None, (
        "release compatibility must check out the tagged source"
    )
    assert checkout.get("with", {}).get("persist-credentials") is False, (
        "release compatibility must not retain credentials before running artefacts"
    )
    installer_download = _find_step_by_name(
        compatibility["steps"], "Download x86 installer artefact"
    )
    assert installer_download is not None, (
        "release compatibility must download the installer"
    )
    assert "continue-on-error" not in installer_download, (
        "a successful installer producer must require its artefact download"
    )
    assert (
        installer_download.get("if") == "needs.build-installer.result == 'success'"
    ), "installer download must run only after a successful installer build"
    dependency_download = _find_step_by_name(
        compatibility["steps"], "Download x86 dependency artefacts"
    )
    assert dependency_download is not None, (
        "release compatibility must download dependency artefacts"
    )
    assert "continue-on-error" not in dependency_download, (
        "a successful dependency producer must require its artefact download"
    )
    assert dependency_download.get("if") == (
        "needs.build-dependency-binaries.result == 'success'"
    ), "dependency download must run only after a successful dependency build"


def _assert_compatibility_script(verification: dict[str, object]) -> None:
    """Check the verification script exercises every packaged artefact."""
    match verification.get("run"):
        case str() as script:
            assert (
                "dependency_binaries_manifest.py --output /tmp/dependency-binaries.tsv"
                in script
            ), "tagged verification must regenerate the dependency manifest"
            assert "dependency_archives=()" in script, (
                "tagged verification must collect manifest-derived archives"
            )
            assert "dependency_binaries=()" in script, (
                "tagged verification must collect manifest-derived binary names"
            )
            assert "while IFS=$'\\t' read -r package binary _version; do" in script, (
                "tagged verification must read every manifest record"
            )
            assert (
                'dependency_archives+=(dist/"${package}"-x86_64-unknown-linux-gnu-v*.tgz)'
                in script
            ), "tagged verification must require every manifest archive"
            assert 'dependency_binaries+=("${binary}")' in script, (
                "tagged verification must discover every manifest binary"
            )
            assert '"${binaries[@]}"' in script, (
                "tagged verification must check every manifest binary"
            )
            assert '"$cargo_dylint" dylint --version' in script, (
                "tagged verification must exercise cargo-dylint"
            )
            assert '"$dylint_link" --version' in script, (
                "tagged verification must exercise dylint-link"
            )
        case value:
            raise AssertionError(
                f"tagged compatibility verification must be a shell script, "
                f"got {value!r}"
            )


def test_tagged_release_requires_packaged_compatibility_verification() -> None:
    """The tagged publish job waits for successful Ubuntu compatibility checks."""
    compatibility = _job_from(RELEASE_WORKFLOW_PATH, "release-compatibility")
    _assert_compatibility_job(compatibility)
    names = _step_names(RELEASE_WORKFLOW_PATH, "release-compatibility")
    assert names.index("Verify x86 packaged compatibility") < len(names)
    verification = _find_step_by_name(
        compatibility["steps"],
        "Verify x86 packaged compatibility",
    )
    assert verification is not None, "release compatibility must verify artefacts"
    _assert_compatibility_script(verification)

    publish = _job_from(RELEASE_WORKFLOW_PATH, "publish")
    assert "release-compatibility" in publish["needs"]
    assert "needs.release-compatibility.result == 'success'" in str(publish["if"])
