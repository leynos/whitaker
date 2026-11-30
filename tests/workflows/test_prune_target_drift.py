"""Hold the prune guard's target grammar to the release matrix and producer.

The guard parses archive names by an allowlist of the five target triples the
producer accepts. Two other copies of that list exist: the `build-lints` matrix
in `rolling-release.yml` decides what is built, and `SUPPORTED_TARGETS` in
`installer/src/artefact/target.rs` decides what the installer accepts. Drift in
either direction either rejects a published archive the matrix produced, or
accepts a name a consumer can never download.

Run with ``make workflow-test``.
"""

from __future__ import annotations

import importlib.util
import re
import sys
import typing as typ
from pathlib import Path

from ruamel.yaml import YAML

if typ.TYPE_CHECKING:
    from types import ModuleType

REPO_ROOT = Path(__file__).resolve().parents[2]
WORKFLOW_PATH = REPO_ROOT / ".github/workflows/rolling-release.yml"
TARGET_SOURCE = REPO_ROOT / "installer/src/artefact/target.rs"
RULES_PATH = REPO_ROOT / "scripts/prune_safety_rules.py"


def _load_rules() -> ModuleType:
    """Load the guard's pure rules module without importing the checker."""
    spec = importlib.util.spec_from_file_location("prune_safety_rules", RULES_PATH)
    assert spec is not None, "the rules module must have an import spec"
    assert spec.loader is not None, "the rules module must have a loader"
    module = importlib.util.module_from_spec(spec)
    sys.modules.setdefault("prune_safety_rules", module)
    spec.loader.exec_module(module)
    return module


def _matrix_targets() -> list[str]:
    """Return the `build-lints` matrix targets in declaration order."""
    parsed = YAML(typ="safe").load(WORKFLOW_PATH.read_text(encoding="utf-8"))
    include = parsed["jobs"]["build-lints"]["strategy"]["matrix"]["include"]
    return [entry["target"] for entry in include]


def _installer_targets() -> list[str]:
    """Return the installer's `SUPPORTED_TARGETS` in declaration order."""
    source = TARGET_SOURCE.read_text(encoding="utf-8")
    match = re.search(
        r"const SUPPORTED_TARGETS: &\[&str\] = &\[(.*?)\];", source, re.DOTALL
    )
    assert match is not None, "installer target allowlist must be a const slice"
    return re.findall(r'"([^"]+)"', match.group(1))


def test_the_guard_accepts_exactly_the_release_matrix_targets() -> None:
    """The guard must parse the archives the release matrix builds."""
    rules = _load_rules()
    assert list(rules.SUPPORTED_TARGETS) == _matrix_targets()


def test_the_guard_copies_the_installer_target_allowlist() -> None:
    """The guard's copied tuple must track its source in target.rs."""
    rules = _load_rules()
    assert list(rules.SUPPORTED_TARGETS) == _installer_targets()
