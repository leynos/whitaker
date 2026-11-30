"""Stage an `act` rehearsal of the rolling release's guard and publisher.

The workflow contract tests read the parsed workflow, so they can prove that
the guard step precedes the publisher and shares its condition. They cannot
prove that a failing guard actually stops the upload: a runner that ignores a
failed step's status would pass them. This module builds a single-job workflow
from the real steps' `name`, `if`, `env` and `run`, so the rehearsal runs the
same commands GitHub runs, and stages a synthetic installer tag and release so
both steps have real inputs.

Everything the rehearsal needs lives in one temporary checkout, which `act`
bind-mounts: the scripts under test, `dist/` with one archive and manifest, a
bare origin holding the installer tag, a seeded release state, and a
fail-closed `gh` fake installed through `$GITHUB_PATH`. Mutations the fake
performs are appended to a JSONL log in the checkout, where the host test can
read them.
"""

from __future__ import annotations

import base64
import json
import shutil
import subprocess
import typing as typ
from dataclasses import dataclass
from pathlib import Path

from ruamel.yaml import YAML
from ruamel.yaml.scalarstring import LiteralScalarString

from tests.workflows.publish_release_fake_gh import FAKE_GH_SOURCE, MUTATIONS
from tests.workflows.rolling_release_workflow_test_support import (
    _find_step_by_name,
    _get_job_dict,
    _load_workflow_mapping,
)
from tests.workflows.act_runtime import run_act_job, workflow_runtime_is_ready
from tests.workflows.workflow_paths import REPO_ROOT, WORKFLOW_PATH

GUARD_STEP = "Check the archives against the oldest installer's behaviour"
PUBLISH_STEP = "Republish the rolling release in place"
FAKE_GH_STEP = "Install the fail-closed gh fake"
TOOLCHAIN = "nightly-2026-05-28"
SHA = "abc1234"
TARGET = "x86_64-unknown-linux-gnu"
SUITE = "whitaker_suite"
#: The standalone crates the synthetic installer knows how to prune by name.
STANDALONE_MEMBERS = ("alpha", "beta")
KNOWN_MEMBERS = (*STANDALONE_MEMBERS, SUITE)
UNKNOWN_MEMBER = "newcomer"


@dataclass(frozen=True)
class Rehearsal:
    """One staged rehearsal checkout and the paths the host asserts on."""

    checkout: Path
    workflow_path: Path
    installer_tag: str
    mutations_path: Path

    def records(self) -> list[dict[str, typ.Any]]:
        """Return every invocation the fake recorded, if any."""
        if not self.mutations_path.is_file():
            return []
        return [
            json.loads(line)
            for line in self.mutations_path.read_text(encoding="utf-8").splitlines()
            if line
        ]

    def mutations(self) -> list[dict[str, typ.Any]]:
        """Return only the invocations that changed the release."""
        return [record for record in self.records() if record["kind"] in MUTATIONS]


def _run(argv: list[str], *, cwd: Path | None = None) -> None:
    """Run a fixed host command, surfacing its stderr on failure."""
    completed = subprocess.run(  # noqa: S603 - fixed argument vector
        argv, cwd=cwd, check=False, capture_output=True, text=True
    )
    if completed.returncode != 0:
        raise AssertionError(
            f"{argv[0]} failed ({completed.returncode}):\n{completed.stderr}"
        )


def _git(cwd: Path, *arguments: str) -> None:
    """Run git in ``cwd`` with a fixed identity."""
    _run(
        [
            "git",
            "-C",
            str(cwd),
            "-c",
            "user.name=rehearsal",
            "-c",
            "user.email=rehearsal@example.invalid",
            *arguments,
        ]
    )


def _installer_tag() -> str:
    """Return the installer tag the real workflow pins."""
    mapping = _load_workflow_mapping(WORKFLOW_PATH.read_text(encoding="utf-8"))
    env = mapping.get("env")
    assert isinstance(env, dict), "the real workflow must declare an env mapping"
    tag = env.get("OLDEST_INSTALLER_TAG")
    assert isinstance(tag, str), "the real workflow must pin OLDEST_INSTALLER_TAG"
    return tag


def _copy_scripts(checkout: Path) -> None:
    """Copy the scripts under test from the working tree."""
    scripts = checkout / "scripts"
    scripts.mkdir(parents=True)
    for name in ("check_prune_safety.py", "prune_safety_rules.py"):
        shutil.copy2(REPO_ROOT / "scripts" / name, scripts / name)
    shutil.copy2(
        REPO_ROOT / "scripts" / "publish-rolling-release.sh",
        scripts / "publish-rolling-release.sh",
    )


def _stage_dist(checkout: Path, *, unsafe: bool) -> None:
    """Write one archive, its sidecar manifest and the asset list."""
    dist = checkout / "dist"
    dist.mkdir()
    staging = checkout / "staging"
    staging.mkdir()
    crates = [*KNOWN_MEMBERS, *((UNKNOWN_MEMBER,) if unsafe else ())]
    members = [f"lib{crate}.so" for crate in crates]
    for member in members:
        (staging / member).write_bytes(b"x")
    archive = f"whitaker-lints-{SHA}-{TOOLCHAIN}-{TARGET}.tar.zst"
    _run(
        ["tar", "--zstd", "-cf", str(dist / archive), "-C", str(staging), "."],
    )
    shutil.rmtree(staging)
    (dist / f"manifest-{TARGET}.json").write_text(
        json.dumps(
            {
                "files": members,
                "git_sha": SHA,
                "toolchain": TOOLCHAIN,
                "target": TARGET,
            }
        ),
        encoding="utf-8",
    )
    (dist / "release-assets.txt").write_text(
        f"dist/{archive}\ndist/manifest-{TARGET}.json\n", encoding="utf-8"
    )


def _commit_checkout(checkout: Path) -> None:
    """Make the checkout a repository with one commit for `rev-parse`."""
    _git(checkout, "init", "-q", "-b", "main")
    _git(checkout, "add", "scripts")
    _git(checkout, "commit", "-q", "-m", "rehearsal checkout")


def _stage_tag(checkout: Path, tag: str) -> None:
    """Create a bare origin whose ``tag`` lists the known crates."""
    bare = checkout / ".act-origin.git"
    _run(["git", "init", "--bare", "-q", str(bare)])
    work = checkout.parent / "origin-work"
    work.mkdir()
    resolution = work / "installer" / "src"
    resolution.mkdir(parents=True)
    names = ", ".join(f'"{crate}"' for crate in STANDALONE_MEMBERS)
    (resolution / "resolution.rs").write_text(
        f"pub const LINT_CRATES: &[&str] = &[{names}];\n", encoding="utf-8"
    )
    _git(work, "init", "-q", "-b", "main")
    _git(work, "add", "installer")
    _git(work, "commit", "-q", "-m", "installer")
    _git(work, "tag", tag)
    _git(work, "remote", "add", "origin", str(bare))
    _git(work, "push", "-q", "origin", f"refs/tags/{tag}")


def _seed_release(checkout: Path) -> None:
    """Seed a release with one older archive and its manifest."""
    state_dir = checkout / ".act-state"
    state_dir.mkdir()
    old_archive = f"whitaker-lints-old1234-{TOOLCHAIN}-{TARGET}.tar.zst"
    old_manifest = {
        "git_sha": "old1234",
        "toolchain": TOOLCHAIN,
        "target": TARGET,
    }
    (state_dir / "release.json").write_text(
        json.dumps(
            {
                "exists": True,
                "title": "",
                "notes": "",
                "assets": {
                    old_archive: base64.b64encode(b"old payload").decode("ascii"),
                    f"manifest-{TARGET}.json": base64.b64encode(
                        json.dumps(old_manifest).encode("utf-8")
                    ).decode("ascii"),
                },
            }
        ),
        encoding="utf-8",
    )


def _fake_step() -> dict[str, typ.Any]:
    """Return the step that installs the fake `gh` through `$GITHUB_PATH`."""
    script = "\n".join(
        [
            "set -euo pipefail",
            'bin="${GITHUB_WORKSPACE}/.act-bin"',
            'mkdir -p "${bin}"',
            "{",
            "  printf '%s\\n' '#!/usr/bin/env python3'",
            "  cat <<'FAKE_GH_PROGRAM'",
            FAKE_GH_SOURCE.strip(),
            "FAKE_GH_PROGRAM",
            '} > "${bin}/gh"',
            'chmod +x "${bin}/gh"',
            'printf \'%s\\n\' "${bin}" >> "${GITHUB_PATH}"',
            "",
        ]
    )
    return {"name": FAKE_GH_STEP, "run": LiteralScalarString(script)}


def _copy_step(step: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Copy the fields the real step needs to keep its behaviour."""
    copied = {key: step[key] for key in ("name", "if", "env", "run") if key in step}
    copied["run"] = LiteralScalarString(copied["run"])
    return copied


def _real_steps() -> tuple[dict[str, typ.Any], dict[str, typ.Any]]:
    """Return the guard and publisher steps from the real workflow."""
    mapping = _load_workflow_mapping(WORKFLOW_PATH.read_text(encoding="utf-8"))
    jobs = _get_job_dict(mapping, "jobs")
    publish = _get_job_dict(jobs, "publish")
    steps = publish.get("steps")
    guard = _find_step_by_name(steps, GUARD_STEP)
    publisher = _find_step_by_name(steps, PUBLISH_STEP)
    assert guard is not None, f"the real workflow lacks the {GUARD_STEP!r} step"
    assert publisher is not None, f"the real workflow lacks the {PUBLISH_STEP!r} step"
    return guard, publisher


def _workflow_document(
    *,
    tag: str,
    guard: dict[str, typ.Any],
    publisher: dict[str, typ.Any],
) -> dict[str, typ.Any]:
    """Return the generated single-job rehearsal workflow."""
    tsv = f"# header\n{tag.removeprefix('v')} abc 6.3.0 {TOOLCHAIN}\n"
    workspace = "${{ github.workspace }}"
    return {
        "name": "Rolling release guard rehearsal",
        "on": {"workflow_dispatch": None},
        "env": {
            "OLDEST_INSTALLER_TAG": tag,
            "GH_TOKEN": "dummy-token",
            "GITHUB_REPOSITORY": "leynos/whitaker",
            "FAKE_GH_STATE": f"{workspace}/.act-state/release.json",
            "FAKE_GH_LOG": f"{workspace}/.act-state/mutations.log",
            "FAKE_GH_TSV": base64.b64encode(tsv.encode("utf-8")).decode("ascii"),
            "FAKE_GH_EXTRA_MANIFESTS": "{}",
        },
        "jobs": {
            "publish": {
                "runs-on": "ubuntu-latest",
                "steps": [
                    {
                        "name": "Point origin at the synthetic installer tag",
                        "run": LiteralScalarString(
                            "set -euo pipefail\n"
                            "git config --global --add safe.directory '*'\n"
                            "git remote remove origin 2>/dev/null || true\n"
                            'git remote add origin "file://${GITHUB_WORKSPACE}/'
                            '.act-origin.git"\n'
                        ),
                    },
                    {
                        "name": "Setup uv",
                        "uses": (
                            "astral-sh/setup-uv@"
                            "20cfd1bf945f4377ade1205e4dbc17946fc9a30d"
                        ),
                        "with": {"python-version": "3.13"},
                    },
                    _fake_step(),
                    {
                        "name": "Stub the assets gate",
                        "id": "assets",
                        "run": 'echo "has_assets=true" >> "${GITHUB_OUTPUT}"',
                    },
                    {
                        "name": "Stub the forced-rebuild preflight",
                        "id": "forced_rebuild",
                        "run": "echo 'the preflight passed'",
                    },
                    _copy_step(guard),
                    _copy_step(publisher),
                ],
            }
        },
    }


def prepare_rehearsal(
    tmp_path: Path,
    *,
    unsafe: bool,
    always_publisher: bool = False,
) -> Rehearsal:
    """Stage a checkout and workflow for one rehearsal run."""
    checkout = tmp_path / "checkout"
    checkout.mkdir()
    _copy_scripts(checkout)
    _stage_dist(checkout, unsafe=unsafe)
    _commit_checkout(checkout)
    tag = _installer_tag()
    _stage_tag(checkout, tag)
    _seed_release(checkout)
    guard, publisher = _real_steps()
    if always_publisher:
        publisher = dict(publisher)
        publisher["if"] = f"always() && {publisher.get('if', '')}".rstrip()
    document = _workflow_document(tag=tag, guard=guard, publisher=publisher)
    workflow_path = checkout / "rehearsal-workflow.yml"
    yaml = YAML()
    with workflow_path.open("w", encoding="utf-8") as handle:
        yaml.dump(document, handle)
    return Rehearsal(
        checkout=checkout,
        workflow_path=workflow_path,
        installer_tag=tag,
        mutations_path=checkout / ".act-state" / "mutations.log",
    )


def run_rehearsal(rehearsal: Rehearsal) -> tuple[int, str]:
    """Run the generated publish job through `act`."""
    return run_act_job(
        workflow_path=rehearsal.workflow_path,
        job_id="publish",
        workdir=rehearsal.checkout,
    )


def runtime_is_ready(rehearsal: Rehearsal) -> bool:
    """Return whether `act` can list the generated workflow."""
    return workflow_runtime_is_ready(
        workflow_path=rehearsal.workflow_path,
        job_id="publish",
        workdir=rehearsal.checkout,
    )
