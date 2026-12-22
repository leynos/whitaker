"""Contract for the release pipeline that ships both packages.

Roadmap 3.5.3 adds ``whitaker`` archives to a release that already publishes
``whitaker-installer``. The workflow must build the two executables in separate
commands (a combined ``-p`` build changes the installer's dependency features),
check each target's set is complete, publish all three crates through the
re-runnable script, and verify binstall resolution before and after
publication. These tests read the checked-in workflows as data and hold them to
that shape, including the refusals that would otherwise pass silently.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import tomllib
import typing as typ

from ubicloud_workflow_support import REPOSITORY_ROOT, load_workflow

TARGETS: typ.Final[tuple[str, ...]] = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)
FLOOR_SCRIPT: typ.Final[str] = "scripts/release_assets.py cli-archives-expected"
PUBLISH_SCRIPT: typ.Final[str] = "scripts/publish_crates.py"
COMPLETE_SCRIPT: typ.Final[str] = "scripts/release_assets.py check-complete"


def _job(name: str, workflow: str = "release.yml") -> dict[str, typ.Any]:
    """Return one job mapping, failing when it is absent."""
    jobs = load_workflow(workflow).get("jobs") or {}
    assert name in jobs, f"{workflow} has no {name} job"
    return jobs[name]


def _steps(job: dict[str, typ.Any]) -> list[dict[str, typ.Any]]:
    """Return a job's steps."""
    return job.get("steps") or []


def _runs(steps: list[dict[str, typ.Any]]) -> list[str]:
    """Return every step's ``run`` script."""
    return [str(step.get("run", "")) for step in steps if "run" in step]


def _all_runs(job: dict[str, typ.Any]) -> str:
    """Return a job's scripts joined, for a substring search."""
    return "\n".join(_runs(_steps(job)))


def _build_commands(job: dict[str, typ.Any]) -> list[str]:
    """Return the ``cargo build`` commands a job runs."""
    return [
        line.strip()
        for script in _runs(_steps(job))
        for line in script.splitlines()
        if "cargo build" in line
    ]


# ---------------------------------------------------------------------------
# Separate builds (Constraint 2)
# ---------------------------------------------------------------------------


def test_the_installer_build_names_only_the_installer() -> None:
    """No build command names both packages together."""
    commands = _build_commands(_job("build-installer"))
    installer_builds = [
        command for command in commands if "-p whitaker-installer" in command
    ]
    combined = [
        command
        for command in installer_builds
        if "-p whitaker " in command or '-p whitaker"' in command
    ]
    assert installer_builds, "the leg must build the installer"
    assert not combined, (
        f"a combined build changes the installer's features: {combined}"
    )


def test_the_leg_builds_and_packages_the_root_cli() -> None:
    """The leg runs a second ``-p whitaker`` build and packages it."""
    job = _job("build-installer")
    commands = _build_commands(job)
    assert any(
        "-p whitaker " in command or command.endswith("-p whitaker")
        for command in commands
    ), "the leg must build the root CLI in its own command"
    scripts = _all_runs(job)
    # The packaging step loops over both packages and passes each to
    # `--package`, so the loop body must name the argument and both values.
    assert '--package "$package"' in scripts, (
        "the leg must pass the package to the packager"
    )
    assert "for package in" in scripts, "the leg must package each executable"
    assert '"whitaker-installer" "whitaker"' in scripts, (
        "the loop must cover both executables"
    )


def test_every_leg_packages_both_executables() -> None:
    """The packaging step selects each executable's binary and packages it."""
    packaging = [
        script
        for script in _runs(_steps(_job("build-installer")))
        if "whitaker-package-installer" in script
    ]
    assert packaging, "the leg must run the packager"
    joined = "\n".join(packaging)
    assert '"whitaker-installer" "whitaker"' in joined, "both packages must be packaged"
    assert "cli_path" in joined, "the CLI's own binary must be packaged"


def test_the_leg_builds_the_cli_with_the_expected_artefact() -> None:
    """Verify the leg publishes distinct CLI and installer binary paths."""
    scripts = _all_runs(_job("build-installer"))
    assert 'echo "cli_path=' in scripts, "the leg must expose the CLI's binary path"
    assert "whitaker.exe" in scripts and "whitaker-installer.exe" in scripts, (
        "the Windows branch must name both executables"
    )


# ---------------------------------------------------------------------------
# Lockstep version (INV-LOCKSTEP)
# ---------------------------------------------------------------------------


def _manifest_versions() -> dict[str, typ.Any]:
    """Return the version field of each package manifest."""
    manifests = {
        "whitaker": REPOSITORY_ROOT / "Cargo.toml",
        "whitaker-installer": REPOSITORY_ROOT / "installer/Cargo.toml",
        "whitaker-common": REPOSITORY_ROOT / "common/Cargo.toml",
    }
    versions: dict[str, typ.Any] = {}
    for name, path in manifests.items():
        document = tomllib.loads(path.read_text(encoding="utf-8"))
        versions[name] = document["package"].get("version")
    return versions


def test_every_published_crate_inherits_the_workspace_version() -> None:
    """Lockstep is structural: each package sets ``version.workspace = true``."""
    versions = _manifest_versions()
    for name, version in versions.items():
        assert version == {"workspace": True}, (
            f"{name} must inherit version.workspace, found {version!r}"
        )


def test_the_leg_version_step_reads_all_three_packages() -> None:
    """A leg fails unless every package's version equals the tag."""
    job = _job("build-installer")
    version_scripts = [
        script
        for script in _runs(_steps(job))
        if "cargo metadata" in script and "version" in script
    ]
    assert version_scripts, "the leg must read the package versions"
    joined = "\n".join(version_scripts)
    for name in ("whitaker-installer", "whitaker-common", "whitaker"):
        assert f'"{name}"' in joined, f"the version check must name {name}"


def test_the_publish_tag_check_names_all_three_packages() -> None:
    """The publish job fails unless the tag equals every package's version."""
    job = _job("publish")
    tag_scripts = [
        script
        for script in _runs(_steps(job))
        if "Tag" in script or "${RELEASE_TAG#v}" in script
    ]
    joined = "\n".join(tag_scripts)
    for name in ("whitaker-installer", "whitaker-common", "whitaker"):
        assert f'"{name}"' in joined, f"the tag check must name {name}"


# ---------------------------------------------------------------------------
# Completeness and publication (INV-RELEASE-COMPLETE, INV-PUBLISH-RERUN)
# ---------------------------------------------------------------------------


def test_the_publish_job_checks_the_set_is_complete() -> None:
    """The publish job refuses a half-built set before uploading."""
    scripts = _all_runs(_job("publish"))
    assert COMPLETE_SCRIPT in scripts, "publish must run the completeness gate"


def test_the_publish_job_publishes_through_the_script() -> None:
    """All three crates publish through the re-runnable script, not bare cargo."""
    scripts = _all_runs(_job("publish-crates-io"))
    assert PUBLISH_SCRIPT in scripts, "publish must use the publication script"
    for name in ("whitaker-common", "whitaker-installer", "whitaker"):
        assert f"--package {name}" in scripts, f"publish must name {name}"
    # A bare per-crate cargo publish would not be re-runnable as a set.
    assert "cargo publish -p" not in scripts, (
        "publish must not call cargo publish directly"
    )


def test_only_the_publishing_job_can_authenticate_to_crates_io() -> None:
    """One protected job holds publishing authority, and no secret is stored."""
    workflow = load_workflow("release.yml")
    holders = {
        name
        for name, job in workflow["jobs"].items()
        if "id-token" in (job.get("permissions") or {})
    }
    assert holders == {"publish-crates-io"}, (
        f"only publish-crates-io may request an identity token, not {holders}"
    )
    assert workflow["jobs"]["publish-crates-io"].get("environment") == "crates-io", (
        "crates.io accepts the identity token from the crates-io environment only"
    )
    assert "secrets.CARGO_REGISTRY_TOKEN" not in str(workflow), (
        "trusted publishing replaces the stored registry token"
    )


def test_release_compatibility_checks_the_cli_archive() -> None:
    """The compatibility job extracts and runs the whitaker archive's binary."""
    scripts = _all_runs(_job("release-compatibility"))
    assert "whitaker-x86_64-unknown-linux-gnu-v*.tgz" in scripts, (
        "compatibility must select the CLI archive"
    )
    assert '"$cli" --version' in scripts, "compatibility must run the CLI binary"
    assert "check-archive" in scripts, (
        "compatibility must check the CLI archive's member"
    )


# ---------------------------------------------------------------------------
# binstall verification wiring (INV-PUBLISHED, INV-E2E)
# ---------------------------------------------------------------------------


def test_release_calls_the_post_publication_cli_verification() -> None:
    """``release.yml`` calls ``verify-binstall-cli`` once crates.io has the crates."""
    jobs = load_workflow("release.yml")["jobs"]
    assert "verify-binstall-cli" in jobs, "release.yml must call verify-binstall-cli"
    job = jobs["verify-binstall-cli"]
    assert job.get("needs") == "publish-crates-io", (
        "verify-binstall-cli must run after the crates are published"
    )
    assert job.get("uses") == "./.github/workflows/verify-binstall.yml", (
        "verify-binstall-cli must call the reusable verification workflow"
    )
    assert job.get("with", {}).get("verify") == "cli", (
        "verify-binstall-cli must select the CLI target"
    )


def test_verify_binstall_lexicon_defines_the_cli_job_with_a_floor_gate() -> None:
    """The reusable workflow's CLI job skips below the floor and compares --version."""
    job = _job("verify-binstall-cli", "verify-binstall.yml")
    scripts = _all_runs(job)
    assert FLOOR_SCRIPT in scripts, "the CLI job must ask the floor before installing"
    assert "whitaker --version" in scripts, "the CLI job must run the binary"
    assert "whitaker binstall" in scripts or "cargo binstall" in scripts, (
        "the CLI job must install whitaker with cargo binstall"
    )
    checkout = next(
        step
        for step in _steps(job)
        if step.get("name") == "Checkout the release scripts"
    )
    assert checkout.get("with", {}).get("ref") == (
        "${{ inputs.scripts-ref || github.sha }}"
    ), (
        "historical tags must not check out a tree that predates release_assets.py "
        "unless scripts-ref overrides it"
    )


def test_verify_binstall_lexicon_defines_the_local_job() -> None:
    """The local job resolves every target without narrowing the check."""
    job = _job("verify-binstall-local", "verify-binstall.yml")
    scripts = _all_runs(job)
    assert "scripts/verify_binstall_local.py" in scripts, (
        "the local job must run the binstall verification script"
    )
    assert "--negative-control" in scripts, (
        "the local job must run the negative control"
    )
    verify_scripts = [
        str(step.get("run", ""))
        for step in _steps(job)
        if "scripts/verify_binstall_local.py" in str(step.get("run", ""))
    ]
    assert verify_scripts, "the local job must invoke the verifier"
    for script in verify_scripts:
        tokens = script.split()
        assert "--target" not in tokens, (
            "the local job must let the check default to every supported target"
        )
    assert 'for target in "${targets[@]}"; do' in scripts, (
        "the local job must package each target's archives"
    )
    for target in TARGETS:
        assert target in scripts, f"the local job must package the {target} archives"
    assert job.get("timeout-minutes") == 30, "the local job must be time bounded"


def test_verify_binstall_local_deduplicates_a_matching_prerelease() -> None:
    """A workspace at the pre-release version packages and checks it once."""
    job = _job("verify-binstall-local", "verify-binstall.yml")
    scripts = _all_runs(job)
    assert 'if [[ "$prerelease" != "$version" ]]; then' in scripts, (
        "the local job must compare the pre-release with the workspace version"
    )
    assert 'versions+=("$prerelease")' in scripts, (
        "the local job must add a distinct pre-release to the packaged versions"
    )
    assert 'for packaged_version in "${versions[@]}"; do' in scripts, (
        "the local job must package every selected version"
    )
    assert 'if [[ "$PRERELEASE" != "$VERSION" ]]; then' in scripts, (
        "the verification step must compare the pre-release with the release version"
    )
    assert 'version_args+=(--version "$PRERELEASE")' in scripts, (
        "the verification step must pass a distinct pre-release version"
    )


def test_verify_binstall_dispatch_selects_cli_or_installer() -> None:
    """Manual dispatch exposes the same executable selector as reusable calls."""
    workflow = load_workflow("verify-binstall.yml")
    triggers = workflow.get("on") or workflow.get(True) or {}
    for trigger in ("workflow_call", "workflow_dispatch"):
        inputs = (triggers.get(trigger) or {}).get("inputs") or {}
        verify = inputs.get("verify") or {}
        assert verify.get("default") == "installer", (
            f"{trigger} must default verify to installer"
        )
        assert verify.get("type") == "string", (
            f"{trigger} verify input must be a string"
        )


def test_the_pull_request_trigger_covers_the_local_check_inputs() -> None:
    """A change to the packager or the tables reruns the local check."""
    workflow = load_workflow("verify-binstall.yml")
    triggers = workflow.get("on") or workflow.get(True) or {}
    pull_request = triggers.get("pull_request") or {}
    paths = pull_request.get("paths") or []
    joined = "\n".join(paths)
    for expected in (
        "installer/src/release_",
        "installer/src/bin/package_installer_bin.rs",
        "installer/src/binstall_metadata.rs",
        "scripts/verify_binstall_artefacts.py",
        "scripts/verify_binstall_local.py",
        "scripts/verify_binstall_runner.py",
        "scripts/verify_binstall_server.py",
        "scripts/release_asset_layout.py",
        "scripts/release_asset_versions.py",
    ):
        assert expected in joined, f"the local check must run for {expected}"
