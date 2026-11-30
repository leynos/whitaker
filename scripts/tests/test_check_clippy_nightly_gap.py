"""Test the nightly-gap checker's parser and its pure assessment.

The parser is the one strict path both sources take, so every malformed shape
must fail closed with its source named. The assessment is pure: it turns two
dates into a gap and a severity, and the threshold boundaries are pinned
exactly.

Run with ``make test-clippy-nightly-gap``.
"""

from __future__ import annotations

import datetime
import types
import typing as typ

import pytest
from hypothesis import given
from hypothesis import strategies as st

from clippy_nightly_gap_support import (
    LIVE_TOOLCHAIN,
    SCRIPT,
    diagnose,
    document,
)


class _Channel(typ.Protocol):
    """The shape of a channel the checker builds."""

    name: str
    day: datetime.date


def _channel(checker: types.ModuleType, day: datetime.date) -> _Channel:
    """Return a channel naming ``day``."""
    return checker.Channel(name=f"nightly-{day.isoformat()}", day=day)


@pytest.mark.parametrize(
    ("data", "expected"),
    [
        pytest.param(document("nightly-2031-03-07"), "2031-03-07", id="minimal"),
        pytest.param(
            b'[toolchain]\nchannel = "nightly-2032-02-29"\ncomponents = ["clippy"]\n',
            "2032-02-29",
            id="leap-day",
        ),
        pytest.param(
            b'[toolchain]\r\nchannel = "nightly-2031-01-01"\r\n',
            "2031-01-01",
            id="crlf",
        ),
        pytest.param(
            b'# comment\n[toolchain]\nchannel = "nightly-2030-12-31"\n'
            b'profile = "minimal"\n',
            "2030-12-31",
            id="extra-keys",
        ),
    ],
)
def test_a_valid_file_yields_its_channel_and_date(
    clippy_gap_checker: types.ModuleType, data: bytes, expected: str
) -> None:
    """The same strict path reads both sources, so every valid shape works."""
    channel = clippy_gap_checker.parse_channel(data, "probe.toml")
    assert channel.day.isoformat() == expected, channel


@pytest.mark.parametrize(
    ("data", "expected"),
    [
        pytest.param(b"\xff\xfe", "not valid UTF-8", id="invalid-utf8"),
        pytest.param(b"[toolchain\n", "not valid TOML", id="invalid-toml"),
        pytest.param(
            b'channel = "nightly-2031-03-07"\n',
            "no [toolchain] table",
            id="no-table",
        ),
        pytest.param(
            b'toolchain = "nightly-2031-03-07"\n',
            "no [toolchain] table",
            id="table-not-a-mapping",
        ),
        pytest.param(b"[toolchain]\ncomponents = []\n", "no string", id="no-channel"),
        pytest.param(
            b"[toolchain]\nchannel = 20310307\n",
            "no string",
            id="channel-not-a-string",
        ),
        pytest.param(
            b'[toolchain]\nchannel = "stable"\n', "dated nightly", id="stable"
        ),
        pytest.param(
            b'[toolchain]\nchannel = "nightly"\n', "dated nightly", id="undated"
        ),
        pytest.param(
            b'[toolchain]\nchannel = "nightly-2031-3-07"\n',
            "dated nightly",
            id="short-month",
        ),
        pytest.param(
            b'[toolchain]\nchannel = "nightly-2031-03-07-extra"\n',
            "dated nightly",
            id="suffix",
        ),
        pytest.param(
            b'[toolchain]\nchannel = "nightly-2031-02-30"\n',
            "impossible date",
            id="impossible-date",
        ),
        pytest.param(
            b'[toolchain]\nchannel = "nightly-2031-03-07"\n'
            b'channel = "nightly-2031-03-08"\n',
            "not valid TOML",
            id="duplicate-channel",
        ),
    ],
)
def test_a_malformed_file_fails_closed_and_names_its_source(
    clippy_gap_checker: types.ModuleType, data: bytes, expected: str
) -> None:
    """An unreadable source is an error, never a quiet pass."""
    with pytest.raises(clippy_gap_checker.NightlyGapError) as caught:
        clippy_gap_checker.parse_channel(data, "probe.toml")
    message = diagnose(caught.value)
    assert "probe.toml" in message, message
    assert expected in message, message


@pytest.mark.parametrize(
    ("gap_days", "expected"),
    [
        pytest.param(-10, "ok", id="negative"),
        pytest.param(0, "ok", id="zero"),
        pytest.param(44, "ok", id="below-warning"),
        pytest.param(45, "warning", id="warning-threshold"),
        pytest.param(60, "warning", id="at-failure-threshold"),
        pytest.param(61, "failure", id="above-failure-threshold"),
    ],
)
def test_the_severity_boundaries_are_exact(
    clippy_gap_checker: types.ModuleType, gap_days: int, expected: str
) -> None:
    """Forty-five warns, sixty still warns, and sixty-one fails."""
    severity = clippy_gap_checker.severity_for(gap_days)
    assert severity.value == expected, (gap_days, severity)


def test_the_gap_is_clippy_minus_whitaker(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """A negative gap means Whitaker is ahead, which is not a failure."""
    clippy = _channel(clippy_gap_checker, datetime.date(2031, 1, 2))
    whitaker = _channel(clippy_gap_checker, datetime.date(2031, 1, 3))
    assessment = clippy_gap_checker.assess_gap(clippy, whitaker)
    assert assessment.gap_days == -1, assessment
    assert assessment.severity is clippy_gap_checker.Severity.OK, assessment


def test_the_thresholds_are_the_reviewed_values(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """The named constants carry the reviewed numbers, not a condition."""
    assert clippy_gap_checker.WARNING_THRESHOLD_DAYS == 45, (
        clippy_gap_checker.WARNING_THRESHOLD_DAYS
    )
    assert clippy_gap_checker.FAILURE_THRESHOLD_DAYS == 60, (
        clippy_gap_checker.FAILURE_THRESHOLD_DAYS
    )


@given(
    whitaker=st.dates(
        min_value=datetime.date(2000, 1, 1),
        max_value=datetime.date(2035, 12, 31),
    ),
    ahead=st.integers(min_value=-500, max_value=500),
)
def test_the_classification_matches_the_named_thresholds(
    clippy_gap_checker: types.ModuleType, whitaker: datetime.date, ahead: int
) -> None:
    """The verdict is the thresholds read over a broad range of pairs."""
    clippy = whitaker + datetime.timedelta(days=ahead)
    assessment = clippy_gap_checker.assess_gap(
        _channel(clippy_gap_checker, clippy),
        _channel(clippy_gap_checker, whitaker),
    )
    if ahead > clippy_gap_checker.FAILURE_THRESHOLD_DAYS:
        expected = clippy_gap_checker.Severity.FAILURE
    elif ahead >= clippy_gap_checker.WARNING_THRESHOLD_DAYS:
        expected = clippy_gap_checker.Severity.WARNING
    else:
        expected = clippy_gap_checker.Severity.OK
    assert assessment.gap_days == ahead, (whitaker, ahead, assessment)
    assert assessment.severity is expected, (whitaker, ahead, assessment)


_RANK = {"ok": 0, "warning": 1, "failure": 2}


@given(
    whitaker=st.dates(
        min_value=datetime.date(2000, 1, 1),
        max_value=datetime.date(2035, 12, 31),
    ),
    ahead=st.integers(min_value=-500, max_value=500),
)
def test_severity_never_falls_as_the_gap_grows(
    clippy_gap_checker: types.ModuleType, whitaker: datetime.date, ahead: int
) -> None:
    """One more day of drift cannot make the verdict less severe."""
    clippy = whitaker + datetime.timedelta(days=ahead)
    lower = clippy_gap_checker.assess_gap(
        _channel(clippy_gap_checker, clippy),
        _channel(clippy_gap_checker, whitaker),
    )
    higher = clippy_gap_checker.assess_gap(
        _channel(clippy_gap_checker, clippy + datetime.timedelta(days=1)),
        _channel(clippy_gap_checker, whitaker),
    )
    assert _RANK[higher.severity.value] >= _RANK[lower.severity.value], (
        ahead,
        lower,
        higher,
    )


def test_the_script_does_not_restate_the_repository_channel(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """The check compares the two files; it must not embed Whitaker's pin."""
    live = clippy_gap_checker.parse_channel(
        LIVE_TOOLCHAIN.read_bytes(), str(LIVE_TOOLCHAIN)
    )
    source = SCRIPT.read_text(encoding="utf-8")
    assert live.name not in source, live.name
