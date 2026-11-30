"""A stateful `gh release` fake and runner for the publish-script tests.

The publish script protects a release by reading back the state its own
commands produced: it lists the assets, uploads, downloads every manifest, and
only then deletes superseded archives. A logging stub cannot answer those
reads with what an earlier command did, so a test of the clean-up would assert
the commands sent rather than the state a consumer would see.

This module keeps the fake release in a JSON file and implements exactly the
subcommands the script uses. It fails on any other command, because a script
change that reaches a new `gh` surface must be taught to the fake rather than
silently recorded as a success. Each invocation is appended to a JSONL log as
structured argv; mutations are also mirrored into the release state.

The fake is installed as `gh` on the test's `PATH`; it is a Python script with
the running interpreter's own path in its shebang, so it needs no PATH of its
own beyond the tools the publish script already uses.
"""

from __future__ import annotations

import base64
import json
import os
import shlex
import stat
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from tests.workflows.publish_release_fake_gh import FAKE_GH_SOURCE, MUTATIONS

SCRIPT_NAME = "publish-rolling-release.sh"
RELEASE_SHA = "0123456789abcdef0123456789abcdef01234567"
RELEASE_SHORT_SHA = "0123456"


@dataclass(frozen=True)
class PublishRun:
    """One recorded execution of the publish script against the fake."""

    returncode: int
    stdout: str
    records: list[dict[str, Any]]
    release: dict[str, Any]

    @property
    def commands(self) -> list[str]:
        """Return each recorded invocation as one shell-like line."""
        return [
            shlex.join([str(item) for item in record["argv"]])
            for record in self.records
        ]

    def matching(self, *fragments: str) -> list[str]:
        """Return the recorded commands containing every fragment."""
        return [
            command
            for command in self.commands
            if all(fragment in command for fragment in fragments)
        ]

    def mutations(self) -> list[dict[str, Any]]:
        """Return the recorded invocations that changed the release."""
        return [record for record in self.records if record["kind"] in MUTATIONS]


def _default_manifest(name: str) -> dict[str, str]:
    """Return a valid manifest body for a seeded manifest asset."""
    target = name.removeprefix("manifest-").removesuffix(".json")
    return {
        "git_sha": "old1234",
        "toolchain": "nightly-2026-05-28",
        "target": target,
    }


def _staged_manifest(name: str, local_assets: list[str]) -> dict[str, str]:
    """Return the body a staged manifest has when the producer wrote it.

    The producer names the archive it just built, so the fixture derives the
    staged manifest from the staged archive for that target. A manifest left
    naming the old archive would make the old archive referenced by the new
    generation and silently defeat the superseded-archive assertions.
    """
    target = name.removeprefix("manifest-").removesuffix(".json")
    suffix = f"-{target}.tar.zst"
    for asset in local_assets:
        if asset.startswith("whitaker-lints-") and asset.endswith(suffix):
            middle = asset.removeprefix("whitaker-lints-").removesuffix(suffix)
            sha, _, toolchain = middle.partition("-")
            return {"git_sha": sha, "toolchain": toolchain, "target": target}
    return _default_manifest(name)


def _seed_state(
    published: list[str], release_manifests: dict[str, dict[str, Any]] | None
) -> dict[str, Any]:
    """Return the release state those published names describe.

    Asset contents are stored base64-encoded, as a real release stores bytes:
    an archive is not text, and a fake that decoded every asset would fail on
    the very archive the publisher uploads.
    """
    assets: dict[str, str] = {}
    for name in published:
        if name.startswith("manifest-"):
            body = (release_manifests or {}).get(name)
            content = json.dumps(body or _default_manifest(name))
        else:
            content = "published payload"
        assets[name] = _base64(content)
    return {"exists": True, "title": "", "notes": "", "assets": assets}


def _install_fake(tmp_path: Path) -> tuple[Path, Path, Path]:
    """Write the fake `gh` and return (bin dir, state path, log path)."""
    stub_dir = tmp_path / "bin"
    stub_dir.mkdir()
    stub = stub_dir / "gh"
    stub.write_text(f"#!{sys.executable}\n{FAKE_GH_SOURCE}", encoding="utf-8")
    stub.chmod(stub.stat().st_mode | stat.S_IXUSR)
    return stub_dir, tmp_path / "release.json", tmp_path / "gh.log"


def run_publish(
    *,
    repo_root: Path,
    tmp_path: Path,
    local_assets: list[str],
    published: list[str],
    release_exists: bool = True,
    release_manifests: dict[str, dict[str, Any]] | None = None,
    download_fails: bool = False,
    omitted_downloads: list[str] | None = None,
    extra_manifests: dict[str, str] | None = None,
    local_manifests: dict[str, dict[str, Any]] | None = None,
    tsv: str = "# header\n0.2.11 abc 6.3.0 nightly-2026-05-28\n",
) -> PublishRun:
    """Run the real publish script against a seeded fake release."""
    workspace = tmp_path / "workspace"
    dist = workspace / "dist"
    dist.mkdir(parents=True, exist_ok=True)
    (dist / "release-assets.txt").write_text(
        "".join(f"dist/{name}\n" for name in local_assets), encoding="utf-8"
    )
    for name in local_assets:
        content = (
            json.dumps(
                (local_manifests or {}).get(name)
                or _staged_manifest(name, local_assets)
            )
            if name.startswith("manifest-")
            else "payload"
        )
        (dist / name).write_text(content, encoding="utf-8")
    stub_dir, state_path, log_path = _install_fake(tmp_path)
    state = _seed_state(published, release_manifests)
    state["exists"] = release_exists
    state_path.write_text(json.dumps(state), encoding="utf-8")
    log_path.write_text("", encoding="utf-8")

    env = os.environ | {
        "PATH": f"{stub_dir}{os.pathsep}{os.environ['PATH']}",
        "FAKE_GH_STATE": str(state_path),
        "FAKE_GH_LOG": str(log_path),
        "FAKE_GH_DOWNLOAD_FAILS": "true" if download_fails else "false",
        "FAKE_GH_OMIT": " ".join(omitted_downloads or []),
        "FAKE_GH_EXTRA_MANIFESTS": json.dumps(
            {
                name: _base64(content)
                for name, content in (extra_manifests or {}).items()
            }
        ),
        "FAKE_GH_TSV": _base64(tsv),
        "GITHUB_REPOSITORY": "leynos/whitaker",
        "RELEASE_SHA": RELEASE_SHA,
        "RELEASE_SHORT_SHA": RELEASE_SHORT_SHA,
    }
    # A non-interactive bash sources BASH_ENV before the script runs. An agent
    # session may point it at a file that prepends its own `gh` shim to PATH,
    # which would shadow the fake and let a real client into the test.
    env.pop("BASH_ENV", None)
    result = subprocess.run(  # noqa: S603 - fixed argument vector
        ["bash", str(repo_root / "scripts" / SCRIPT_NAME)],  # noqa: S607 - PATH lookup intended
        cwd=workspace,
        capture_output=True,
        text=True,
        check=False,
        env=env,
    )
    records = [
        json.loads(line)
        for line in log_path.read_text(encoding="utf-8").splitlines()
        if line
    ]
    release = json.loads(state_path.read_text(encoding="utf-8"))
    return PublishRun(
        result.returncode, result.stdout + result.stderr, records, release
    )


def _base64(text: str) -> str:
    """Return the standard base64 encoding the `gh api --jq .content` emits."""
    return base64.b64encode(text.encode("utf-8")).decode("ascii")


class PublishFixture:
    """A callable binding the publish runner to one test's temporary paths."""

    def __init__(self, repo_root: Path, tmp_path: Path) -> None:
        """Bind the runner to the repository and one test's temporary root."""
        self._repo_root = repo_root
        self._tmp_path = tmp_path

    def __call__(
        self,
        *,
        local_assets: list[str],
        published: list[str],
        release_exists: bool = True,
        release_manifests: dict[str, dict[str, Any]] | None = None,
        download_fails: bool = False,
        omitted_downloads: list[str] | None = None,
        extra_manifests: dict[str, str] | None = None,
        local_manifests: dict[str, dict[str, Any]] | None = None,
    ) -> PublishRun:
        """Run the publish script against a release seeded by these names."""
        return run_publish(
            repo_root=self._repo_root,
            tmp_path=self._tmp_path,
            local_assets=local_assets,
            published=published,
            release_exists=release_exists,
            release_manifests=release_manifests,
            download_fails=download_fails,
            omitted_downloads=omitted_downloads,
            extra_manifests=extra_manifests,
            local_manifests=local_manifests,
        )
