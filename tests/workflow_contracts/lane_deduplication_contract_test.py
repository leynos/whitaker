"""Execute the Rust test suite exactly once per pull request on Linux.

The coverage job is the single execution. `coverage-check` runs
`make coverage`, which reuses the `make test` recipe and swaps only the
driver to `cargo llvm-cov nextest`, so the instrumented run keeps one
package set, one feature set, and one target set. It then runs
`make test-doc`, because `cargo llvm-cov nextest` executes no doctests and
`--all-targets` excludes them. Those two steps together are one executed
set, not two lanes.

`linux-full` executes no tests at all. It survives as a job because
`main-required-checks` requires that context by name, and it carries the
formatting, spelling, Markdown, Mermaid, lint, Dylint, workflow-contract,
and packaging work. Its former uninstrumented run inside
`make publish-check` is gone.

The two remaining executions are not duplicates: `windows-compat` runs the
suite on a different platform, and `coverage-upload` runs it on `main`
pushes, never on the same event as `coverage-check`.

The coverage lane also runs `make mutation-baseline`, which executes the
root package's and `whitaker_lint_core`'s test binaries under their default
features, with the lane's `-D warnings` and none of the Dylint dynamic-linking
flags. That is not a second execution of the all-feature set: the root
package declares no features, the core package's ordinary pass uses Nextest
with `--no-default-features`, `make test` builds the root's test binaries
with the prefer-dynamic flags the baseline omits, and `test-root-lib` builds
only the root package's library, so the plain binaries the scheduled mutation
caller runs exist nowhere else. The step reproduces that caller's baselines,
so a feature or flag selection that stops those binaries linking fails a pull
request instead of a nightly run. The guard's own shape, including its
feature parity with the caller, is `mutation_baseline_contract_test`'s.

These tests fail if a second Linux execution appears, if the surviving gate
narrows what it executes, if the doctest half of that gate goes missing, or
if a test-executing lane is not recorded with the reason it is not a second
execution.

Run this contract with:

```sh
make test-workflow-contracts
```
"""

from __future__ import annotations

import re
import shlex
import typing as typ

from ubicloud_workflow_support import REPOSITORY_ROOT, all_jobs, load_job

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Iterable
    from pathlib import Path

import pytest

MAKEFILE = REPOSITORY_ROOT / "Makefile"

#: The flags every Rust test invocation in CI must carry. Narrowing any of
#: them shrinks the executed set behind the single surviving Linux gate.
REQUIRED_TEST_FLAGS = ("--workspace", "--all-targets", "--all-features")

#: `make test` itself, and not the unrelated `make test-*` helper targets
#: such as `test-glibc-baseline` and `test-workflow-contracts`.
MAKE_TEST = re.compile(r"\bmake test(?![-\w])")

#: The doctest half of the single execution.
MAKE_TEST_DOC = re.compile(r"\bmake test-doc\b")

#: The root package's default-feature baseline, which mirrors the scheduled
#: mutation caller. It is recorded as a test execution so that a lane adding
#: it must say why it is not a second execution of the all-feature set; the
#: guard's own shape is `mutation_baseline_contract_test`'s.
MAKE_MUTATION_BASELINE = re.compile(r"\bmake mutation-baseline\b")

#: The rewrite-materialization spike's tests. They live in a separate
#: workspace, so they are a Rust execution in their own right; a job that runs
#: them must be recorded below like any other.
MAKE_SPIKE_TEST = re.compile(r"\bmake spike-rewrite-test\b")
#: Commands whose presence in a job means that job executes the Rust suite.
#: `make test-doc` is deliberately absent: it is the second step of the
#: coverage lane's one executed set, not an execution of its own.
TEST_COMMANDS = (
    MAKE_TEST,
    MAKE_SPIKE_TEST,
    re.compile(r"\bmake coverage\b"),
    MAKE_MUTATION_BASELINE,
    re.compile(r"\bcargo(?:\s+\+\S+)?\s+test\b(?!\s+--doc)"),
    re.compile(r"\bnextest\s+run\b"),
    re.compile(r"\bllvm-cov\b"),
)

#: Every job permitted to execute the Rust suite, with the reason it is not
#: a second execution of the Linux coverage gate.
JUSTIFIED_TEST_LANES: dict[str, str] = {
    "coverage-check": "the single Linux pull-request execution",
    "coverage-upload": "the main-branch coverage writer, a different trigger",
    "windows-compat": "a different platform",
}

#: Both lanes that generate coverage must execute the identical set, so the
#: pull-request gate and the trunk baseline are comparable.
COVERAGE_LANES = ("coverage-check", "coverage-upload")


def _inline_scripts(job: dict[str, typ.Any]) -> str:
    """Return every inline shell script in a job, joined for substring checks.

    Unlike the shared helper, this tolerates a reusable-workflow call, which
    declares `uses` and no step list at all.
    """
    steps = job.get("steps")
    if not isinstance(steps, list):
        return ""
    return "\n".join(
        str(step.get("run", "")) for step in steps if isinstance(step, dict)
    )


def _jobs_matching(patterns: Iterable[re.Pattern[str]]) -> set[str]:
    """Return the names of jobs whose inline scripts match any pattern."""
    return {
        job_name
        for _, job_name, job in all_jobs()
        if any(pattern.search(_inline_scripts(job)) for pattern in patterns)
    }


def _make_recipe(target: str) -> str:
    """Return one Make target's recipe, blank lines included.

    Splitting on the first blank line would truncate the recipe, because Make
    permits a blank line inside one. A command placed after that line would
    then escape every assertion made about the recipe.
    """
    lines = _makefile_text().splitlines()
    start = next(
        (index for index, line in enumerate(lines) if line.startswith(f"{target}:")),
        None,
    )
    assert start is not None, f"{target} must be defined in the Makefile"
    body: list[str] = []
    for line in lines[start + 1 :]:
        if line and not line.startswith("\t"):
            break
        body.append(line)
    return "\n".join(body)


class MakefileReadError(OSError):
    """Raised when the Makefile cannot be read, naming it."""


def _makefile_text(path: Path = MAKEFILE) -> str:
    """Return the Makefile's text, or raise `MakefileReadError` naming it.

    The one read of the file, so a missing or undecodable Makefile fails
    every reading with the same error rather than whichever exception the
    failure happened to produce.
    """
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        message = f"cannot read the Makefile {path}: {error}"
        raise MakefileReadError(message) from error


def _pytest_collects_doctests(recipe: str) -> bool:
    r"""Return whether a pytest command in the recipe passes `--doctest-modules`.

    Only the executable command counts. Each line is split as the shell
    would split it, with comments dropped, so a recipe comment naming the
    flag, or the flag on another command, does not satisfy this.

    >>> _pytest_collects_doctests("\t$(UV) run pytest tests --doctest-modules\n")
    True
    >>> _pytest_collects_doctests("\t# --doctest-modules\n\t$(UV) run pytest tests\n")
    False
    """
    for line in recipe.splitlines():
        try:
            words = shlex.split(line.strip().lstrip("@-+"), comments=True)
        except ValueError:
            continue
        if "pytest" in words and "--doctest-modules" in words[words.index("pytest") :]:
            return True
    return False


def _makefile_variable(name: str) -> str:
    """Return one Makefile variable's raw definition."""
    text = _makefile_text()
    match = re.search(rf"^{re.escape(name)} \??= (.*)$", text, re.MULTILINE)
    assert match is not None, f"{name} must be defined in the Makefile"
    return match.group(1)


def test_only_one_linux_job_runs_the_coverage_gate() -> None:
    """A second Linux coverage lane would bill twice for one result."""
    gating = {
        job_name
        for job_name in ("coverage-check", "linux-full")
        if "make coverage" in _inline_scripts(load_job(job_name))
    }
    assert gating == {"coverage-check"}, (
        f"exactly one pull-request job may run the coverage gate, got {gating}"
    )


def test_dependency_fetch_is_not_a_test_execution() -> None:
    """The shared online preparation step does not count as a test lane."""
    assert not any(pattern.search("make fetch") for pattern in TEST_COMMANDS)


def test_no_linux_job_adds_a_plain_test_step() -> None:
    """A test-only Linux step adds nothing over the instrumented run."""
    offenders = sorted(
        job_name
        for job_name in ("coverage-check", "linux-full", "coverage-upload")
        if MAKE_TEST.search(_inline_scripts(load_job(job_name)))
    )
    assert not offenders, (
        "the coverage lane already executes this set on Linux; "
        f"remove the redundant test step from {offenders}"
    )


def test_linux_full_executes_no_tests() -> None:
    """The lint lane carries no execution of its own, instrumented or not."""
    scripts = _inline_scripts(load_job("linux-full"))
    executing = sorted(
        pattern.pattern for pattern in TEST_COMMANDS if pattern.search(scripts)
    )
    assert not executing, (
        "linux-full must run lint, format, and packaging work only; "
        f"it still executes {executing}"
    )


def test_linux_full_and_windows_compat_remain_emitted() -> None:
    """`main-required-checks` requires both contexts by job name.

    Removing either job, or renaming its context with an explicit `name` or a
    matrix, would leave the ruleset waiting for a context that never arrives.
    """
    for job_name in ("linux-full", "windows-compat"):
        job = load_job(job_name)
        assert "name" not in job, (
            f"{job_name} must keep its job id as its required check context"
        )
        assert "strategy" not in job, (
            f"{job_name} must not become a matrix job; that renames its context"
        )


@pytest.mark.parametrize("job_name", COVERAGE_LANES)
def test_each_coverage_lane_runs_the_doctests(job_name: str) -> None:
    """Doctests are the half of the executed set nextest cannot reach."""
    assert MAKE_TEST_DOC.search(_inline_scripts(load_job(job_name))), (
        f"{job_name} must run the doctests; no other lane executes them"
    )


def test_the_doctest_lane_covers_the_whole_documented_surface() -> None:
    """The doctest flags must not narrow below the whole workspace.

    Crates that link `rustc_private` are excluded because a doctest is
    compiled as its own crate and cannot load them, not because their
    documentation is exempt.
    """
    flags = _makefile_variable("DOCTEST_CARGO_FLAGS")
    for flag in ("--workspace", "--all-features"):
        assert flag in flags, f"DOCTEST_CARGO_FLAGS must keep {flag}; got {flags!r}"


def test_the_contract_lane_collects_its_own_examples() -> None:
    """A docstring example nothing runs is a claim, not a test.

    The reader in this package carries worked examples of what a
    duration converts to, and until this flag was added pytest collected
    the test modules and skipped every example in the package: chutoro
    #263 found one that had never been true. The recipe is matched
    rather than any mention of the flag, so a comment naming it does not
    satisfy this.
    """
    recipe = _make_recipe("test-workflow-contracts")
    assert _pytest_collects_doctests(recipe), (
        f"the workflow-contracts lane must collect docstring examples; got {recipe!r}"
    )


@pytest.mark.parametrize(
    ("recipe", "expected"),
    [
        pytest.param(
            "\t@$(UV) run --with 'pytest>=8' pytest tests --doctest-modules -q\n",
            True,
            id="the-flag-on-the-pytest-command",
        ),
        pytest.param(
            "\t# --doctest-modules\n\t$(UV) run pytest tests -q\n",
            False,
            id="the-flag-in-a-recipe-comment",
        ),
        pytest.param(
            "\t$(UV) run pytest tests -q # --doctest-modules\n",
            False,
            id="the-flag-in-a-trailing-comment",
        ),
        pytest.param(
            "\techo --doctest-modules\n\t$(UV) run pytest tests -q\n",
            False,
            id="the-flag-on-another-command",
        ),
    ],
)
def test_only_the_pytest_command_carries_the_doctest_flag(
    recipe: str, *, expected: bool
) -> None:
    """A comment or another command naming the flag collects nothing."""
    assert _pytest_collects_doctests(recipe) is expected, (
        f"{recipe!r} must read as {'collecting' if expected else 'not collecting'} "
        f"docstring examples"
    )


def test_an_unreadable_makefile_names_itself(tmp_path: Path) -> None:
    """A Makefile that cannot be read fails with the reader's own error."""
    with pytest.raises(MakefileReadError, match=r"cannot read the Makefile"):
        _makefile_text(tmp_path / "Makefile")
    undecodable = tmp_path / "bad"
    undecodable.write_bytes(b"test:\n\t\xff\n")
    with pytest.raises(MakefileReadError, match=r"cannot read the Makefile"):
        _makefile_text(undecodable)


def test_publish_check_no_longer_executes_the_suite() -> None:
    """Its uninstrumented run was the second Linux execution."""
    recipe = _make_recipe("publish-check")
    assert "nextest run" not in recipe, (
        "publish-check must not re-run the suite the coverage lane executed"
    )


def test_windows_keeps_its_own_platform_lane() -> None:
    """Platform coverage is not duplication, so the Windows lane stays."""
    scripts = _inline_scripts(load_job("windows-compat"))
    assert MAKE_TEST.search(scripts), (
        "the Windows lane must keep running the suite on its own platform"
    )


def test_coverage_reuses_the_plain_test_recipe() -> None:
    """The instrumented run must not drift from the run it replaced."""
    recipe = _make_recipe("coverage")
    assert "$(MAKE) test" in recipe and "TEST_RUNNER=" in recipe, (
        "coverage must delegate to the test recipe rather than restate it"
    )
    assert "llvm-cov nextest" in recipe, (
        "coverage must swap only the driver, not the executed set"
    )


@pytest.mark.parametrize("flag", REQUIRED_TEST_FLAGS)
def test_the_surviving_gate_executes_the_whole_workspace(flag: str) -> None:
    """The single Linux gate must keep the full package, target, feature set."""
    cargo_flags = _makefile_variable("CARGO_FLAGS")
    assert flag in cargo_flags, f"CARGO_FLAGS must keep {flag}; got {cargo_flags!r}"
    test_flags = _makefile_variable("TEST_CARGO_FLAGS")
    assert "$(CARGO_FLAGS)" in test_flags, (
        "the test flags must derive from CARGO_FLAGS so every lane agrees"
    )


def test_no_unrecorded_job_executes_the_test_suite() -> None:
    """A new test-executing lane must state why it is not a second execution."""
    unrecorded = sorted(_jobs_matching(TEST_COMMANDS) - set(JUSTIFIED_TEST_LANES))
    assert not unrecorded, (
        "each job that executes tests must be recorded with the reason it is "
        f"not a second execution of the Linux coverage gate: {unrecorded}"
    )


#: The two targets that reach the `test` recipe without running what it builds.
#: `coverage-build` swaps in a compile-only Cargo stand-in, and
#: `trybuild-contracts` narrows the executed set to compile contracts. The
#: rewrite spike drives nested Cargo builds through its own toolchain, so it
#: would either fail or measure the wrong thing in both.
SPIKE_EXCLUDED_TARGETS = ("coverage-build", "trybuild-contracts")


@pytest.mark.parametrize("target", SPIKE_EXCLUDED_TARGETS)
def test_the_non_executing_lanes_skip_the_rewrite_spike(target: str) -> None:
    """A lane that compiles and runs nothing must not run the spike."""
    recipe = _make_recipe(target)
    assert "SPIKE_REWRITE_TEST=0" in recipe, (
        f"{target} must clear SPIKE_REWRITE_TEST; its stand-in runs nothing, "
        "so the spike would either fail or measure the wrong thing"
    )


def test_the_plain_test_recipe_consults_the_spike_switch() -> None:
    """The switch only works if the recipe it guards reads it.

    `SPIKE_REWRITE_TEST` defaults to 1 and `coverage` leaves it there, so the
    spike runs once, uninstrumented, in the Linux coverage lane — which is
    Linux's single test execution.
    """
    recipe = _make_recipe("test")
    assert "spike-rewrite-test" in recipe, (
        "the test recipe must run the spike so the coverage lane reaches it"
    )
    assert "SPIKE_REWRITE_TEST" in recipe, (
        "the test recipe must gate the spike on SPIKE_REWRITE_TEST"
    )
    switch = _makefile_variable("SPIKE_REWRITE_TEST")
    assert switch.strip() == "1", (
        f"SPIKE_REWRITE_TEST must default to 1 so Linux runs the spike; got {switch!r}"
    )
