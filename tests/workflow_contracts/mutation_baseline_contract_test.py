"""Guard the mutation caller's baseline recipe.

The scheduled mutation run tests each package with its default features.
Passing ``--all-features`` enabled ``dylint-driver`` across the workspace,
Cargo unified it into the lint crates' integration-test binaries, and those
binaries cannot link the compiler's ``rustc_private`` libraries: every shard of
run 33961579896 failed its baseline with 19 duplicate-dependency errors before
testing a mutant.

``make mutation-baseline`` therefore reproduces two baselines under the same
feature selection cargo-mutants uses: the root package's, and
``whitaker_lint_core``, the package whose integration-test binaries the
original run failed to link. The caller mutates ``--workspace``,
so these are the two shapes this guard can establish; the remaining packages
are each mutated with their own default features.
``lane_deduplication_contract_test`` records that execution as distinct from
the all-feature run; this module holds the recipe's shape: it selects the
caller's feature selection for the two packages the original failure reached.
The pull-request lane compiles the same test binaries through
``make mutation-baseline-build`` without running them.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import os
import re
import shlex
import subprocess
import tomllib
from pathlib import Path

import pytest
from mutation_features import feature_tokens, resolved_cargo
from ubicloud_workflow_support import REPOSITORY_ROOT, load_workflow

MAKEFILE = REPOSITORY_ROOT / "Makefile"
ROOT_MANIFEST = REPOSITORY_ROOT / "Cargo.toml"

#: The target the baseline recipe tests name.
MUTATION_BASELINE_TARGET = "mutation-baseline"

#: The package the original mutation run failed to link. Its default features
#: exclude `dylint-driver`, and its integration-test binaries are the ones the
#: all-feature configuration could not link.
LINT_CORE_PACKAGE = "whitaker_lint_core"


def _make_recipe(target: str, makefile: Path = MAKEFILE) -> str:
    """Return one Make target's recipe, blank lines included.

    Splitting on the first blank line would truncate the recipe, because Make
    permits a blank line inside one. A command placed after that line would
    then escape every assertion made about the recipe.
    """
    lines = makefile.read_text(encoding="utf-8").splitlines()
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


def _makefile_variable(name: str, makefile: Path = MAKEFILE) -> str:
    """Return one Makefile variable's raw definition."""
    text = makefile.read_text(encoding="utf-8")
    match = re.search(rf"^{name} \??= (.*)$", text, re.MULTILINE)
    assert match is not None, f"{name} must be defined in the Makefile"
    return match.group(1)


def _recipe_commands(target: str, makefile: Path = MAKEFILE) -> list[list[str]]:
    """Return each executable command line in a target's recipe, tokenized.

    ``$(CARGO)`` and ``$(CARGO_LOCKED)`` are resolved from their Makefile
    definitions, so the assertion reads the command Make would run rather
    than the spelling the recipe uses. A ``CARGO`` definition that appends
    arguments is refused, because the substitution would otherwise hide them,
    and so is Make's ``-`` prefix, which would ignore a failing baseline.

    >>> commands = _recipe_commands("mutation-baseline")
    >>> commands[0]
    ['cargo', 'test', '--locked', '-p', 'whitaker']
    >>> commands[1]
    ['cargo', 'test', '--locked', '-p', 'whitaker_lint_core']
    """
    cargo = resolved_cargo(_makefile_variable("CARGO", makefile))
    commands: list[list[str]] = []
    for line in _make_recipe(target, makefile).splitlines():
        command = line.strip()
        if not command or command.startswith("#"):
            continue
        assert not command.startswith("-"), (
            "mutation-baseline must not carry Make's ignore-error prefix; a "
            f"failing baseline would then pass the pull request: {command!r}"
        )
        command = command.lstrip("@+")
        if not command or command.startswith("#"):
            continue
        resolved = command.replace("$(CARGO)", cargo).replace(
            "$(CARGO_LOCKED)", _makefile_variable("CARGO_LOCKED", makefile)
        )
        commands.append(shlex.split(resolved, comments=True))
    return commands


def _root_package_name() -> str:
    """Return the root package's name from its manifest."""
    manifest = tomllib.loads(ROOT_MANIFEST.read_text(encoding="utf-8"))
    return manifest["package"]["name"]


_SYNTHETIC_DEFINITIONS = "CARGO ?= cargo\nCARGO_LOCKED ?= --locked\n\n"


def test_a_baseline_that_ignores_errors_is_refused(tmp_path: Path) -> None:
    """Make's `-` prefix would let a failing baseline pass the pull request."""
    makefile = tmp_path / "Makefile"
    makefile.write_text(
        _SYNTHETIC_DEFINITIONS
        + "mutation-baseline:\n\t-$(CARGO) test --locked -p whitaker\n",
        encoding="utf-8",
    )
    with pytest.raises(AssertionError, match="ignore-error"):
        _recipe_commands("mutation-baseline", makefile)


def test_a_blank_line_does_not_truncate_the_recipe(tmp_path: Path) -> None:
    """A command after a blank recipe line must still be asserted."""
    makefile = tmp_path / "Makefile"
    makefile.write_text(
        _SYNTHETIC_DEFINITIONS + "mutation-baseline:\n"
        "\t$(CARGO) test --locked -p whitaker\n"
        "\n"
        "\t$(CARGO) test --locked -p whitaker_lint_core\n",
        encoding="utf-8",
    )
    assert _recipe_commands("mutation-baseline", makefile) == [
        ["cargo", "test", "--locked", "-p", "whitaker"],
        ["cargo", "test", "--locked", "-p", "whitaker_lint_core"],
    ]


def test_the_mutation_baseline_recipe_selects_the_two_failing_packages() -> None:
    """The guard must cover the two shapes that failed, and nothing broader.

    The root package's baseline and the lint core's are the two shapes the
    pull request cannot otherwise link in the caller's configuration: the
    original run failed on the lint core's integration-test binaries, and the
    root package is the caller's own package. The caller mutates
    `--workspace`, so this guard covers those two rather than every package.
    `--locked` is this repository's addition; cargo-mutants itself adds
    `--verbose` and no lock flag.
    """
    expected = [
        ["cargo", "test", "--locked", "-p", _root_package_name()],
        ["cargo", "test", "--locked", "-p", LINT_CORE_PACKAGE],
    ]
    commands = _recipe_commands(MUTATION_BASELINE_TARGET)
    assert commands == expected, (
        "mutation-baseline must run each package's default-feature baseline "
        f"exactly; got {commands!r}"
    )


def test_the_mutation_baseline_matches_the_caller_feature_selection() -> None:
    """The guard must run the feature set the mutation caller selects."""
    caller = load_workflow("mutation-testing.yml")["jobs"]["mutation"]
    with_block = caller.get("with") or {}
    caller_features = feature_tokens(shlex.split(str(with_block.get("extra-args", ""))))
    for command in _recipe_commands(MUTATION_BASELINE_TARGET):
        recipe_features = feature_tokens(command)
        assert recipe_features == caller_features, (
            "mutation-baseline must select the same features as the mutation "
            f"caller's extra-args; caller {caller_features!r}, "
            f"recipe {recipe_features!r} in {command!r}"
        )


def test_mutation_baseline_build_compiles_both_packages_and_runs_nothing(
    tmp_path: Path,
) -> None:
    """``make mutation-baseline-build`` links the baselines without running them.

    The target runs against a stub Cargo, so the assertion reads what Make
    actually invokes: one compile-only command for each package, under the
    feature selection the mutation caller passes.
    """
    log = tmp_path / "cargo.log"
    cargo = tmp_path / "cargo"
    cargo.write_text(
        '#!/bin/sh\nprintf "%s\\n" "$*" >> "$CARGO_ARGUMENTS_LOG"\n', encoding="utf-8"
    )
    cargo.chmod(0o755)
    result = subprocess.run(
        ["make", "mutation-baseline-build", f"CARGO={cargo}"],
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        check=False,
        env=os.environ | {"CARGO_ARGUMENTS_LOG": str(log)},
        text=True,
    )
    assert result.returncode == 0, result.stderr

    commands = [line.split() for line in log.read_text(encoding="utf-8").splitlines()]
    packages = [command[command.index("-p") + 1] for command in commands]
    assert packages == [_root_package_name(), LINT_CORE_PACKAGE], (
        f"expected one build of each baseline package; got: {commands}"
    )
    caller = load_workflow("mutation-testing.yml")["jobs"]["mutation"]
    with_block = caller.get("with") or {}
    caller_features = feature_tokens(shlex.split(str(with_block.get("extra-args", ""))))
    for command in commands:
        assert command[0] == "test" and "--no-run" in command, (
            f"the twin must compile the tests and run none; got: {command}"
        )
        assert feature_tokens(command) == caller_features, (
            f"expected the caller's feature selection; got: {command}"
        )
