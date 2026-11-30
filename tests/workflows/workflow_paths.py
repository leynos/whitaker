"""Repository paths and fixtures shared by the workflow tests.

The metadata, lint-crate and `act` helpers all read the same checkout, so the
paths live here rather than in either helper module. Keeping them apart lets
each helper module stay inside the repository's file-size limit without a
circular import.
"""

from __future__ import annotations

from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
WORKFLOW_PATH = REPO_ROOT / ".github/workflows/rolling-release.yml"
RESOLUTION_PATH = REPO_ROOT / "installer/src/resolution.rs"
EVENT_PATH = (
    REPO_ROOT / "tests/workflows/fixtures/workflow_dispatch.rolling-release.event.json"
)
