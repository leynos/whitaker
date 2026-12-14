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
import re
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
DEFAULT_TSV = "# header\n0.2.11 abc 6.3.0 nightly-2026-05-28\n"


@dataclass(frozen=True)
class PublishWorkspace:
    """The repository and one test's temporary root."""

    repo_root: Path
    tmp_path: Path


@dataclass(frozen=True)
class PublishOptions:
    """How the fake release and download should be seeded for one run."""

    release_exists: bool = True
    release_manifests: dict[str, dict[str, Any]] | None = None
    download_fails: bool = False
    omitted_downloads: tuple[str, ...] = ()
    extra_manifests: dict[str, str] | None = None
    local_manifests: dict[str, dict[str, Any]] | None = None
    tsv: str = DEFAULT_TSV
    retained_generations: int | None = None


@dataclass(frozen=True)
class _FakePaths:
    """Where the fake executable, its state and its log live."""

    stub_dir: Path
    state: Path
    log: Path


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


_TOOLCHAIN_NAMED = re.compile(
    r"^manifest-(?P<toolchain>nightly-\d{4}-\d{2}-\d{2})-(?P<target>.+)\.json$"
)


def _manifest_parts(name: str) -> tuple[str, str]:
    """Return the toolchain and target a manifest asset's name carries.

    The legacy name `manifest-<target>.json` carries no toolchain, so it reports
    the pinned default; a toolchain-named manifest reports its own.
    """
    named = _TOOLCHAIN_NAMED.match(name)
    if named:
        return named["toolchain"], named["target"]
    return "nightly-2026-05-28", name.removeprefix("manifest-").removesuffix(".json")


def _default_manifest(name: str) -> dict[str, str]:
    """Return a valid manifest body for a seeded manifest asset."""
    toolchain, target = _manifest_parts(name)
    return {"git_sha": "old1234", "toolchain": toolchain, "target": target}


def _staged_manifest(name: str, local_assets: list[str]) -> dict[str, str]:
    """Return the body a staged manifest has when the producer wrote it.

    The producer names the archive it just built, so the fixture derives the
    staged manifest from the staged archive for that target. A manifest left
    naming the old archive would make the old archive referenced by the new
    generation and silently defeat the superseded-archive assertions.
    """
    named_toolchain, target = _manifest_parts(name)
    if not _TOOLCHAIN_NAMED.match(name):
        return _staged_legacy_manifest(target, local_assets) or _default_manifest(name)
    suffix = f"-{named_toolchain}-{target}.tar.zst"
    for asset in local_assets:
        if asset.startswith("whitaker-lints-") and asset.endswith(suffix):
            sha = asset.removeprefix("whitaker-lints-").removesuffix(suffix)
            return {"git_sha": sha, "toolchain": named_toolchain, "target": target}
    return _default_manifest(name)


def _staged_legacy_manifest(
    target: str, local_assets: list[str]
) -> dict[str, str] | None:
    """Return the body of the legacy manifest for the target's staged archive.

    The legacy name carries no toolchain, so the producer's bytes come from the
    archive staged for that target, whichever generation it belongs to. The
    newest staged generation wins when several are present, as it does in the
    producer, which writes the legacy manifest for the generation it builds.
    """
    pattern = re.compile(
        rf"^whitaker-lints-(?P<sha>[0-9a-z]+)-(?P<toolchain>nightly-\d{{4}}-\d{{2}}-\d{{2}})-{re.escape(target)}\.tar\.zst$"
    )
    staged = [match for asset in local_assets if (match := pattern.match(asset))]
    if not staged:
        return None
    newest = max(staged, key=lambda match: match["toolchain"])
    return {
        "git_sha": newest["sha"],
        "toolchain": newest["toolchain"],
        "target": target,
    }


def _manifest_content(
    name: str,
    overrides: dict[str, dict[str, Any]] | None,
    local_assets: list[str] | None,
) -> str:
    """Return one manifest's stored JSON, preserving an explicit empty body.

    An empty body is a manifest with every required field missing, which the
    publisher must reject; only an absent override falls back to a valid one.
    """
    body = (overrides or {}).get(name)
    if body is not None:
        return json.dumps(body)
    if local_assets is not None:
        return json.dumps(_staged_manifest(name, local_assets))
    return json.dumps(_default_manifest(name))


def _write_staged(
    workspace: Path, local_assets: list[str], options: PublishOptions
) -> None:
    """Write the staged assets and the asset list the script reads."""
    dist = workspace / "dist"
    dist.mkdir(parents=True)
    (dist / "release-assets.txt").write_text(
        "".join(f"dist/{name}\n" for name in local_assets), encoding="utf-8"
    )
    manifests = options.local_manifests
    for name in local_assets:
        content = (
            _manifest_content(name, manifests, local_assets)
            if name.startswith("manifest-")
            else "payload"
        )
        (dist / name).write_text(content, encoding="utf-8")


def _seed_state(
    state_path: Path, published: list[str], options: PublishOptions
) -> None:
    """Write the release state those published names describe.

    Asset contents are stored base64-encoded, as a real release stores bytes:
    an archive is not text, and a fake that decoded every asset would fail on
    the very archive the publisher uploads.
    """
    assets: dict[str, str] = {}
    for name in published:
        content = (
            _manifest_content(name, options.release_manifests, None)
            if name.startswith("manifest-")
            else "published payload"
        )
        assets[name] = _base64(content)
    state = {
        "exists": options.release_exists,
        "title": "",
        "notes": "",
        "assets": assets,
    }
    state_path.write_text(json.dumps(state), encoding="utf-8")


def _install_fake(tmp_path: Path) -> _FakePaths:
    """Write the fake `gh` and return its executable, state and log paths."""
    stub_dir = tmp_path / "bin"
    stub_dir.mkdir()
    stub = stub_dir / "gh"
    stub.write_text(f"#!{sys.executable}\n{FAKE_GH_SOURCE}", encoding="utf-8")
    stub.chmod(stub.stat().st_mode | stat.S_IXUSR)
    return _FakePaths(stub_dir, tmp_path / "release.json", tmp_path / "gh.log")


def _fake_env(paths: _FakePaths, options: PublishOptions) -> dict[str, str]:
    """Return the environment the publish script runs under."""
    env = os.environ | {
        "PATH": f"{paths.stub_dir}{os.pathsep}{os.environ['PATH']}",
        "FAKE_GH_STATE": str(paths.state),
        "FAKE_GH_LOG": str(paths.log),
        "FAKE_GH_DOWNLOAD_FAILS": "true" if options.download_fails else "false",
        "FAKE_GH_OMIT": " ".join(options.omitted_downloads),
        "FAKE_GH_EXTRA_MANIFESTS": json.dumps(
            {
                name: _base64(content)
                for name, content in (options.extra_manifests or {}).items()
            }
        ),
        "FAKE_GH_TSV": _base64(options.tsv),
        "GITHUB_REPOSITORY": "leynos/whitaker",
        "RELEASE_SHA": RELEASE_SHA,
        "RELEASE_SHORT_SHA": RELEASE_SHORT_SHA,
    }
    if options.retained_generations is not None:
        env["RETAINED_GENERATIONS"] = str(options.retained_generations)
    # A non-interactive bash sources BASH_ENV before the script runs. An agent
    # session may point it at a file that prepends its own `gh` shim to PATH,
    # which would shadow the fake and let a real client into the test.
    env.pop("BASH_ENV", None)
    return env


def _read_records(log_path: Path) -> list[dict[str, Any]]:
    """Return the structured records the fake appended."""
    return [
        json.loads(line)
        for line in log_path.read_text(encoding="utf-8").splitlines()
        if line
    ]


def run_publish(
    *,
    workspace: PublishWorkspace,
    local_assets: list[str],
    published: list[str],
    options: PublishOptions | None = None,
) -> PublishRun:
    """Run the real publish script against a seeded fake release."""
    chosen = options or PublishOptions()
    checkout = workspace.tmp_path / "workspace"
    _write_staged(checkout, local_assets, chosen)
    paths = _install_fake(workspace.tmp_path)
    _seed_state(paths.state, published, chosen)
    paths.log.write_text("", encoding="utf-8")
    result = subprocess.run(  # noqa: S603 - fixed argument vector
        ["bash", str(workspace.repo_root / "scripts" / SCRIPT_NAME)],  # noqa: S607 - PATH lookup intended
        cwd=checkout,
        capture_output=True,
        text=True,
        check=False,
        env=_fake_env(paths, chosen),
    )
    release = json.loads(paths.state.read_text(encoding="utf-8"))
    return PublishRun(
        result.returncode,
        result.stdout + result.stderr,
        _read_records(paths.log),
        release,
    )


def _base64(text: str) -> str:
    """Return the standard base64 encoding the `gh api --jq .content` emits."""
    return base64.b64encode(text.encode("utf-8")).decode("ascii")


class PublishFixture:
    """A callable binding the publish runner to one test's temporary paths."""

    def __init__(self, repo_root: Path, tmp_path: Path) -> None:
        """Bind the runner to the repository and one test's temporary root."""
        self._workspace = PublishWorkspace(repo_root, tmp_path)

    def __call__(
        self,
        *,
        local_assets: list[str],
        published: list[str],
        options: PublishOptions | None = None,
    ) -> PublishRun:
        """Run the publish script against a release seeded by these names."""
        return run_publish(
            workspace=self._workspace,
            local_assets=local_assets,
            published=published,
            options=options,
        )
