"""Contract tests for release archive selectors in the compatibility job.

The compatibility job extracts installer, CLI, and dependency archives with
shell globs. These tests expand every selector against plausible archive names
to prove that each matches exactly its intended set and cannot bleed across
package prefixes.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import fnmatch
import tomllib
import typing as typ

import pytest
from ubicloud_workflow_support import REPOSITORY_ROOT, load_workflow

TARGETS: typ.Final[tuple[str, ...]] = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)
WINDOWS: typ.Final[str] = "x86_64-pc-windows-msvc"
VERSIONS: typ.Final[tuple[str, ...]] = ("0.4.0", "0.4.0-rc.1+b.5")


def _release_scripts() -> str:
    """Return the release-compatibility job's combined scripts."""
    jobs = load_workflow("release.yml").get("jobs") or {}
    job = jobs.get("release-compatibility") or {}
    return "\n".join(
        str(step.get("run", "")) for step in (job.get("steps") or []) if "run" in step
    )


def _archive_names(package: str, version: str) -> list[str]:
    """Return the archive names one package publishes for every target."""
    return [
        f"{package}-{target}-v{version}." + ("zip" if target == WINDOWS else "tgz")
        for target in TARGETS
    ]


def _matching(glob: str, names: typ.Iterable[str]) -> list[str]:
    """Return the names a shell glob matches."""
    return [name for name in names if fnmatch.fnmatchcase(name, glob)]


def _release_globs() -> list[str]:
    """Return every ``dist/...`` glob the release workflow selects archives with."""
    scripts = _release_scripts()
    globs: list[str] = []
    for token in scripts.replace("\n", " ").split():
        if "dist/" in token and "*" in token:
            glob = token.split("dist/", 1)[1].strip("()\"'")
            globs.append(glob.replace('"', "").replace("'", ""))
    return globs


def _dependency_archives() -> dict[str, str]:
    """Return dependency package names mapped to their Linux archive names."""
    manifest = tomllib.loads(
        (REPOSITORY_ROOT / "installer/dependency-binaries.toml").read_text(
            encoding="utf-8"
        )
    )
    return {
        entry["package"]: (
            f"{entry['package']}-x86_64-unknown-linux-gnu-v{entry['version']}.tgz"
        )
        for entry in manifest["dependency_binaries"]
    }


def _expected_release_matches(glob: str, version: str) -> list[str]:
    """Return the exact release archives a selector must match."""
    if glob == "whitaker-installer-x86_64-unknown-linux-gnu-v*.tgz":
        return [f"whitaker-installer-x86_64-unknown-linux-gnu-v{version}.tgz"]
    if glob == "whitaker-x86_64-unknown-linux-gnu-v*.tgz":
        return [f"whitaker-x86_64-unknown-linux-gnu-v{version}.tgz"]
    raise AssertionError(f"unclassified release selector: {glob!r}")


@pytest.mark.parametrize("version", VERSIONS)
def test_every_release_glob_selects_one_package(version: str) -> None:
    """Each release selector matches exactly its intended archive set."""
    installer = _archive_names("whitaker-installer", version)
    cli = _archive_names("whitaker", version)
    release_archives = installer + cli
    dependency_archives = _dependency_archives()
    globs = _release_globs()
    assert set(globs) == {
        "whitaker-installer-x86_64-unknown-linux-gnu-v*.tgz",
        "whitaker-x86_64-unknown-linux-gnu-v*.tgz",
        "${package}-x86_64-unknown-linux-gnu-v*.tgz",
    }, f"unexpected release selectors: {globs!r}"
    for glob in globs:
        if "${package}" in glob:
            for package, expected_archive in dependency_archives.items():
                expanded = glob.replace("${package}", package)
                hits = _matching(expanded, list(dependency_archives.values()))
                assert hits == [expected_archive], (
                    f"dependency selector {expanded!r} must select exactly "
                    f"{expected_archive!r}, got {hits!r}"
                )
                assert not _matching(expanded, release_archives), (
                    f"dependency selector {expanded!r} must not match release archives"
                )
        else:
            expected = _expected_release_matches(glob, version)
            hits = _matching(glob, release_archives)
            assert hits == expected, (
                f"selector {glob!r} must match exactly {expected!r}, got {hits!r}"
            )


def test_the_naive_glob_would_match_both_packages() -> None:
    """Non-vacuity: a glob spanning both prefixes matches both packages."""
    script = _release_scripts()
    # A glob that lets the target segment span the `installer-` infix matches
    # both packages' names; the workflow selects each with its own exact
    # prefix, which cannot.
    naive = "whitaker-*gnu-v*.tgz"
    installer = _archive_names("whitaker-installer", "0.4.0")
    cli = _archive_names("whitaker", "0.4.0")
    assert _matching(naive, installer) and _matching(naive, cli), (
        "the naive glob must match both, so the exact glob is load-bearing"
    )
    assert "whitaker-installer-x86_64-unknown-linux-gnu-v*.tgz" in script, (
        "compatibility must select the installer archive with its exact prefix"
    )
