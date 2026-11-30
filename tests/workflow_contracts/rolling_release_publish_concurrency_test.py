"""Serialize every writer of the rolling release.

Two overlapping publishes can interleave their asset inventory, uploads,
manifest download and clean-up. The clean-up deletes an archive when no
manifest it read names it, so a run that read the older manifest set can
delete the archive a newer run just published and named.

A job-level concurrency group, shared by every run that can reach the publish
job, prevents the interleaving. The group must be a constant, not an
expression: a per-ref or per-run group would give each writer its own lane and
serialize nothing. Cancellation stays off, because a cancelled publish
abandons its upload part-way; pending runs are replaced rather than started in
commit order, and the job makes no order promise.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

from ubicloud_workflow_support import load_workflow

WORKFLOW_NAME: typ.Final[str] = "rolling-release.yml"
PUBLISH_GROUP: typ.Final[str] = "rolling-release-publish"


def _publish_job() -> dict[str, typ.Any]:
    """Return the publish job from the parsed workflow."""
    return load_workflow(WORKFLOW_NAME)["jobs"]["publish"]


def test_the_publish_job_uses_one_constant_concurrency_group() -> None:
    """Every writer joins the same group, so publishes never interleave."""
    concurrency = _publish_job().get("concurrency")
    assert isinstance(concurrency, dict), (
        "the publish job must declare a job-level concurrency mapping"
    )
    group = concurrency.get("group")
    assert group == PUBLISH_GROUP, (
        f"concurrency.group must be the constant {PUBLISH_GROUP!r}, got {group!r}"
    )
    assert "${{" not in str(group), (
        "a per-run or per-ref expression would give each writer its own lane"
    )


def test_the_publish_group_never_cancels_a_writer() -> None:
    """A cancelled publish abandons its upload part-way."""
    concurrency = _publish_job().get("concurrency")
    assert isinstance(concurrency, dict), (
        "the publish job must declare a job-level concurrency mapping"
    )
    assert concurrency.get("cancel-in-progress") is False, (
        "cancel-in-progress must be the Boolean false in the job's concurrency "
        f"block, got {concurrency.get('cancel-in-progress')!r}"
    )


def test_the_workflow_adds_no_second_cancelling_group() -> None:
    """A workflow-level group would sit beside the job's and could cancel it."""
    workflow = load_workflow(WORKFLOW_NAME)
    assert "concurrency" not in workflow, (
        "the serialization belongs on the publish job; a workflow-level group "
        "applies to every job and is not part of this contract"
    )
