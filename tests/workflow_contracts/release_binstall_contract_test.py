"""A tagged release proves `cargo binstall` installs from its own archive.

cargo-binstall extracts only regular files and directories from a tar
archive, and skips anything else without an error. The installer archives
were GNU sparse entries, so binstall found no binary and fell back to a
source build that nothing reported (#461). The `verify-binstall` job, defined
in `verify-binstall.yml` and called by `release.yml` after a publish, installs
the published version with the compile and third-party strategies disabled,
so an archive binstall cannot use fails the release run instead of compiling
quietly. These tests hold the job to that shape.

Run via ``make test-workflow-contracts``.
"""

import typing as typ

import pytest
from shell_commands import runs_unconditionally
from ubicloud_workflow_support import load_workflow

#: The one command that proves the archive installs: every strategy but the
#: release's own archive disabled, at the version the release tag names.
BINSTALL_COMMAND: typ.Final[str] = (
    "cargo binstall --no-confirm --disable-strategies compile,quick-install "
    "whitaker-installer@${RELEASE_TAG#v}"
)

#: The step that proves the extracted binary runs, not merely that it exists.
VERSION_COMMAND: typ.Final[str] = "whitaker-installer --version"

#: The shared action that installs a checksum-verified binstall.
BINSTALL_ACTION: typ.Final[str] = (
    "leynos/shared-actions/.github/actions/install-binstall"
)

#: The job's condition: after a successful publish, and not after a cancel.
VERIFY_CONDITION: typ.Final[str] = (
    "${{ !cancelled() && needs.publish-crates-io.result == 'success' }}"
)


def _verify_job(workflow: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return the `verify-binstall` job, failing when it is absent."""
    jobs = workflow.get("jobs") or {}
    assert "verify-binstall" in jobs, "the workflow has no verify-binstall job"
    return jobs["verify-binstall"]


def _header_violations(job: dict[str, typ.Any]) -> list[str]:
    """Return why a job would not run after, and only after, a publish."""
    violations: list[str] = []
    if job.get("needs") != "publish-crates-io":
        violations.append(
            f"the job must need publish-crates-io, not {job.get('needs')!r}"
        )
    if job.get("if") != VERIFY_CONDITION:
        violations.append(f"the job condition must be {VERIFY_CONDITION!r}")
    return violations


def _tool_violations(steps: list[dict[str, typ.Any]]) -> list[str]:
    """Return why no step installs binstall with the shared action, at any ref."""
    for step in steps:
        action, _, ref = str(step.get("uses", "")).partition("@")
        if action == BINSTALL_ACTION and ref:
            return []
    return ["no step installs cargo-binstall with the pinned action"]


def _command_violations(steps: list[dict[str, typ.Any]], command: str) -> list[str]:
    """Return why no unconditional step runs `command` as its sole command."""
    runs = [
        step
        for step in steps
        if runs_unconditionally(str(step.get("run", "")), command)
    ]
    if not runs:
        return [f"no step runs {command!r} as its sole command"]
    return [
        f"the {command!r} step is conditional: {step['if']!r}"
        for step in runs
        if "if" in step
    ]


def binstall_violations(job: dict[str, typ.Any]) -> list[str]:
    """Return why a job does not prove the published archive installs.

    Parameters
    ----------
    job
        A workflow job mapping, as loaded from `release.yml`.

    Returns
    -------
    list[str]
        One message per way the job fails to install from the archive; empty
        when the job has the reviewed shape.

    Examples
    --------
    >>> binstall_violations({"needs": "publish-crates-io", "if": VERIFY_CONDITION,
    ...     "steps": [{"uses": f"{BINSTALL_ACTION}@ref"},
    ...               {"run": BINSTALL_COMMAND},
    ...               {"run": VERSION_COMMAND}]})
    []
    """
    steps = job.get("steps") or []
    return (
        _header_violations(job)
        + _tool_violations(steps)
        + _command_violations(steps, BINSTALL_COMMAND)
        + _command_violations(steps, VERSION_COMMAND)
    )


def _release_view() -> dict[str, typ.Any]:
    """Return the reusable job with the release caller's `needs` and `if`.

    The steps live in `verify-binstall.yml`; the publish gate stays on the
    caller in `release.yml`. Merging them lets one check cover the whole shape.
    """
    caller = _verify_job(load_workflow("release.yml"))
    reusable = _verify_job(load_workflow("verify-binstall.yml"))
    return reusable | {"needs": caller.get("needs"), "if": caller.get("if")}


def test_the_release_verifies_its_archive_with_binstall() -> None:
    """The checked-in release job installs from the archive or fails."""
    violations = binstall_violations(_release_view())
    assert not violations, f"release.yml verify-binstall: {violations}"


def test_the_release_calls_the_reusable_workflow_read_only() -> None:
    """The caller passes its tag on and grants nothing beyond reading."""
    caller = _verify_job(load_workflow("release.yml"))
    assert caller.get("uses") == "./.github/workflows/verify-binstall.yml"
    assert caller.get("permissions") == {"contents": "read"}
    assert "tag" in (caller.get("with") or {})


def test_the_reusable_workflow_cannot_publish() -> None:
    """Dispatching the verification against a tag never writes anything."""
    workflow = load_workflow("verify-binstall.yml")
    assert workflow.get("permissions") == {"contents": "read"}
    for name, job in (workflow.get("jobs") or {}).items():
        assert "permissions" not in job, f"{name} widens the read-only default"


def test_binstall_authenticates_to_the_github_api() -> None:
    """Anonymous release lookups are rate limited and read as a missing archive.

    The v0.3.0 run's 403 from api.github.com made binstall wait out its
    fetcher deadline and report the archive absent, so every binstall step
    carries the workflow token.
    """
    jobs = load_workflow("verify-binstall.yml")["jobs"]
    # `verify-binstall-local` runs the check script, which invokes binstall
    # itself; its auth is held by that step's `GITHUB_TOKEN` (below) rather than
    # by a `cargo binstall` line in the workflow.
    scripted = {"verify-binstall-local"}
    for name, job in jobs.items():
        if name in scripted:
            continue
        installs = [
            step
            for step in job.get("steps", [])
            if "cargo binstall" in str(step.get("run", ""))
        ]
        assert installs, f"{name} installs nothing with cargo binstall"
        for step in installs:
            token = (step.get("env") or {}).get("GITHUB_TOKEN")
            assert token == "${{ github.token }}", (
                f"{name} must pass the workflow token to cargo binstall"
            )


def test_the_local_check_passes_the_workflow_token() -> None:
    """The local script's binstall runs still carry the workflow token."""
    job = load_workflow("verify-binstall.yml")["jobs"]["verify-binstall-local"]
    scripted = [
        step
        for step in job.get("steps", [])
        if "verify_binstall_local.py" in str(step.get("run", ""))
    ]
    assert scripted, "the local job must run the check script"
    for step in scripted:
        assert (step.get("env") or {}).get("GITHUB_TOKEN") == "${{ github.token }}", (
            f"the local check step must pass the workflow token: {step}"
        )


_GOOD: typ.Final = {
    "needs": "publish-crates-io",
    "if": VERIFY_CONDITION,
    "steps": [
        {"uses": f"{BINSTALL_ACTION}@ref"},
        {"run": BINSTALL_COMMAND},
        {"run": VERSION_COMMAND},
    ],
}


@pytest.mark.parametrize(
    ("job", "expected"),
    [
        pytest.param(
            _GOOD
            | {
                "steps": [
                    _GOOD["steps"][0],
                    {
                        "run": BINSTALL_COMMAND.replace(
                            "compile,quick-install", "quick-install"
                        )
                    },
                ]
            },
            "sole command",
            id="compile-fallback-left-enabled",
        ),
        pytest.param(
            _GOOD
            | {"steps": [_GOOD["steps"][0], {"run": f"{BINSTALL_COMMAND} || true"}]},
            "sole command",
            id="a-failure-swallowed",
        ),
        pytest.param(
            _GOOD
            | {"steps": [_GOOD["steps"][0], {"if": "false", "run": BINSTALL_COMMAND}]},
            "conditional",
            id="a-conditional-install",
        ),
        pytest.param(
            _GOOD | {"steps": [{"run": "echo no binstall"}, _GOOD["steps"][1]]},
            "no step installs",
            id="an-unpinned-binstall",
        ),
        pytest.param(
            _GOOD
            | {
                "steps": [
                    _GOOD["steps"][0] | {"uses": "someone/else@v1"},
                    _GOOD["steps"][1],
                ]
            },
            "pinned action",
            id="an-unrelated-action",
        ),
        pytest.param(
            _GOOD | {"steps": [{"uses": f"{BINSTALL_ACTION}@"}, *_GOOD["steps"][1:]]},
            "pinned action",
            id="an-action-with-an-empty-ref",
        ),
        pytest.param(
            _GOOD | {"steps": [{"uses": BINSTALL_ACTION}, *_GOOD["steps"][1:]]},
            "pinned action",
            id="a-bare-action-path",
        ),
        pytest.param(
            _GOOD | {"needs": "build-installer"},
            "must need publish",
            id="runs-before-publish",
        ),
        pytest.param(
            _GOOD | {"steps": _GOOD["steps"][:2]},
            "whitaker-installer --version",
            id="the-installed-binary-is-never-run",
        ),
        pytest.param(
            _GOOD
            | {"steps": [*_GOOD["steps"][:2], {"if": "false", "run": VERSION_COMMAND}]},
            "conditional",
            id="a-conditional-version-check",
        ),
        pytest.param(_GOOD | {"if": "false"}, "condition must be", id="never-runs"),
    ],
)
def test_a_job_that_cannot_prove_the_archive_is_refused(
    job: dict[str, typ.Any], expected: str
) -> None:
    """Each way the check could pass without installing from the archive fails."""
    violations = binstall_violations(job)
    assert any(expected in violation for violation in violations), violations


def test_the_reviewed_shape_is_accepted() -> None:
    """The narrow half: the shape the release uses passes."""
    violations = binstall_violations(_GOOD)
    assert violations == [], f"the reviewed shape was refused: {violations}"
