"""Test the prune-safety checker's pure naming and toolchain rules.

Run with ``make test-prune-safety``.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from prune_safety_support import (
    OLD_CRATES,
    TARGET,
    ArchiveSpec,
    _check,
    _check_snapshots,
    _publish,
    _table,
    checker,
    rules,
)


def test_windows_library_with_lib_prefix_is_not_mistaken_for_a_known_crate() -> None:
    """The installer prunes ``alpha@...dll``, not a Windows ``libalpha.dll``."""
    windows = "x86_64-pc-windows-msvc"
    assert rules.crate_of_entry("libalpha.dll", windows) == "libalpha"
    assert checker.surviving_crates(
        ["libalpha.dll", "whitaker_suite.dll"], ["alpha"], windows
    ) == ["libalpha", "whitaker_suite"]


def test_experimental_crates_the_installer_prunes_are_known() -> None:
    """The prune also removes ``EXPERIMENTAL_LINT_CRATES``, so they are known."""
    source = (
        'pub const LINT_CRATES: &[&str] = &["alpha"];\n'
        'pub const EXPERIMENTAL_LINT_CRATES: &[&str] = &["exp"];\n'
    )
    known = checker.parse_lint_crates(source)
    assert checker.surviving_crates(
        ["libalpha.so", "libexp.so", "libwhitaker_suite.so"], known
    ) == ["whitaker_suite"]


def test_non_canonical_library_name_is_not_mistaken_for_a_known_crate() -> None:
    """``libalpha.extra.so`` is not pruned as ``alpha`` and so must survive."""
    left = checker.surviving_crates(
        ["libalpha.extra.so", "libwhitaker_suite.so"], ["alpha"]
    )
    assert left == ["libalpha.extra.so", "whitaker_suite"]


def test_toolchain_matching_the_snapshot_row_passes(
    repository: Path, tmp_path: Path
) -> None:
    """A manifest toolchain equal to the table's passes."""
    _publish(tmp_path / "dist", [*OLD_CRATES, "whitaker_suite"])
    table = _table(tmp_path, "nightly-2026-05-28")
    status = _check_snapshots(repository, tmp_path / "dist", table)
    assert status == 0


def test_toolchain_moving_ahead_of_the_snapshot_row_fails(
    repository: Path, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The #555 shape: a toolchain bump the oldest installer's row lacks."""
    _publish(tmp_path / "dist", [*OLD_CRATES, "whitaker_suite"])
    table = _table(tmp_path, "nightly-old")
    status = _check_snapshots(repository, tmp_path / "dist", table)
    assert status == 1
    err = capsys.readouterr().err
    assert "nightly-2026-05-28" in err
    assert "nightly-old" in err


def test_snapshot_table_without_the_installer_row_is_an_error(
    repository: Path, tmp_path: Path
) -> None:
    """No row for the installer means the relationship cannot be checked."""
    _publish(tmp_path / "dist", [*OLD_CRATES, "whitaker_suite"])
    table = tmp_path / "t.tsv"
    table.write_text("9.9.9 a b c\n", encoding="utf-8")
    status = _check_snapshots(repository, tmp_path / "dist", table)
    assert status == 2


@pytest.mark.parametrize(
    "entry",
    ["libalpha@nightly-2020-01-01.so", "whitaker_suite.txt", "libalpha.extra.so"],
)
def test_non_canonical_entries_are_not_pruned_as_known_crates(entry: str) -> None:
    """Only canonical library names are pruned; anything else survives."""
    assert checker.surviving_crates(
        [entry, "libwhitaker_suite.so"], ["alpha"]
    ) == sorted([entry, "whitaker_suite"])


@pytest.mark.parametrize("entry", ["whitaker_suite.so", "module_max_lines.so"])
def test_linux_library_without_the_lib_prefix_is_not_prunable_or_the_suite(
    entry: str,
) -> None:
    """The installer neither stages nor prunes a Linux name lacking `lib`."""
    left = checker.surviving_crates([entry], ["module_max_lines"])
    assert left == [entry]
    assert left != [checker.SUITE_CRATE]


@pytest.mark.parametrize(
    ("target", "entry", "crate"),
    [
        ("x86_64-pc-windows-msvc", "whitaker_suite.dll", "whitaker_suite"),
        ("x86_64-pc-windows-msvc", "libwhitaker_suite.dll", "libwhitaker_suite"),
        ("x86_64-pc-windows-msvc", "whitaker_suite.so", "whitaker_suite.so"),
        ("aarch64-apple-darwin", "libwhitaker_suite.dylib", "whitaker_suite"),
        ("aarch64-apple-darwin", "libwhitaker_suite.so", "libwhitaker_suite.so"),
        (
            "x86_64-unknown-linux-gnu",
            "libwhitaker_suite.dylib",
            "libwhitaker_suite.dylib",
        ),
    ],
)
def test_library_names_follow_the_archive_targets_rules(
    target: str, entry: str, crate: str
) -> None:
    """Prefix and extension are the target's, as the installer derives them."""
    assert rules.crate_of_entry(entry, target) == crate


@pytest.mark.parametrize(
    "change",
    [
        pytest.param(("git_sha", "fffffff"), id="sha"),
        pytest.param(("toolchain", "nightly-2020-01-01"), id="toolchain"),
        pytest.param(("target", "aarch64-apple-darwin"), id="target"),
    ],
)
def test_archive_name_must_match_its_manifest(
    repository: Path, tmp_path: Path, change: tuple[str, str]
) -> None:
    """The name the installer derives from the manifest must be the archive's."""
    field, value = change
    _publish(tmp_path / "dist", [*OLD_CRATES, "whitaker_suite"])
    manifest = tmp_path / "dist" / f"manifest-{TARGET}.json"
    data = json.loads(manifest.read_text(encoding="utf-8"))
    data[field] = value
    manifest.write_text(json.dumps(data), encoding="utf-8")
    assert _check(repository, tmp_path / "dist") == 1


@pytest.mark.parametrize(
    ("name", "toolchain", "target"),
    [
        pytest.param(
            "whitaker-lints-abc1234-nightly-2026-05-28-x86_64-apple-darwin.tar.zst",
            "nightly-2026-05-28",
            "x86_64-apple-darwin",
            id="qualified-none",
        ),
        pytest.param(
            "whitaker-lints-abc1234-nightly-2026-05-28-x86_64-unknown-linux-gnu"
            "-aarch64-apple-darwin.tar.zst",
            "nightly-2026-05-28-x86_64-unknown-linux-gnu",
            "aarch64-apple-darwin",
            id="host-qualified-cross-target",
        ),
        pytest.param(
            "whitaker-lints-abc1234-1.88.0-x86_64-apple-darwin.tar.zst",
            "1.88.0",
            "x86_64-apple-darwin",
            id="version-toolchain",
        ),
        pytest.param(
            "whitaker-lints-abc1234-stable-aarch64-unknown-linux-gnu.tar.zst",
            "stable",
            "aarch64-unknown-linux-gnu",
            id="stable-toolchain",
        ),
    ],
)
def test_archive_names_split_off_the_archive_target_not_a_host_triple(
    name: str, toolchain: str, target: str
) -> None:
    """A host triple inside the toolchain must not become the archive target."""
    parts = rules.parse_archive_name(name)
    assert (parts["toolchain"], parts["target"]) == (toolchain, target)


@pytest.mark.parametrize(
    "name",
    [
        pytest.param(
            "whitaker-lints-abc1234-nightly-2026-05-28-i686-unknown-linux-gnu.tar.zst",
            id="unsupported-target",
        ),
        pytest.param(
            "whitaker-lints-abc123-nightly-2026-05-28-x86_64-apple-darwin.tar.zst",
            id="sha-too-short",
        ),
        pytest.param(
            "whitaker-lints-"
            + "a" * 41
            + "-nightly-2026-05-28-x86_64-apple-darwin.tar.zst",
            id="sha-too-long",
        ),
        pytest.param(
            "whitaker-lints-ABC1234-nightly-2026-05-28-x86_64-apple-darwin.tar.zst",
            id="uppercase-sha",
        ),
        pytest.param(
            "whitaker-lints-abc1234-nightly/2026-x86_64-apple-darwin.tar.zst",
            id="toolchain-slash",
        ),
        pytest.param(
            "whitaker-lints-abc1234-nightly-2026-05-28.tar.zst",
            id="no-target",
        ),
    ],
)
def test_non_producer_archive_names_are_refused(name: str) -> None:
    """The guard accepts exactly the grammar the producer emits."""
    with pytest.raises(rules.PruneSafetyError, match="target must be one of"):
        rules.parse_archive_name(name)


@pytest.mark.parametrize(
    "case",
    [
        pytest.param(
            ("x86_64-unknown-linux-gnu", ["whitaker_suite.so", "alpha.so"]),
            id="linux-missing-lib-prefix",
        ),
        pytest.param(
            ("x86_64-unknown-linux-gnu", ["libwhitaker_suite.dylib", "libalpha.dylib"]),
            id="linux-dylib-extension",
        ),
        pytest.param(
            ("x86_64-pc-windows-msvc", ["whitaker_suite.so", "alpha.so"]),
            id="windows-so-extension",
        ),
        pytest.param(
            ("aarch64-apple-darwin", ["libwhitaker_suite.so", "libalpha.so"]),
            id="darwin-so-extension",
        ),
    ],
)
def test_members_with_another_targets_affixes_are_reported(
    repository: Path,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    case: tuple[str, list[str]],
) -> None:
    """Target-specific names are checked against the archive's own target."""
    target, members = case
    _publish(
        tmp_path / "dist",
        [],
        spec=ArchiveSpec(target=target, members=tuple(members)),
    )
    status = _check(repository, tmp_path / "dist")
    assert status == 1
    err = capsys.readouterr().err
    assert "not a canonical library name for target" in err
    assert target in err


def test_a_cross_target_archive_passes_with_its_own_affixes(
    repository: Path, tmp_path: Path
) -> None:
    """A Darwin archive with Darwin names is safe even on a Linux runner."""
    target = "aarch64-apple-darwin"
    _publish(
        tmp_path / "dist",
        [*OLD_CRATES, "whitaker_suite"],
        spec=ArchiveSpec(target=target),
    )
    assert _check(repository, tmp_path / "dist") == 0
