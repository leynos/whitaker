#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = ["cyclopts>=2.9"]
# ///
"""Fail a scheduled check when Clippy's nightly runs far ahead of Whitaker's.

Whitaker's lints build against Clippy's internals through Dylint, so Whitaker
can adopt only a nightly that Clippy's ``main`` already supports. Nothing in
the build notices when that distance grows: a pinned nightly stays green for
as long as the APIs it uses do, and each month of drift is absorbed in one
large upgrade.

This check reads the dated nightly in Clippy's ``rust-toolchain.toml`` and the
one in Whitaker's, then reports the gap. It warns from
`WARNING_THRESHOLD_DAYS` and fails above `FAILURE_THRESHOLD_DAYS`. It never
compares either channel with a remembered value and never rewrites a pin: it
measures lag, which says nothing about whether moving Whitaker's pin is safe.
The coordinated toolchain runbook and the installer rollout in #561 still own
that move.

The check fails closed. A source that cannot be fetched, decoded, parsed or
read as a dated nightly is an error, not a pass with nothing to report.

Example
-------
Run it from the repository root:

    scripts/check_clippy_nightly_gap.py

Point it at a local pair of files while testing:

    scripts/check_clippy_nightly_gap.py --toolchain probe.toml \
        --clippy-url http://127.0.0.1:8000/rust-toolchain.toml
"""

from __future__ import annotations

import dataclasses
import email.message
import enum
import http.client
import ipaddress
import re
import sys
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from datetime import date
from pathlib import Path
from typing import cast

import cyclopts

#: Clippy's own pinned toolchain, read from the raw file on ``main``. One
#: request serves the check; the GitHub API's contents endpoint would add a
#: JSON decode for no more information.
CLIPPY_TOOLCHAIN_URL = (
    "https://raw.githubusercontent.com/rust-lang/rust-clippy/main/rust-toolchain.toml"
)

#: The gap, in days, at which the scheduled run starts warning. It is early
#: notice, not a deadline: a move still waits for Clippy's support.
WARNING_THRESHOLD_DAYS = 45

#: The gap, in days, above which the scheduled run fails. A gap of exactly
#: this many days still only warns; the threshold is exceeded, not reached.
FAILURE_THRESHOLD_DAYS = 60

#: How long one fetch may take before the check reports a transient failure.
REQUEST_TIMEOUT_SECONDS = 10

#: The largest toolchain file that will be read. The real file is a few
#: hundred bytes; a response past this bound is refused rather than buffered.
MAXIMUM_RESPONSE_BYTES = 64 * 1024

#: Whitaker's own pin, resolved from this script so the check works from any
#: working directory.
DEFAULT_TOOLCHAIN = Path(__file__).resolve().parents[1] / "rust-toolchain.toml"

#: A dated nightly channel and the calendar date it names. Full-match keeps a
#: malformed channel from reaching the comparison as a plausible substring.
_NIGHTLY_CHANNEL = re.compile(r"nightly-(?P<day>\d{4}-\d{2}-\d{2})")

app = cyclopts.App(config=cyclopts.config.Env("INPUT_", command=False))


class NightlyGapError(Exception):
    """A toolchain source did not yield a dated nightly channel."""


def _redirect_failure(arguments: tuple[object, ...]) -> str:
    """Describe a refused redirect, naming the request and any target."""
    source = (
        cast(urllib.request.Request, arguments[0]).full_url
        if arguments
        else "the requested URL"
    )
    headers = arguments[4] if len(arguments) > 4 else None
    target = (
        cast(email.message.Message, headers).get("Location")
        if headers is not None
        else None
    )
    destination = f" to {target!r}" if target is not None else ""
    return (
        f"refusing redirect from {source!r}{destination}: the toolchain file "
        "must be served directly over https or loopback http"
    )


class _NoRedirects(urllib.request.HTTPRedirectHandler):
    """Refuse every redirect so one check makes exactly one request."""

    def http_error_302(self, *arguments: object) -> None:
        """Refuse a redirect rather than following it to an unchecked URL.

        The base handler fixes this method's five-argument signature, so the
        tuple is read rather than naming parameters the override cannot
        change.
        """
        raise NightlyGapError(_redirect_failure(arguments))

    http_error_301 = http_error_302
    http_error_303 = http_error_302
    http_error_307 = http_error_302
    http_error_308 = http_error_302


class Severity(enum.Enum):
    """How a measured gap is reported."""

    OK = "ok"
    WARNING = "warning"
    FAILURE = "failure"


@dataclasses.dataclass(frozen=True)
class Channel:
    """A dated nightly channel and the calendar date it names."""

    name: str
    day: date


@dataclasses.dataclass(frozen=True)
class Assessment:
    """The gap between two pins and the verdict it earns."""

    clippy: Channel
    whitaker: Channel
    gap_days: int
    severity: Severity


def _decode_utf8(data: bytes, source: str) -> str:
    """Decode a toolchain file as strict UTF-8, naming the source on failure."""
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as error:
        message = f"{source} is not valid UTF-8: {error}"
        raise NightlyGapError(message) from error


def _load_toml(text: str, source: str) -> dict[str, object]:
    """Parse a toolchain file as TOML, naming the source on failure."""
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        message = f"{source} is not valid TOML: {error}"
        raise NightlyGapError(message) from error


def _toolchain_table(document: dict[str, object], source: str) -> dict[str, object]:
    """Return the document's ``[toolchain]`` table, or fail naming the source."""
    toolchain = document.get("toolchain")
    if not isinstance(toolchain, dict):
        message = f"{source} has no [toolchain] table"
        raise NightlyGapError(message)
    return toolchain


def _channel_name(toolchain: dict[str, object], source: str) -> str:
    """Return the table's string channel, or fail naming the source."""
    channel = toolchain.get("channel")
    if not isinstance(channel, str):
        message = f"{source} has no string toolchain.channel"
        raise NightlyGapError(message)
    return channel


def _channel_day(channel: str, source: str) -> date:
    """Return the date a dated nightly names, or fail naming the source."""
    match = _NIGHTLY_CHANNEL.fullmatch(channel)
    if match is None:
        message = (
            f"{source} names {channel!r}, not a dated nightly (nightly-YYYY-MM-DD)"
        )
        raise NightlyGapError(message)
    try:
        return date.fromisoformat(match["day"])
    except ValueError as error:
        message = f"{source} names an impossible date in {channel!r}: {error}"
        raise NightlyGapError(message) from error


def parse_channel(data: bytes, source: str) -> Channel:
    r"""Return the dated nightly channel one toolchain file names.

    Parameters
    ----------
    data : bytes
        The toolchain file's contents.
    source : str
        A name for the file, used in every error message.

    Returns
    -------
    Channel
        The channel and the date it names.

    Raises
    ------
    NightlyGapError
        When the bytes are not UTF-8 TOML with a dated nightly in
        ``toolchain.channel``.

    Example
    -------
        >>> channel = parse_channel(
        ...     b'[toolchain]\nchannel = "nightly-2031-03-07"\n', "probe"
        ... )
        >>> channel.name, channel.day.isoformat()
        ('nightly-2031-03-07', '2031-03-07')
    """
    document = _load_toml(_decode_utf8(data, source), source)
    toolchain = _toolchain_table(document, source)
    channel = _channel_name(toolchain, source)
    return Channel(name=channel, day=_channel_day(channel, source))


def severity_for(gap_days: int) -> Severity:
    """Return the severity a gap in days earns.

    Parameters
    ----------
    gap_days : int
        Days by which Clippy's nightly is ahead of Whitaker's. A negative
        value means Whitaker is ahead, which is not a failure.

    Returns
    -------
    Severity
        `Severity.OK` below the warning threshold, `Severity.WARNING` from
        the warning threshold through the failure threshold, and
        `Severity.FAILURE` above the failure threshold.

    Example
    -------
        >>> [severity_for(gap).value for gap in (44, 45, 60, 61)]
        ['ok', 'warning', 'warning', 'failure']
    """
    if gap_days > FAILURE_THRESHOLD_DAYS:
        return Severity.FAILURE
    if gap_days >= WARNING_THRESHOLD_DAYS:
        return Severity.WARNING
    return Severity.OK


def assess_gap(clippy: Channel, whitaker: Channel) -> Assessment:
    """Return the gap between two pins and the severity it earns.

    Parameters
    ----------
    clippy : Channel
        The channel Clippy's ``main`` pins.
    whitaker : Channel
        The channel Whitaker pins.

    Returns
    -------
    Assessment
        Both channels, the gap in whole days, and its severity.

    Example
    -------
        >>> clippy = Channel("nightly-2031-03-07", date(2031, 3, 7))
        >>> whitaker = Channel("nightly-2031-01-01", date(2031, 1, 1))
        >>> assessment = assess_gap(clippy, whitaker)
        >>> assessment.gap_days, assessment.severity.value
        (65, 'failure')
    """
    gap_days = (clippy.day - whitaker.day).days
    return Assessment(
        clippy=clippy,
        whitaker=whitaker,
        gap_days=gap_days,
        severity=severity_for(gap_days),
    )


def _escape_annotation(text: str) -> str:
    """Escape workflow-command metacharacters in external annotation text."""
    return text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def _days(count: int) -> str:
    """Format a day count with a singular or plural noun."""
    return f"{count} day" if abs(count) == 1 else f"{count} days"


def _summary(assessment: Assessment) -> str:
    """Describe both pins and the gap between them."""
    return (
        f"Clippy pins {assessment.clippy.name}; Whitaker pins "
        f"{assessment.whitaker.name}; the gap is "
        f"{_days(assessment.gap_days)}."
    )


def _warning_notice(assessment: Assessment) -> str:
    """Explain the early-notice annotation a gap of 45 days or more earns."""
    return (
        f"{_summary(assessment)} This reaches the {WARNING_THRESHOLD_DAYS}-day "
        "warning threshold, so the gap is worth planning to close."
    )


def _failure_notice(assessment: Assessment) -> str:
    """Explain the failure annotation a gap above 60 days earns."""
    return (
        f"{_summary(assessment)} This is above the {FAILURE_THRESHOLD_DAYS}-day "
        "failure threshold. The gap measures lag only; it does not prove a "
        "move is safe. Follow the coordinated toolchain runbook and the "
        "installer rollout in #561."
    )


def _is_loopback(host: str | None) -> bool:
    """Return whether a URL host names the local machine."""
    if host == "localhost":
        return True
    if host is None:
        return False
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def _require_allowed_url(url: str) -> None:
    """Refuse anything but HTTPS or a loopback HTTP URL."""
    try:
        parsed = urllib.parse.urlparse(url)
    except ValueError as error:
        message = f"refusing to fetch {url!r}: it is not a valid URL"
        raise NightlyGapError(message) from error
    if parsed.scheme == "https" and parsed.hostname:
        return
    if parsed.scheme == "http" and _is_loopback(parsed.hostname):
        return
    message = (
        f"refusing to fetch {url!r}: only https, or http on a loopback host, "
        "is permitted"
    )
    raise NightlyGapError(message)


def _transport_failure(url: str, error: BaseException) -> str:
    """Describe a transport failure, naming its kind and the re-run remedy."""
    if isinstance(error, urllib.error.HTTPError):
        detail = f"HTTP {error.code}"
    elif isinstance(error, urllib.error.URLError):
        detail = str(error.reason)
    elif isinstance(error, TimeoutError):
        detail = f"timed out after {REQUEST_TIMEOUT_SECONDS} seconds"
    elif isinstance(error, http.client.HTTPException):
        detail = f"failed while reading the response: {error!r}"
    else:
        detail = str(error)
    return (
        f"fetching {url} failed: {detail}; re-run the workflow, which is usually enough"
    )


def _read_toolchain(url: str) -> bytes:
    """Read one bounded response, translating transport failures to domain errors."""
    _require_allowed_url(url)
    request = urllib.request.Request(
        url, headers={"User-Agent": "whitaker-clippy-nightly-gap"}
    )
    opener = urllib.request.build_opener(_NoRedirects)
    try:
        with opener.open(request, timeout=REQUEST_TIMEOUT_SECONDS) as response:
            return response.read(MAXIMUM_RESPONSE_BYTES + 1)
    except (
        urllib.error.HTTPError,
        urllib.error.URLError,
        TimeoutError,
        http.client.HTTPException,
        OSError,
    ) as error:
        message = _transport_failure(url, error)
        raise NightlyGapError(message) from error


def _bounded(data: bytes, url: str) -> bytes:
    """Return the response bytes, refusing a response above the size limit."""
    if len(data) > MAXIMUM_RESPONSE_BYTES:
        message = (
            f"{url} returned more than {MAXIMUM_RESPONSE_BYTES} bytes; "
            "refusing the oversized response"
        )
        raise NightlyGapError(message)
    return data


def _fetch_toolchain(url: str) -> bytes:
    """Fetch one toolchain file with one bounded request."""
    return _bounded(_read_toolchain(url), url)


def _read_local(path: Path) -> bytes:
    """Read Whitaker's toolchain file, naming the path if it cannot be read."""
    try:
        return path.read_bytes()
    except OSError as error:
        message = f"cannot read {path}: {error}"
        raise NightlyGapError(message) from error


@app.default
def main(
    *,
    toolchain: Path = DEFAULT_TOOLCHAIN,
    clippy_url: str = CLIPPY_TOOLCHAIN_URL,
) -> int:
    """Report the gap between Clippy's and Whitaker's pinned nightlies.

    Parameters
    ----------
    toolchain : Path
        Whitaker's toolchain file.
    clippy_url : str
        Clippy's raw toolchain file at ``main``.

    Returns
    -------
    int
        Zero when the gap is below the warning threshold or only warns, and
        one when the gap fails or either source cannot be read.
    """
    try:
        clippy = parse_channel(
            _fetch_toolchain(clippy_url),
            f"Clippy's rust-toolchain.toml at {clippy_url}",
        )
        whitaker = parse_channel(_read_local(toolchain), str(toolchain))
    except NightlyGapError as error:
        print(f"::error::{_escape_annotation(str(error))}")
        return 1
    assessment = assess_gap(clippy, whitaker)
    print(_summary(assessment))
    if assessment.severity is Severity.OK:
        return 0
    # The issue asks for early notice at 45 days or more, so a failing gap
    # carries the warning as well as the error.
    warning = _warning_notice(assessment)
    print(f"::warning::{_escape_annotation(warning)}")
    if assessment.severity is Severity.WARNING:
        return 0
    failure = _failure_notice(assessment)
    print(f"::error::{_escape_annotation(failure)}")
    return 1


if __name__ == "__main__":
    # Cyclopts 2.x returns the command's integer instead of exiting, so this
    # wrapper carries a failure status to the process on every release the
    # script's metadata admits.
    sys.exit(app())
