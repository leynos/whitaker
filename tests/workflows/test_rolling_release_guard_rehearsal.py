"""Rehearse the rolling release's guard-to-publisher gate under `act`.

The parsed-workflow contracts prove the guard step precedes the publisher and
shares its condition. They cannot prove that a runner stops the publisher when
the guard fails; a step marked `continue-on-error`, or a later step carrying
`always()`, would pass them. These tests run the real guard and publisher
steps in a generated single-job workflow, with a fail-closed `gh` fake that
records every release mutation. The unsafe case asserts the guard failed and
that no mutation was sent; the safe case asserts publication happened; and a
mutation control rewrites the publisher's condition with `always() &&` to
prove the no-mutation assertion can fail.

Run with ``ACT_WORKFLOW_TESTS=1 make workflow-test``.
"""

from __future__ import annotations

import os
import typing as typ

import pytest

from tests.workflows.rolling_release_guard_rehearsal import (
    UNKNOWN_MEMBER,
    Rehearsal,
    prepare_rehearsal,
    run_rehearsal,
    runtime_is_ready,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

pytestmark = pytest.mark.skipif(
    os.getenv("ACT_WORKFLOW_TESTS") != "1",
    reason="set ACT_WORKFLOW_TESTS=1 to run the act guard rehearsal",
)


def _require_ready(rehearsal: Rehearsal) -> None:
    """Fail the test when the runtime cannot list the generated workflow."""
    if not runtime_is_ready(rehearsal):
        pytest.fail(
            "ACT_WORKFLOW_TESTS=1 was set but act cannot list the generated "
            "workflow; the container runtime is unavailable"
        )


def test_an_unsafe_archive_stops_the_publisher_before_any_mutation(
    tmp_path: Path,
) -> None:
    """A guard failure names the unknown library and sends no gh mutation."""
    rehearsal = prepare_rehearsal(tmp_path, unsafe=True)
    _require_ready(rehearsal)

    code, logs = run_rehearsal(rehearsal)

    assert code != 0, f"the unsafe archive must fail the job:\n{logs}"
    assert UNKNOWN_MEMBER in logs, (
        f"the guard's error must name {UNKNOWN_MEMBER!r}:\n{logs}"
    )
    assert not rehearsal.mutations(), (
        "the publisher sent a release mutation although the guard failed: "
        f"{rehearsal.mutations()}"
    )


def test_a_safe_archive_publishes(tmp_path: Path) -> None:
    """A safe archive passes the guard and reaches the release."""
    rehearsal = prepare_rehearsal(tmp_path, unsafe=False)
    _require_ready(rehearsal)

    code, logs = run_rehearsal(rehearsal)

    assert code == 0, f"the safe archive must publish:\n{logs}"
    kinds = {record["kind"] for record in rehearsal.mutations()}
    assert kinds & {"create", "upload"}, (
        f"no create or upload was recorded; got {kinds}: {rehearsal.mutations()}"
    )


def test_a_publisher_that_ignores_the_guard_still_mutates(tmp_path: Path) -> None:
    """The mutation control proves the no-mutation assertion can fail.

    Prefixing the publisher's condition with `always() &&` is exactly the
    regression the guard test exists to catch: the job still fails at the
    guard, but the publisher runs anyway and mutates the release.
    """
    rehearsal = prepare_rehearsal(tmp_path, unsafe=True, always_publisher=True)
    _require_ready(rehearsal)

    code, logs = run_rehearsal(rehearsal)

    assert code != 0, f"the guard must still fail the job:\n{logs}"
    assert rehearsal.mutations(), (
        "the mutation control did not reach the release, so the no-mutation "
        f"assertion is vacuous:\n{logs}"
    )
