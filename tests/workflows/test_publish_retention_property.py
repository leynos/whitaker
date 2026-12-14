"""Property test for the rolling release's generation retention.

`scripts/publish-rolling-release.sh` keeps the newest `RETAINED_GENERATIONS`
toolchain-named manifests per target and withdraws the rest. The example tests
in `test_publish_rolling_release.py` pin one target and at most three
generations; this test states the invariant over many targets, many
generations and any retention count.
"""

from __future__ import annotations

import datetime as dt
import tempfile
from pathlib import Path

from hypothesis import given, settings
from hypothesis import strategies as st

from tests.workflows.publish_release_support import PublishFixture, PublishOptions

ROOT = Path(__file__).resolve().parents[2]

TARGETS = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
)

#: Distinct nightly dates, so each toolchain is a different generation.
TOOLCHAINS = st.lists(
    st.dates(min_value=dt.date(2026, 1, 1)).map(lambda day: f"nightly-{day:%Y-%m-%d}"),
    min_size=1,
    max_size=5,
    unique=True,
)


def _archive(toolchain: str, target: str) -> str:
    """Return the lint archive name of one generation for one target."""
    return f"whitaker-lints-abc1234-{toolchain}-{target}.tar.zst"


def _manifest(toolchain: str, target: str) -> str:
    """Return the toolchain-named manifest of one generation for one target."""
    return f"manifest-{toolchain}-{target}.json"


@settings(max_examples=25, deadline=None)
@given(
    per_target=st.fixed_dictionaries({target: TOOLCHAINS for target in TARGETS}),
    retained=st.integers(min_value=1, max_value=4),
)
def test_only_the_newest_generations_survive_for_every_target(
    per_target: dict[str, list[str]], retained: int
) -> None:
    """Per target, exactly the newest N manifests stay and the legacy one is kept."""
    legacy = [f"manifest-{target}.json" for target in TARGETS]
    published: list[str] = []
    local: list[str] = []
    for target, toolchains in per_target.items():
        newest = max(toolchains)
        local += [_archive(newest, target), _manifest(newest, target)]
        for toolchain in toolchains:
            if toolchain != newest:
                published += [_archive(toolchain, target), _manifest(toolchain, target)]

    with tempfile.TemporaryDirectory() as scratch:
        run = PublishFixture(repo_root=ROOT, tmp_path=Path(scratch))(
            local_assets=[*local, *legacy],
            published=[*published, *legacy],
            options=PublishOptions(retained_generations=retained),
        )

    assert run.returncode == 0, run.stdout
    served = set(run.release["assets"])
    for target, toolchains in per_target.items():
        newest_first = sorted(toolchains, reverse=True)
        kept = {_manifest(toolchain, target) for toolchain in newest_first[:retained]}
        dropped = {
            _manifest(toolchain, target) for toolchain in newest_first[retained:]
        }
        assert kept <= served, f"{target}: the {retained} newest must stay served"
        assert not dropped & served, f"{target}: older generations must be withdrawn"
        assert f"manifest-{target}.json" in served, "the legacy manifest is kept"
