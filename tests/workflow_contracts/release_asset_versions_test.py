"""Contract tests for release-asset version floors and manifest versions.

These tests pin the SemVer precedence rule behind ``cli-archives-expected``
and the structural workspace-version read behind ``manifest-version``. The
archive-layout and completeness checks live in ``release_assets_test.py``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import importlib.util
import sys
import types
from pathlib import Path

import pytest
from hypothesis import given
from hypothesis import strategies as st

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = REPOSITORY_ROOT / "scripts"
SCRIPT = SCRIPTS / "release_assets.py"

# The script imports its sibling modules by name. Direct execution puts the
# script's directory on sys.path; an importlib load in this test must add it.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))


def _load_release_assets() -> types.ModuleType:
    """Load ``scripts/release_assets.py`` as a module without a package path."""
    spec = importlib.util.spec_from_file_location("release_assets", SCRIPT)
    assert spec is not None and spec.loader is not None, "cannot load release_assets"
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


release_assets = _load_release_assets()
release_asset_versions = sys.modules["release_asset_versions"]
ReleaseAssetError = release_assets.ReleaseAssetError
VERSION = "0.4.0"
cli_archives_expected = release_assets.cli_archives_expected
manifest_version = release_assets.manifest_version
parse_semver = release_assets.parse_semver


@pytest.mark.parametrize(
    ("version", "expected"),
    [
        pytest.param("0.3.0", False, id="below"),
        pytest.param("0.3.9", False, id="just-below"),
        pytest.param("0.4.0-rc.1", False, id="pre-release-below"),
        pytest.param("0.4.0", True, id="floor"),
        pytest.param("0.4.0+build.5", True, id="build-metadata-equal-floor"),
        pytest.param("0.4.1", True, id="above"),
        pytest.param("1.0.0", True, id="major"),
    ],
)
def test_cli_archives_expected_honours_the_floor(version: str, expected: bool) -> None:
    """The floor follows SemVer precedence, not a string comparison."""
    assert cli_archives_expected(version) is expected, (
        f"expected cli_archives_expected({version!r}) to be {expected}"
    )


def _reference_precedence(left: str, right: str) -> int:
    """Return -1, 0, or 1 for ``left`` against ``right`` by SemVer precedence."""

    def key(version: str) -> tuple[int, int, int, bool, list[tuple[int, int, str]]]:
        """Return a precedence key for ``version`` per SemVer 2.0.0."""
        core, _, pre = version.split("+", 1)[0].partition("-")
        major, minor, patch = (int(part) for part in core.split("."))
        identifiers = (
            [
                (0, int(item), "") if item.isdigit() else (1, 0, item)
                for item in pre.split(".")
            ]
            if pre
            else []
        )
        return (major, minor, patch, not pre, identifiers)

    left_key, right_key = key(left), key(right)
    return (left_key > right_key) - (left_key < right_key)


# Each pre-release identifier is numeric without leading zeroes or
# alphanumeric with at least one non-digit, joined by dots, per SemVer 2.0.0.
_VALID_PRE_RELEASE_IDENTIFIER = r"(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
_PRE_RELEASE = st.one_of(
    st.just(""),
    st.from_regex(
        rf"-{_VALID_PRE_RELEASE_IDENTIFIER}"
        rf"(?:\.{_VALID_PRE_RELEASE_IDENTIFIER})*",
        fullmatch=True,
    ),
)
_CORE = st.builds(
    lambda major, minor, patch: f"{major}.{minor}.{patch}",
    st.integers(min_value=0, max_value=99999),
    st.integers(min_value=0, max_value=99999),
    st.integers(min_value=0, max_value=99999),
)
# Build identifiers allow leading zeroes and numeric-only values, unlike
# pre-release identifiers, and are joined by dots after a literal plus sign.
_VALID_BUILD_IDENTIFIER = r"[0-9A-Za-z-]+"
_BUILD = st.one_of(
    st.just(""),
    st.from_regex(
        rf"\+{_VALID_BUILD_IDENTIFIER}(?:\.{_VALID_BUILD_IDENTIFIER})*",
        fullmatch=True,
    ),
)
_SEMVER = st.tuples(_CORE, _PRE_RELEASE, _BUILD).map(
    lambda parts: parts[0] + parts[1] + parts[2]
)
_SAME_CORE_PAIR = st.tuples(_CORE, _PRE_RELEASE, _PRE_RELEASE, _BUILD).map(
    lambda parts: (parts[0] + parts[1] + parts[3], parts[0] + parts[2] + parts[3])
)
_VERSION_PAIR = st.one_of(st.tuples(_SEMVER, _SEMVER), _SAME_CORE_PAIR)


@given(pair=_VERSION_PAIR)
def test_parse_semver_agrees_with_a_reference_comparator(
    pair: tuple[str, str],
) -> None:
    """The floor's comparison agrees with an independent precedence oracle."""
    left, right = pair
    floor = cli_archives_expected(right)
    reference = _reference_precedence(right, "0.4.0") >= 0
    assert floor is reference, f"{left=} {right=}"
    # The key comparison must match the oracle in both directions.
    left_key = parse_semver(left).precedence_key()
    right_key = parse_semver(right).precedence_key()
    forward = (left_key > right_key) - (left_key < right_key)
    backward = (right_key > left_key) - (right_key < left_key)
    expected = _reference_precedence(left, right)
    assert forward == expected, f"precedence of {left=} against {right=}"
    assert backward == -expected, f"reverse precedence of {left=} and {right=}"


def test_numeric_pre_release_identifiers_sort_numerically() -> None:
    """``rc.10`` must sort after ``rc.2``, not lexically before it."""
    earlier = parse_semver("0.4.0-rc.2").precedence_key()
    later = parse_semver("0.4.0-rc.10").precedence_key()
    assert earlier < later, "rc.2 must sort before rc.10"
    assert _reference_precedence("0.4.0-rc.2", "0.4.0-rc.10") == -1, (
        "the reference comparator must also order rc.2 before rc.10"
    )


@pytest.mark.parametrize(
    ("version", "expected"),
    [
        pytest.param("1.0.0-0", ("0",), id="numeric-zero"),
        pytest.param("1.0.0-rc.1", ("rc", "1"), id="alphanumeric"),
        pytest.param("1.0.0-01a", ("01a",), id="leading-digits-with-letter"),
    ],
)
def test_parse_semver_preserves_valid_pre_release_identifiers(
    version: str, expected: tuple[str, ...]
) -> None:
    """Valid SemVer pre-release identifiers remain parseable."""
    parsed = parse_semver(version)
    assert parsed.pre_release == expected, (
        f"{version!r} must preserve its pre-release identifiers"
    )


@pytest.mark.parametrize(
    "version",
    [
        pytest.param("1.0.0-.", id="empty-identifier"),
        pytest.param("1.0.0-01", id="numeric-leading-zero"),
        pytest.param("1.0.0-", id="missing-identifiers"),
        pytest.param("1.0.0-rc..1", id="double-dot"),
        pytest.param("1.0.0-rc_1", id="invalid-character"),
    ],
)
def test_parse_semver_rejects_malformed_pre_release_identifiers(
    version: str,
) -> None:
    """Malformed SemVer pre-release identifiers are refused."""
    with pytest.raises(ReleaseAssetError, match="not a semantic version"):
        parse_semver(version)


@pytest.mark.parametrize(
    ("version", "equivalent"),
    [
        pytest.param("0.4.0+build.5", "0.4.0", id="named-build-identifiers"),
        pytest.param("1.0.0+001", "1.0.0", id="numeric-leading-zero-build"),
        pytest.param(
            "1.0.0-rc.1+exp.sha.5114f85",
            "1.0.0-rc.1",
            id="pre-release-and-build",
        ),
    ],
)
def test_parse_semver_accepts_and_ignores_valid_build_metadata(
    version: str, equivalent: str
) -> None:
    """Valid build metadata parses without changing precedence."""
    parsed = parse_semver(version)
    baseline = parse_semver(equivalent)
    assert parsed.pre_release == baseline.pre_release, (
        f"{version!r} must keep the pre-release identifiers of {equivalent!r}"
    )
    assert parsed.precedence_key() == baseline.precedence_key(), (
        f"{version!r} must have the precedence of {equivalent!r}"
    )


@pytest.mark.parametrize(
    "version",
    [
        pytest.param("0.3.00", id="core-leading-zero-patch"),
        pytest.param("01.0.0", id="core-leading-zero-major"),
        pytest.param("1.00.0", id="core-leading-zero-minor"),
        pytest.param("0.3.00+meta", id="core-leading-zero-with-build"),
        pytest.param("1.0.\u0663", id="unicode-digit-core"),
        pytest.param("1.0.0+", id="empty-build-metadata"),
        pytest.param("1.0.0+.", id="empty-build-identifier"),
        pytest.param("1.0.0+build..1", id="double-dot-build"),
        pytest.param("1.0.0+build_1", id="invalid-build-character"),
        pytest.param("0.3.0+!", id="invalid-build-punctuation"),
        pytest.param("1.0.0+build+2", id="multiple-plus-signs"),
        pytest.param("1.0.0+\u00e9", id="unicode-build-identifier"),
    ],
)
def test_parse_semver_rejects_malformed_core_and_build_metadata(
    version: str,
) -> None:
    """Malformed core numbers and build metadata are refused."""
    with pytest.raises(ReleaseAssetError, match="not a semantic version"):
        parse_semver(version)


# ---------------------------------------------------------------------------
# manifest-version
# ---------------------------------------------------------------------------


def test_manifest_version_reads_an_inherited_version(tmp_path: Path) -> None:
    """A manifest whose package inherits the workspace version reports it."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "whitaker"\nversion.workspace = true\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    assert manifest_version(manifest) == "0.4.0", (
        "the root manifest must report its workspace version"
    )


def test_member_manifest_resolves_the_workspace_version(tmp_path: Path) -> None:
    """A member with no version of its own reads the workspace root's."""
    (tmp_path / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["installer"]\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    member = tmp_path / "installer" / "Cargo.toml"
    member.parent.mkdir()
    member.write_text(
        '[package]\nname = "whitaker-installer"\nversion.workspace = true\n',
        encoding="utf-8",
    )
    assert manifest_version(member) == "0.4.0", (
        "a member manifest must report its ancestor workspace version"
    )


def test_member_without_a_workspace_root_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A member whose tree declares no workspace version is refused."""
    member = tmp_path / "Cargo.toml"
    member.write_text(
        '[package]\nname = "whitaker"\nversion.workspace = true\n',
        encoding="utf-8",
    )
    # Isolate the negative case from any workspace manifest above tmp_path.
    monkeypatch.setattr(release_asset_versions, "_workspace_root", lambda _path: None)
    with pytest.raises(ReleaseAssetError, match="no ancestor manifest"):
        manifest_version(member)


def test_manifest_version_rejects_a_literal_version(tmp_path: Path) -> None:
    """A literal package version is refused, because lockstep must be structural."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "whitaker"\nversion = "0.3.0"\n\n'
        '[workspace.package]\nversion = "0.4.0"\n',
        encoding="utf-8",
    )
    with pytest.raises(ReleaseAssetError, match="version.workspace"):
        manifest_version(manifest)


# ---------------------------------------------------------------------------
# Command-line surface
# ---------------------------------------------------------------------------


def test_cli_prints_expected_false_below_the_floor(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The subcommand prints ``expected=false`` below the floor and exits 0."""
    assert release_assets.main(["cli-archives-expected", "0.3.0"]) == 0, (
        "cli-archives-expected must exit 0 for a valid version"
    )
    assert capsys.readouterr().out.strip() == "expected=false", (
        "versions below the floor must print expected=false"
    )


@pytest.mark.parametrize("version", ["0.3.00", "0.3.0+!"])
def test_cli_rejects_malformed_below_floor_version(
    version: str, capsys: pytest.CaptureFixture[str]
) -> None:
    """Malformed below-floor versions fail instead of printing expected=false."""
    assert release_assets.main(["cli-archives-expected", version]) == 1, (
        "a malformed version must not succeed as a below-floor check"
    )
    captured = capsys.readouterr()
    assert captured.out == "", "a malformed version must not print an expected value"
    assert "not a semantic version" in captured.err, (
        f"the error must name the malformed version: {captured.err}"
    )


def test_cli_exits_one_with_a_named_reason(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """A violated invariant exits 1 and names the reason on stderr."""
    assert (
        release_assets.main(["check-complete", str(tmp_path), "--version", VERSION])
        == 1
    ), "an incomplete release set must exit 1"
    assert "missing or half-built" in capsys.readouterr().err, (
        "the error must name the incomplete archive set"
    )
