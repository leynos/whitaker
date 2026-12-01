"""The nextest profiles this repository's guide states, by value.

Split from ``timeout_ordering_test``, and again from
``compile_contract_allowance_test``, so no module outgrows the 400-line
limit ``AGENTS.md`` sets. The ordering assertions there hold for a wide
range of values, so a profile can drift to a budget nobody chose without
failing any of them; these pin the values the guide records.

``REQUIRED_OVERRIDES`` lives in ``nextest_overrides`` because the
compile-contract module also reads it, asking a different question of the
same configuration.
Neither module reads the file at import: each takes the parsed
configuration from a fixture over ``nextest_config.load_nextest_config``,
the one boundary that reads it and names the file when it cannot.

nextest's custom profiles inherit ``[profile.default]`` and its
``[[overrides]]`` are consulted, so restating the budgets in ``ci`` is
this repository's policy rather than a correctness requirement. The
contract holds the policy: a value present in one profile and not the
other is the state these tests exist to catch.
"""

from __future__ import annotations

import pathlib
import re
import typing as typ

import pytest
from nextest_config import load_nextest_config
from nextest_overrides import (
    Allowance,
    REQUIRED_OVERRIDES,
    TRYBUILD_CONTRACT_FILTER,
)

#: The base per-test allowance both profiles must declare, as the guide
#: states it. Asserted by value rather than by shape, because the
#: ordering assertions hold for a wide range of values and would not
#: notice a profile drifting to a budget nobody chose.
BASE_SLOW_TIMEOUT: typ.Final[dict[str, object]] = {
    "period": "300s",
    "terminate-after": 1,
    "grace-period": "5s",
}

#: The whole-run budget both profiles must declare.
REQUIRED_GLOBAL_TIMEOUT: typ.Final[str] = "300m"


@pytest.fixture(scope="module")
def parsed_nextest() -> dict[str, typ.Any]:
    """Return the nextest configuration, parsed.

    Parsed rather than matched for the value assertions below: a
    commented-out budget reads as an active one to a regular expression,
    so a line nobody meant could satisfy an assertion about a value.

    Returns
    -------
    dict[str, typ.Any]
        The parsed document.
    """
    return load_nextest_config()


@pytest.mark.parametrize("profile", ["default", "ci"], ids=str)
def test_each_profile_declares_the_base_allowance_the_guide_states(
    parsed_nextest: dict[str, typ.Any], profile: str
) -> None:
    """The ordering holds for many values; only one is documented.

    Asserting the ordering alone would let a profile drift to a budget
    nobody chose and the guide does not describe, while every comparison
    still passed. This pins the three fields the guide names, so a change
    to any of them has to change the guide in the same commit.
    """
    section = parsed_nextest["profile"][profile]
    assert section.get("slow-timeout") == BASE_SLOW_TIMEOUT, (
        f"[profile.{profile}] must declare the base slow-timeout the "
        f"developers' guide states, {BASE_SLOW_TIMEOUT}; got "
        f"{section.get('slow-timeout')}"
    )


@pytest.mark.parametrize("profile", ["default", "ci"], ids=str)
def test_each_profile_declares_the_whole_run_budget(
    parsed_nextest: dict[str, typ.Any], profile: str
) -> None:
    """Both profiles carry it, and carry the same one.

    `ci` would fall back to the default profile's budget if it declared
    none, so this is repository policy rather than a nextest
    requirement. The policy exists because the two profiles run
    different sets of tests, and a budget that governs one lane should
    be readable in the profile that lane selects.
    """
    section = parsed_nextest["profile"][profile]
    assert section.get("global-timeout") == REQUIRED_GLOBAL_TIMEOUT, (
        f"[profile.{profile}] must set global-timeout to "
        f"{REQUIRED_GLOBAL_TIMEOUT}; got {section.get('global-timeout')}"
    )


@pytest.mark.parametrize(
    ("profile", "needle", "allowance"),
    [
        pytest.param(profile, needle, allowance, id=f"{profile}-{needle[:24]}")
        for profile, overrides in sorted(REQUIRED_OVERRIDES.items())
        for needle, allowance in sorted(overrides.items())
    ],
)
def test_each_profile_states_the_overrides_its_own_tests_need(
    parsed_nextest: dict[str, typ.Any],
    profile: str,
    needle: str,
    allowance: Allowance,
) -> None:
    """Both profiles declare all allowances, whole.

    nextest consults ``[[profile.default.overrides]]`` when ``ci`` is
    selected, so restating them is repository policy rather than a
    correctness requirement: ``ci`` is the profile that includes the
    toolchain binaries, and an allowance that only exists one section
    away is one a reader of this profile will not see. Restating it also
    makes a later divergence between the two profiles explicit rather
    than silent.

    Each policy key is compared as a whole table, so the grace period is
    asserted alongside the period and the multiplier, and the retry policy
    alongside its count, backoff and delay. Compile contracts explicitly
    disable retries because each attempt repeats a costly nested build.
    Checking only the period would let the grace period be dropped, and the
    watchdog above these budgets is sized to cover exactly that wait.

    The filter is compared whole and exactly, per profile. A substring
    would accept a narrowed filter: dropping a clause from a `ui`
    disjunction leaves each selected needle intact while the affected tests
    lose the 20-minute allowance and fall back to the base 300 seconds.

    Only overrides that declare a budget are counted. The default
    profile matches ``binary(slow_toolchain)`` twice, once for the
    allowance and once to serialize three scenarios that contend on
    shared rustup state, and the second carries no timeout to assert.
    """
    overrides = parsed_nextest["profile"][profile].get("overrides") or []
    matching = [
        override
        for override in overrides
        if override.get("filter") == needle and "slow-timeout" in override
    ]
    assert len(matching) == 1, (
        f"[profile.{profile}] must carry exactly one override whose filter is "
        f"{needle!r} and which declares a slow-timeout, found {len(matching)}; "
        f"each profile states its own allowances"
    )
    assert matching[0].get("slow-timeout") == allowance.slow_timeout, (
        f"[profile.{profile}]'s {needle!r} override must declare "
        f"{allowance.slow_timeout}, got {matching[0].get('slow-timeout')}"
    )
    assert matching[0].get("test-group") == allowance.test_group, (
        f"[profile.{profile}]'s {needle!r} override must name test-group "
        f"{allowance.test_group!r}, got {matching[0].get('test-group')!r}; a "
        f"longer allowance without the group lets the tests it covers run "
        f"concurrently against the shared target directory"
    )
    assert matching[0].get("retries") == allowance.retries, (
        f"[profile.{profile}]'s {needle!r} override must declare retries "
        f"{allowance.retries}, got {matching[0].get('retries')}; Dylint UI "
        f"harnesses retain retries for transient Windows rename failures, "
        f"while the compile-contract override disables retries; "
        f"`crates/whitaker_lint_core/tests/nextest_ui_filter.rs` also requires "
        f"the UI retry policy"
    )


MAKEFILE: typ.Final[pathlib.Path] = (
    pathlib.Path(__file__).resolve().parents[2] / "Makefile"
)


def _makefile_variable(name: str) -> str:
    """Return the value of a ``NAME ?= value`` assignment in the Makefile."""
    match = re.search(rf"^{name} \?= (.+)$", MAKEFILE.read_text(), re.MULTILINE)
    assert match, f"Makefile has no {name} assignment"
    return match.group(1)


#: The one contract test that does move coverage: it expands the
#: ``whitaker_test_macros`` proc macro inside rustc, so the instrumented macro
#: crate's lines count only while it runs (measured: 4 lines).
COVERAGE_KEPT_CONTRACT_TEST: typ.Final[str] = (
    "test(fixture_expansion_lint_attribute_contract)"
)


def test_coverage_filter_matches_the_default_profile(
    parsed_nextest: dict[str, typ.Any],
) -> None:
    """The Makefile filter must not drift from the nextest default.

    ``make coverage`` replaces the profile's ``default-filter`` with
    ``COVERAGE_BASE_FILTER``, so changing one and not the other silently
    changes which tests coverage runs. Compare the live values rather than a
    second copy of the string.
    """
    default_filter = parsed_nextest["profile"]["default"]["default-filter"]
    coverage_filter = _makefile_variable("COVERAGE_BASE_FILTER")
    assert coverage_filter == default_filter, (
        "COVERAGE_BASE_FILTER must equal the default profile's default-filter; "
        f"got {coverage_filter!r}, expected {default_filter!r}"
    )


def test_coverage_skips_the_override_contracts_but_the_one_that_counts() -> None:
    """The Makefile lists track the nextest override, less the one test that counts.

    ``TRYBUILD_CONTRACT_FILTER`` combines the seven standard compile-contract
    overrides with the separately budgeted nested trybuild test.
    ``COVERAGE_SKIPPED_TRYBUILD_FILTER`` lists those eight tests less the one
    that moves coverage, so adding a contract test to one place and not the
    other fails here instead of silently changing the coverage lane.
    """
    all_eight = _makefile_variable("TRYBUILD_CONTRACT_FILTER")
    assert all_eight == TRYBUILD_CONTRACT_FILTER, (
        "TRYBUILD_CONTRACT_FILTER must combine the standard and nested "
        "nextest compile-contract filters"
    )
    expected = " | ".join(
        part
        for part in TRYBUILD_CONTRACT_FILTER.split(" | ")
        if part != COVERAGE_KEPT_CONTRACT_TEST
    )
    assert _makefile_variable("COVERAGE_SKIPPED_TRYBUILD_FILTER") == expected, (
        "make coverage must skip every compile-contract test except the "
        "proc-macro expansion test that adds coverage"
    )


def test_windows_compat_runs_the_contracts_that_coverage_skips() -> None:
    """``windows-compat`` runs ``make test NEXTEST_PROFILE=ci``, which includes them.

    ``make coverage`` skips seven compile-contract tests. They are compile-time API
    contracts, not platform-specific, and ``linux-full`` builds no test binaries
    (a step there cost a cold workspace test build, 1,693 s), so the Windows
    lane's full test run is their CI home.
    """
    workflow = (MAKEFILE.parent / ".github" / "workflows" / "ci.yml").read_text()
    assert re.search(
        r"^\s+run: make test NEXTEST_PROFILE=ci$", workflow, re.MULTILINE
    ), (
        "ci.yml must run `make test NEXTEST_PROFILE=ci` so the contracts "
        "that coverage skips still run"
    )
    assert "make trybuild-contracts" not in workflow, (
        "ci.yml must not run `make trybuild-contracts`: linux-full builds no "
        "test binaries and the step added a cold workspace test build"
    )
