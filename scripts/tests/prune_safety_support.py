"""Shared fixtures and helpers for the prune-safety checker tests.

The checker and its rules module are loaded once here so both test modules
exercise the same module objects, and the archive fixtures stay in one place.
"""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
# The checker imports its sibling rules module by name, and an importlib load
# does not add the script's directory to sys.path the way direct execution
# does.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

rules = importlib.import_module("prune_safety_rules")

_SPEC = importlib.util.spec_from_file_location(
    "check_prune_safety", SCRIPTS / "check_prune_safety.py"
)
assert _SPEC is not None, "the checker script must have an import spec"
assert _SPEC.loader is not None, "the checker script must have a loader"
checker = importlib.util.module_from_spec(_SPEC)
sys.modules["check_prune_safety"] = checker
_SPEC.loader.exec_module(checker)

OLD_CRATES = ["alpha", "beta"]
TARGET = "x86_64-unknown-linux-gnu"
ARCHIVE = f"whitaker-lints-abc1234-nightly-2026-05-28-{TARGET}.tar.zst"


@dataclass(frozen=True)
class ArchiveSpec:
    """The target-specific parts of a staged archive fixture.

    ``members`` overrides the staged library file names for tests about names
    the target cannot produce; the manifest defaults to the same names.
    """

    toolchain: str = "nightly-2026-05-28"
    target: str = TARGET
    name: str | None = None
    members: tuple[str, ...] | None = None


def _publish(
    directory: Path,
    libraries: list[str],
    manifest: list[str] | None = None,
    spec: ArchiveSpec | None = None,
) -> None:
    """Write an archive holding ``libraries`` and its sidecar manifest."""
    chosen = spec or ArchiveSpec()
    directory.mkdir(exist_ok=True)
    prefix, extension = rules.library_affixes(chosen.target)
    staging = directory / "staging"
    staging.mkdir()
    names = (
        list(chosen.members)
        if chosen.members is not None
        else [f"{prefix}{crate}{extension}" for crate in libraries]
    )
    for name in names:
        (staging / name).write_bytes(b"x")
    archive = directory / (
        chosen.name
        or f"whitaker-lints-abc1234-{chosen.toolchain}-{chosen.target}.tar.zst"
    )
    subprocess.run(
        ["tar", "--zstd", "-cf", str(archive), "-C", str(staging), "."],
        check=True,
    )
    for name in names:
        (staging / name).unlink()
    staging.rmdir()
    files = names if manifest is None else manifest
    record = json.dumps(
        {
            "files": files,
            "toolchain": chosen.toolchain,
            "git_sha": "abc1234",
            "target": chosen.target,
        }
    )
    for manifest_name in (
        f"manifest-{chosen.toolchain}-{chosen.target}.json",
        f"manifest-{chosen.target}.json",
    ):
        (directory / manifest_name).write_text(record, encoding="utf-8")


def _check(repository: Path, directory: Path, tag: str = "v0.0.1") -> int:
    """Run the checker's entry point against ``directory`` and return its status."""
    return checker.main(
        ["--installer-tag", tag, "--repository", str(repository), str(directory)]
    )


def _check_snapshots(
    repository: Path, directory: Path, table: Path, tag: str = "v0.0.1"
) -> int:
    """Run the checker with a snapshot table and return its status."""
    return checker.main(
        [
            "--installer-tag",
            tag,
            "--repository",
            str(repository),
            "--snapshots-tsv",
            str(table),
            str(directory),
        ]
    )


def _table(tmp_path: Path, toolchain: str) -> Path:
    """Write a snapshot table mapping installer 0.0.1 to ``toolchain``."""
    table = tmp_path / "clippy-snapshots.tsv"
    table.write_text(f"# header\n0.0.1 abc 6.3.0 {toolchain}\n", encoding="utf-8")
    return table
