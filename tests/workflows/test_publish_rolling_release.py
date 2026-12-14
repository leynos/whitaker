"""Contracts for republishing the rolling release without an empty interval.

The rolling tag is what every consumer resolves to fetch prebuilt lint
libraries and the Dylint host tools. The previous publish deleted the release
and the tag and then recreated both, so for six to seven seconds each publish
the tag did not exist. Chutoro's `Install Whitaker` step began at 02:47:02 on
2026-09-05, the same second a delete began, failed to fetch
`cargo-dylint-x86_64-unknown-linux-gnu-v6.0.1.tgz`, and fell back to building
the Dylint tools from source.

These tests run the real script against a stateful fake release and assert the
commands it issues and the state a consumer can read afterwards. Asserting the
state rather than the script's own log output is deliberate: a log line saying
an asset was preserved proves nothing about whether a delete was sent.
"""

from __future__ import annotations

import subprocess
import typing as typ

import pytest

from tests.workflows.publish_release_support import (
    RELEASE_SHA,
    PublishFixture,
    PublishOptions,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

SCRIPT: str = "scripts/publish-rolling-release.sh"

#: A dependency archive whose name is stable across publishes. This is the
#: asset class that broke a consumer, so it has its own assertions.
DEPENDENCY_ARCHIVE: str = "cargo-dylint-x86_64-unknown-linux-gnu-v6.0.1.tgz"

NEW_LINUX: str = (
    "whitaker-lints-0123456-nightly-2026-05-28-x86_64-unknown-linux-gnu.tar.zst"
)
OLD_LINUX: str = (
    "whitaker-lints-old1234-nightly-2026-05-28-x86_64-unknown-linux-gnu.tar.zst"
)
MANIFEST: str = "manifest-x86_64-unknown-linux-gnu.json"


@pytest.fixture
def publish(tmp_path: Path, repo_root: Path) -> PublishFixture:
    """Return a runner bound to this test's temporary directory."""
    return PublishFixture(repo_root=repo_root, tmp_path=tmp_path)


@pytest.fixture(scope="session")
def repo_root() -> Path:
    """Return the repository root."""
    from pathlib import Path as _Path

    return _Path(__file__).resolve().parents[2]


def test_the_script_is_executable(repo_root: Path) -> None:
    """A shebang is inert without the executable bit Git records."""
    result = subprocess.run(  # noqa: S603 - fixed argument vector
        ["git", "ls-files", "-s", "--", SCRIPT],  # noqa: S607 - PATH lookup intended
        cwd=repo_root,
        capture_output=True,
        text=True,
        check=True,
    )
    assert result.stdout.split()[0] == "100755"


def test_a_publish_never_deletes_the_release_or_the_tag(
    publish: PublishFixture,
) -> None:
    """The empty interval came from destroying the release; nothing may do that."""
    run = publish(local_assets=[NEW_LINUX, MANIFEST], published=[OLD_LINUX, MANIFEST])

    assert run.returncode == 0, run.stdout
    assert not run.matching("release delete "), (
        "deleting the release empties the tag for the whole republish; that is "
        "the failure this script exists to remove"
    )
    assert not run.matching("--cleanup-tag"), (
        "removing the tag makes every consumer resolving it fail, not only "
        "those fetching an asset"
    )


def test_an_unchanged_dependency_archive_is_left_alone(
    publish: PublishFixture,
) -> None:
    """The asset that broke a consumer must not be touched when unchanged.

    When the dependency manifest is unchanged the archives are not rebuilt, so
    they are absent from this run's asset list. They are already published and
    must stay exactly as they are: re-uploading them would delete first, and
    deleting them as superseded would be worse still.
    """
    run = publish(
        local_assets=[NEW_LINUX, MANIFEST],
        published=[OLD_LINUX, MANIFEST, DEPENDENCY_ARCHIVE],
    )

    assert run.returncode == 0, run.stdout
    assert not run.matching(DEPENDENCY_ARCHIVE), (
        f"{DEPENDENCY_ARCHIVE} was neither rebuilt nor superseded, so no "
        "command may name it"
    )
    assert DEPENDENCY_ARCHIVE in run.release["assets"]


def test_a_new_archive_uploads_without_clobbering(
    publish: PublishFixture,
) -> None:
    """An asset whose name is absent needs no delete, so it must not use one.

    `gh release upload --clobber` deletes before it uploads, by its own
    documentation, so using it for a name that is not published would open a
    window for no reason.
    """
    run = publish(local_assets=[NEW_LINUX, MANIFEST], published=[MANIFEST])

    assert run.returncode == 0, run.stdout
    uploads = [
        record
        for record in run.mutations()
        if record["kind"] == "upload" and NEW_LINUX in record["assets"]
    ]
    assert uploads, "the new lint archive must be uploaded"
    assert not any(record["clobber"] for record in uploads), (
        "a name that is not published needs no delete before its upload"
    )


def test_manifests_are_replaced_after_the_archives_they_name(
    publish: PublishFixture,
) -> None:
    """A manifest must never point at an archive that is not published yet."""
    run = publish(local_assets=[NEW_LINUX, MANIFEST], published=[OLD_LINUX, MANIFEST])

    assert run.returncode == 0, run.stdout
    archive_index = run.commands.index(
        next(
            command
            for command in run.commands
            if "release upload" in command and NEW_LINUX in command
        )
    )
    manifest_index = run.commands.index(
        next(
            command
            for command in run.commands
            if "release upload" in command and MANIFEST in command
        )
    )
    assert archive_index < manifest_index, (
        "the manifest was replaced before the archive it names was published"
    )


def test_the_tag_is_never_moved_and_clean_up_still_runs(
    publish: PublishFixture,
) -> None:
    """Publishing leaves the tag alone and still removes superseded archives."""
    run = publish(local_assets=[NEW_LINUX, MANIFEST], published=[OLD_LINUX, MANIFEST])

    assert run.returncode == 0, run.stdout
    assert not run.matching("git/refs"), "the tag must never be moved"
    assert run.matching("delete-asset", OLD_LINUX), (
        "the superseded archive must be removed in the same publish"
    )
    assert OLD_LINUX not in run.release["assets"]
    assert NEW_LINUX in run.release["assets"]


def test_superseded_lint_archives_are_removed_last(
    publish: PublishFixture,
) -> None:
    """Old archives go only once the new generation is fully published."""
    run = publish(local_assets=[NEW_LINUX, MANIFEST], published=[OLD_LINUX, MANIFEST])

    assert run.returncode == 0, run.stdout
    deletions = run.matching("delete-asset", OLD_LINUX)
    assert deletions, "a superseded lint archive must be removed"
    delete_index = run.commands.index(deletions[0])
    uploads = [
        index
        for index, command in enumerate(run.commands)
        if "release upload" in command
    ]
    assert max(uploads) < delete_index, (
        "a superseded archive was removed before the new generation was complete"
    )


def test_an_absent_release_is_created_whole_at_the_published_commit(
    publish: PublishFixture,
) -> None:
    """With nothing published there is no interval to protect."""
    assets = [NEW_LINUX, MANIFEST]
    run = publish(
        local_assets=assets,
        published=[],
        options=PublishOptions(release_exists=False),
    )

    assert run.returncode == 0, run.stdout
    creations = [record for record in run.mutations() if record["kind"] == "create"]
    assert len(creations) == 1, "the release must be created exactly once"
    creation = creations[0]
    assert creation["target"] == RELEASE_SHA, (
        "the new tag must be created at the commit being published"
    )
    assert creation["assets"] == assets, (
        "creation must carry the whole staged asset set, in order"
    )
    assert not run.matching("release upload"), (
        "creation carries the assets, so no separate upload is needed"
    )
    assert set(run.release["assets"]) == set(assets)


def test_an_empty_asset_list_refuses_to_publish(
    publish: PublishFixture,
) -> None:
    """Publishing nothing would empty the release by another route."""
    run = publish(local_assets=[], published=[MANIFEST])

    assert run.returncode != 0
    assert "empty" in run.stdout.lower()
    assert not run.matching("release upload")


def test_a_rebuilt_archive_never_disagrees_with_its_checksum(
    publish: PublishFixture,
) -> None:
    """A stale checksum beside a new archive is a hard failure, not a retry.

    Clobbering both together would publish the new archive while the old
    checksum was still up. A consumer verifying the digest in that instant sees
    a mismatch and stops. Withdrawing the checksum first leaves only states a
    caller can retry: an absent checksum, never a wrong one.
    """
    archive = "cargo-dylint-x86_64-unknown-linux-gnu-v6.0.2.tgz"
    run = publish(
        local_assets=[archive, f"{archive}.sha256", MANIFEST],
        published=[archive, f"{archive}.sha256", MANIFEST],
    )

    assert run.returncode == 0, run.stdout
    withdrawal = run.matching("delete-asset", f"{archive}.sha256")
    assert withdrawal, "the superseded checksum must be withdrawn before the archive"
    withdrawal_index = run.commands.index(withdrawal[0])
    archive_upload = next(
        index
        for index, command in enumerate(run.commands)
        if "release upload" in command
        and archive in command
        and ".sha256" not in command
    )
    checksum_upload = next(
        index
        for index, command in enumerate(run.commands)
        if "release upload" in command and f"{archive}.sha256" in command
    )
    assert withdrawal_index < archive_upload < checksum_upload, (
        "the order must be withdraw the checksum, replace the archive, then "
        f"publish the new checksum; got {run.commands}"
    )


SNAPSHOT: str = (
    "whitaker-clippy-snapshot-e4608a25c2e20116fbc1e97a51a73f094a1db7a1.bundle"
)


def test_a_published_clippy_snapshot_is_never_replaced(
    publish: PublishFixture,
) -> None:
    """A rebuilt snapshot under a published name leaves the original alone.

    Bundles are content-identical under one name but not byte-identical, so
    replacing one would change its digest under an installer mid-download.
    """
    run = publish(
        local_assets=[NEW_LINUX, MANIFEST, SNAPSHOT, f"{SNAPSHOT}.sha256"],
        published=[MANIFEST, SNAPSHOT, f"{SNAPSHOT}.sha256"],
    )

    assert run.returncode == 0, run.stdout
    assert not run.matching(SNAPSHOT), "no command may touch a published snapshot"


def test_a_new_clippy_snapshot_uploads_without_clobbering(
    publish: PublishFixture,
) -> None:
    """A snapshot for a new pin is an ordinary new asset."""
    run = publish(
        local_assets=[MANIFEST, SNAPSHOT, f"{SNAPSHOT}.sha256"],
        published=[MANIFEST],
    )

    assert run.returncode == 0, run.stdout
    uploads = run.matching("release upload", SNAPSHOT)
    assert uploads, "the new snapshot must be uploaded"
    assert not any("--clobber" in command for command in uploads)


def test_snapshots_for_older_pins_are_retained(
    publish: PublishFixture,
) -> None:
    """Installers built before a re-pin still download their own snapshot."""
    older = "whitaker-clippy-snapshot-0000000000000000000000000000000000000001.bundle"
    run = publish(
        local_assets=[MANIFEST, SNAPSHOT, f"{SNAPSHOT}.sha256"],
        published=[MANIFEST, older, f"{older}.sha256"],
    )

    assert run.returncode == 0, run.stdout
    assert not run.matching("delete-asset", older), "an older snapshot must stay"
    assert older in run.release["assets"]


def test_a_rebuilt_snapshot_sidecar_is_not_paired_with_a_published_bundle(
    publish: PublishFixture,
) -> None:
    """A rebuilt bundle's checksum must never sit beside a different bundle.

    Bundles are content-identical but not byte-identical, so after an
    interrupted publication left only the bundle, a rebuild's sidecar would
    give consumers a permanent checksum mismatch.
    """
    run = publish(
        local_assets=[MANIFEST, SNAPSHOT, f"{SNAPSHOT}.sha256"],
        published=[MANIFEST, SNAPSHOT],
    )

    assert run.returncode != 0, run.stdout
    assert "refusing to pair" in run.stdout
    assert not run.matching("release upload", f"{SNAPSHOT}.sha256")


def test_a_sidecar_derived_from_the_published_bundle_joins_it(
    publish: PublishFixture,
) -> None:
    """A repaired sidecar, staged without a bundle, completes the pair."""
    run = publish(
        local_assets=[MANIFEST, f"{SNAPSHOT}.sha256"],
        published=[MANIFEST, SNAPSHOT],
    )

    assert run.returncode == 0, run.stdout
    assert run.matching("release upload", f"{SNAPSHOT}.sha256")
    assert not run.matching("delete-asset", SNAPSHOT)


TARGET: str = "x86_64-unknown-linux-gnu"


def _generation(toolchain: str, sha: str) -> tuple[str, str]:
    """Return a generation's lint archive and toolchain-named manifest."""
    return (
        f"whitaker-lints-{sha}-{toolchain}-{TARGET}.tar.zst",
        f"manifest-{toolchain}-{TARGET}.json",
    )


def _published_bodies(
    *generations: tuple[str, str, str], retained: int | None = None
) -> PublishOptions:
    """Seed each published manifest with a body naming its own archive.

    The default seeded body names a placeholder archive, which would leave the
    generation's real archive unreferenced and so removable for the wrong
    reason.
    """
    return PublishOptions(
        release_manifests={
            manifest: {"git_sha": sha, "toolchain": toolchain, "target": TARGET}
            for toolchain, sha, manifest in generations
        },
        retained_generations=retained,
    )


def test_the_current_and_previous_generation_are_served(
    publish: PublishFixture,
) -> None:
    """A third generation withdraws the oldest, and only the oldest.

    Callers repin to a new installer over days, so every caller still on the
    previous installer keeps asking for the previous generation. Withdrawing it
    would turn each of their CI runs into a source build of the suite.
    """
    oldest_archive, oldest_manifest = _generation("nightly-2026-05-28", "aaa1111")
    previous_archive, previous_manifest = _generation("nightly-2026-11-26", "bbb2222")
    current_archive, current_manifest = _generation("nightly-2026-12-24", "ccc3333")

    run = publish(
        local_assets=[current_archive, current_manifest, MANIFEST],
        published=[
            oldest_archive,
            oldest_manifest,
            previous_archive,
            previous_manifest,
            MANIFEST,
        ],
        options=_published_bodies(
            ("nightly-2026-05-28", "aaa1111", oldest_manifest),
            ("nightly-2026-11-26", "bbb2222", previous_manifest),
        ),
    )

    assert run.returncode == 0, run.stdout
    served = set(run.release["assets"])
    assert {current_archive, current_manifest} <= served
    assert {previous_archive, previous_manifest} <= served, (
        "the previous generation must stay served"
    )
    assert oldest_archive not in served
    assert oldest_manifest not in served
    assert MANIFEST in served, "the legacy manifest is never withdrawn"


def test_two_generations_are_both_kept(publish: PublishFixture) -> None:
    """Fewer generations than the retention count leaves everything alone."""
    old_archive, old_manifest = _generation("nightly-2026-05-28", "aaa1111")
    new_archive, new_manifest = _generation("nightly-2026-11-26", "bbb2222")

    run = publish(
        local_assets=[new_archive, new_manifest, MANIFEST],
        published=[old_archive, old_manifest, MANIFEST],
        options=_published_bodies(("nightly-2026-05-28", "aaa1111", old_manifest)),
    )

    assert run.returncode == 0, run.stdout
    assert {old_archive, old_manifest, new_archive, new_manifest} <= set(
        run.release["assets"]
    )
    assert not run.matching("delete-asset", old_manifest)


def test_withdrawing_a_generation_never_precedes_the_uploads(
    publish: PublishFixture,
) -> None:
    """The oldest manifest goes only after every new asset is on the release."""
    oldest_archive, oldest_manifest = _generation("nightly-2026-05-28", "aaa1111")
    previous_archive, previous_manifest = _generation("nightly-2026-11-26", "bbb2222")
    current_archive, current_manifest = _generation("nightly-2026-12-24", "ccc3333")

    run = publish(
        local_assets=[current_archive, current_manifest, MANIFEST],
        published=[
            oldest_archive,
            oldest_manifest,
            previous_archive,
            previous_manifest,
            MANIFEST,
        ],
    )

    withdrawal = run.commands.index(run.matching("delete-asset", oldest_manifest)[0])
    uploads = [
        index
        for index, command in enumerate(run.commands)
        if "release upload" in command
    ]
    assert max(uploads) < withdrawal


def test_the_retention_count_is_named_and_defaults_to_two(repo_root: Path) -> None:
    """The count is one named setting, and it means current plus previous."""
    script = (repo_root / SCRIPT).read_text(encoding="utf-8")

    assert "RETAINED_GENERATIONS=${RETAINED_GENERATIONS:-2}" in script


def test_a_larger_retention_count_keeps_more_generations(
    publish: PublishFixture,
) -> None:
    """Setting `RETAINED_GENERATIONS` to 3 keeps three toolchain generations."""
    generations = [
        ("nightly-2026-05-28", "aaa1111"),
        ("nightly-2026-11-26", "bbb2222"),
        ("nightly-2026-12-24", "ccc3333"),
    ]
    named = [_generation(toolchain, sha) for toolchain, sha in generations]
    current_archive, current_manifest = named[2]

    run = publish(
        local_assets=[current_archive, current_manifest, MANIFEST],
        published=[asset for pair in named[:2] for asset in pair] + [MANIFEST],
        options=_published_bodies(
            ("nightly-2026-05-28", "aaa1111", named[0][1]),
            ("nightly-2026-11-26", "bbb2222", named[1][1]),
            retained=3,
        ),
    )

    assert run.returncode == 0, run.stdout
    served = set(run.release["assets"])
    for archive, manifest in named:
        assert {archive, manifest} <= served, (
            f"{manifest} must stay served when three generations are retained"
        )


def test_a_retention_count_of_one_serves_only_the_current_generation(
    publish: PublishFixture,
) -> None:
    """Setting `RETAINED_GENERATIONS` to 1 withdraws the previous generation."""
    previous_archive, previous_manifest = _generation("nightly-2026-11-26", "bbb2222")
    current_archive, current_manifest = _generation("nightly-2026-12-24", "ccc3333")

    run = publish(
        local_assets=[current_archive, current_manifest, MANIFEST],
        published=[previous_archive, previous_manifest, MANIFEST],
        options=PublishOptions(retained_generations=1),
    )

    assert run.returncode == 0, run.stdout
    served = set(run.release["assets"])
    assert previous_manifest not in served, "the previous manifest must be withdrawn"
    assert {current_archive, current_manifest, MANIFEST} <= served


def test_generations_are_ranked_per_target(publish: PublishFixture) -> None:
    """A target holding fewer generations than another keeps all of its own."""
    other = "aarch64-apple-darwin"
    old_linux = _generation("nightly-2026-05-28", "aaa1111")
    mid_linux = _generation("nightly-2026-11-26", "bbb2222")
    new_linux = _generation("nightly-2026-12-24", "ccc3333")
    old_other = (
        f"whitaker-lints-aaa1111-nightly-2026-05-28-{other}.tar.zst",
        f"manifest-nightly-2026-05-28-{other}.json",
    )
    new_other = (
        f"whitaker-lints-ccc3333-nightly-2026-12-24-{other}.tar.zst",
        f"manifest-nightly-2026-12-24-{other}.json",
    )

    run = publish(
        local_assets=[*new_linux, *new_other, MANIFEST],
        published=[*old_linux, *mid_linux, *old_other, MANIFEST],
    )

    assert run.returncode == 0, run.stdout
    served = set(run.release["assets"])
    assert old_linux[1] not in served, "the third-newest Linux manifest must go"
    assert {mid_linux[1], new_linux[1]} <= served
    assert {old_other[1], new_other[1]} <= served, (
        "a target with two generations must keep both"
    )


def test_a_legacy_manifest_describes_the_staged_archive_of_its_target() -> None:
    """The legacy name takes its provenance from the staged archive, not a default."""
    from tests.workflows.publish_release_support import _staged_manifest

    archive = f"whitaker-lints-ccc3333-nightly-2026-12-24-{TARGET}.tar.zst"
    named = f"manifest-nightly-2026-12-24-{TARGET}.json"
    staged = [archive, named, MANIFEST]

    expected = {
        "git_sha": "ccc3333",
        "toolchain": "nightly-2026-12-24",
        "target": TARGET,
    }
    assert _staged_manifest(named, staged) == expected, (
        "the toolchain-named manifest must describe the staged archive"
    )
    assert _staged_manifest(MANIFEST, staged) == expected, (
        "the legacy manifest must describe the same staged archive"
    )
