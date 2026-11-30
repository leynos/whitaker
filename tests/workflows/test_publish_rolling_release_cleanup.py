"""Contracts for the rolling release's fail-closed clean-up.

The clean-up deletes lint archives that no manifest on the release names. It
derives that retention set from manifests downloaded after the uploads, so a
download that silently omits a manifest would shrink the set and could delete
an archive a retained manifest still names. These tests seed a release whose
matrix legs partly failed, run the real script, and assert the state a consumer
can read afterwards.
"""

from __future__ import annotations

import typing as typ

import pytest

from tests.workflows.publish_release_support import PublishFixture, PublishOptions

if typ.TYPE_CHECKING:
    from pathlib import Path

OLD_LINUX: str = (
    "whitaker-lints-old1234-nightly-2026-05-28-x86_64-unknown-linux-gnu.tar.zst"
)
OLD_DARWIN: str = (
    "whitaker-lints-old1234-nightly-2026-05-28-aarch64-apple-darwin.tar.zst"
)
NEW_LINUX: str = (
    "whitaker-lints-0123456-nightly-2026-05-28-x86_64-unknown-linux-gnu.tar.zst"
)
LINUX_MANIFEST: str = "manifest-x86_64-unknown-linux-gnu.json"
DARWIN_MANIFEST: str = "manifest-aarch64-apple-darwin.json"


@pytest.fixture
def publish(tmp_path: Path, repo_root: Path) -> PublishFixture:
    """Return a runner bound to this test's temporary directory."""
    return PublishFixture(repo_root=repo_root, tmp_path=tmp_path)


@pytest.fixture(scope="session")
def repo_root() -> Path:
    """Return the repository root."""
    from pathlib import Path as _Path

    return _Path(__file__).resolve().parents[2]


def _manifests() -> dict[str, dict[str, str]]:
    """Return the manifests a release with one built and one failed leg has."""
    return {
        LINUX_MANIFEST: {
            "git_sha": "0123456",
            "toolchain": "nightly-2026-05-28",
            "target": "x86_64-unknown-linux-gnu",
        },
        DARWIN_MANIFEST: {
            "git_sha": "old1234",
            "toolchain": "nightly-2026-05-28",
            "target": "aarch64-apple-darwin",
        },
    }


def test_a_failed_leg_keeps_the_archive_its_old_manifest_still_names(
    publish: PublishFixture,
) -> None:
    """Partial publication must not strand a target on a missing archive.

    The linux leg built; the darwin leg failed, so no new darwin archive or
    manifest is published and the old darwin manifest stays on the release,
    still naming the old darwin archive. Only the replaced linux archive goes.
    """
    run = publish(
        local_assets=[NEW_LINUX, LINUX_MANIFEST],
        published=[OLD_LINUX, OLD_DARWIN, LINUX_MANIFEST, DARWIN_MANIFEST],
        options=PublishOptions(release_manifests=_manifests()),
    )

    assert run.returncode == 0, run.stdout
    assert run.matching("delete-asset", OLD_LINUX), "the replaced archive must go"
    assert not run.matching("delete-asset", OLD_DARWIN), (
        "an archive that a manifest still on the release names must be kept"
    )
    assert set(run.release["assets"]) == {
        NEW_LINUX,
        LINUX_MANIFEST,
        OLD_DARWIN,
        DARWIN_MANIFEST,
    }, f"the partial publication left an unexpected state: {run.release['assets']}"


@pytest.mark.parametrize(
    "options",
    [
        pytest.param(
            PublishOptions(release_manifests=_manifests(), download_fails=True),
            id="download-fails",
        ),
        pytest.param(
            PublishOptions(release_manifests={DARWIN_MANIFEST: {}}),
            id="empty-object",
        ),
        pytest.param(
            PublishOptions(
                release_manifests={
                    DARWIN_MANIFEST: {
                        "git_sha": "old1234",
                        "toolchain": "nightly-2026-05-28",
                        "target": "",
                    }
                }
            ),
            id="empty-target",
        ),
    ],
)
def test_cleanup_fails_closed_on_an_unusable_reference_set(
    publish: PublishFixture,
    options: PublishOptions,
) -> None:
    """An incomplete or unusable reference list must never delete an archive."""
    run = publish(
        local_assets=[NEW_LINUX, LINUX_MANIFEST],
        published=[OLD_DARWIN, DARWIN_MANIFEST],
        options=options,
    )

    assert run.returncode != 0, run.stdout
    assert not run.matching("delete-asset", "whitaker-lints-"), (
        "a lint archive was deleted although the manifests could not be read"
    )
    assert OLD_DARWIN in run.release["assets"]


def test_cleanup_fails_closed_when_a_manifest_download_is_silently_omitted(
    publish: PublishFixture,
) -> None:
    """A download that succeeds while omitting a manifest still stops cleanup.

    This is the partial-matrix failure: the failed leg's old manifest is on the
    release and names the old darwin archive. If it is missing from the
    download, deleting anything risks stranding that target.
    """
    run = publish(
        local_assets=[NEW_LINUX, LINUX_MANIFEST],
        published=[OLD_LINUX, OLD_DARWIN, LINUX_MANIFEST, DARWIN_MANIFEST],
        options=PublishOptions(
            release_manifests=_manifests(),
            omitted_downloads=(DARWIN_MANIFEST,),
        ),
    )

    assert run.returncode != 0, run.stdout
    assert DARWIN_MANIFEST in run.stdout, (
        "the error must name the manifest the download omitted"
    )
    assert not run.matching("delete-asset", "whitaker-lints-"), (
        "cleanup deleted an archive although the reference set was incomplete"
    )
    assert {OLD_LINUX, OLD_DARWIN} <= set(run.release["assets"])


def test_an_unexpected_manifest_is_retained_not_deleted(
    publish: PublishFixture,
) -> None:
    """A manifest that appeared after the inventory still protects its archive.

    A concurrent writer cannot be ruled out on an older copy of the workflow,
    so the reference set is whatever the download holds: an extra manifest is
    parsed and retained rather than ignored.
    """
    extra_manifest = DARWIN_MANIFEST
    run = publish(
        local_assets=[NEW_LINUX, LINUX_MANIFEST],
        published=[OLD_LINUX, OLD_DARWIN, LINUX_MANIFEST],
        options=PublishOptions(
            release_manifests=_manifests(),
            extra_manifests={
                extra_manifest: (
                    '{"git_sha": "old1234", "toolchain": "nightly-2026-05-28", '
                    '"target": "aarch64-apple-darwin"}'
                )
            },
        ),
    )

    assert run.returncode == 0, run.stdout
    assert "Retaining unexpected manifest" in run.stdout
    assert not run.matching("delete-asset", OLD_DARWIN), (
        "an archive the unexpected manifest names must be retained"
    )
    assert OLD_DARWIN in run.release["assets"]
