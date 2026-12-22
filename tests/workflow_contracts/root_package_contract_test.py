"""Contract for packaging the root CLI before the publish dry run.

The release publishes `whitaker-common`, `whitaker-installer`, and `whitaker`
in lockstep, so all three are packaged and verified together on a pull request
(D-11). The step runs the Makefile's `package-root-cli` target, a verified
multi-package `cargo package` that resolves the siblings through a local
staging registry, which is the same verification `cargo publish` runs at
release time. It runs in `linux-full` immediately before the publish dry run,
so a packaging regression names the crate that caused it instead of surfacing
as a confusing resolver failure in the dry run.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import shlex

from ubicloud_workflow_support import (
    REPOSITORY_ROOT,
    load_job,
    step_names,
    steps_by_name,
)

PACKAGE_STEP = "Package the root CLI"
PUBLISH_STEP = "Publish dry run"
PACKAGE_COMMAND = "make package-root-cli"
PACKAGE_TARGET = "package-root-cli"

#: The three crates the release publishes, which a pull request now verifies
#: package together (D-11).
VERIFIED_CRATES = ("whitaker-common", "whitaker-installer", "whitaker")


def test_the_root_cli_is_packaged_just_before_the_publish_dry_run() -> None:
    """Package the root CLI immediately before the dry run publishes."""
    names = step_names(load_job("linux-full"))
    assert PACKAGE_STEP in names, f"linux-full must run the {PACKAGE_STEP!r} step"

    package_index = names.index(PACKAGE_STEP)
    following = names[package_index + 1 : package_index + 2]
    assert following == [PUBLISH_STEP], (
        f"{PACKAGE_STEP!r} must immediately precede {PUBLISH_STEP!r}"
    )


def _make_recipe(target: str) -> str:
    """Return one Make target's recipe, blank lines included."""
    lines = (REPOSITORY_ROOT / "Makefile").read_text(encoding="utf-8").splitlines()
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


def test_the_package_step_uses_the_locked_manifest() -> None:
    """Pin the command, so the check cannot drift to an unlocked run."""
    step = steps_by_name(load_job("linux-full"))[PACKAGE_STEP]
    assert step.get("run") == PACKAGE_COMMAND, (
        "the root CLI package step must run the make package-root-cli target"
    )

    recipe = _make_recipe(PACKAGE_TARGET)
    assert "$(CARGO_LOCKED)" in recipe, "package-root-cli must stay locked"
    tokens = shlex.split(recipe)
    selectors = [
        tokens[index + 1] for index, token in enumerate(tokens[:-1]) if token == "-p"
    ]
    assert selectors == list(VERIFIED_CRATES), (
        "package-root-cli must select each verified crate with exact -p arguments"
    )
    assert "--no-verify" not in recipe, (
        "package-root-cli must verify every crate, so a packaging failure "
        "cannot first appear at a tag (D-11)"
    )
    assert "patch.crates-io" not in recipe, (
        "the verified multi-package package resolves siblings through a staging "
        "registry, not command-scoped patches"
    )
