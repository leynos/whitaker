#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Fail a lane whose compiler cache is broken, and warn when it only struggles.

`scripts/record-sccache-effectiveness.sh` publishes sccache's statistics; this
reads the JSON it writes and decides whether the lane's cache integration is
working. A green build says nothing about that: sccache falls back to local
disk, or fails every store, and still compiles.

Three conditions always fail the job, because each is a broken integration
rather than a bad day:

- the cache location is not the expected backend, so the server bound
  something other than the store the lane was configured for;
- sccache handled no compile requests, so it wrapped nothing;
- every store attempt failed, or every read did, which is the signature of an
  endpoint the server cannot use (Whitaker's runs 33748602187 and 33756048103
  failed 3,788 of 3,788 stores against GitHub's v2 service).

A fourth condition is a store that works only some of the time: write errors
exceed `ERROR_RATE_LIMIT` of the store attempts, or lookup timeouts exceed it
of the reads. `--error-rates` says what that does. `fail`, the default, is for
`main`, whose writes every branch reads. `warn` is for pull requests: a lost
write there costs a later compile on the same branch and says nothing about the
change under review. Either way the message carries the counts and the rate.

sccache records a timed-out lookup as a miss, so timeouts are judged against
the reads, never the stores: a warm lane stores almost nothing, and one timeout
beside one store would otherwise read as a 100% failure. Read errors have no
rate of their own. sccache declares `cache_read_errors` but never increments
it; a failed read lands in `cache_errors`, beside compile errors that say
nothing about the cache, so no counter isolates it.

Isolated read errors, write errors, timeouts and cache errors are reported as
warnings. A proxy hiccup costs one compile, and turning it into a red pull
request would reintroduce the external-service failure that moving CodeScene
off the pull-request lane removed. The measured healthy rate is far below the
limit: the cold run 35672193433 had one write error and one timeout against
1,572 store attempts on `coverage-check` and 1,212 on `linux-full`, about
0.1%.

The script is stdlib-only and runs on the runner image's own `python3`; it
also declares itself a uv script so it can run the other way.

Example
-------
    python3 scripts/check_sccache_health.py --expect-location ghac sccache-stats.json
"""

from __future__ import annotations

import argparse
import dataclasses
import json
import sys
from collections.abc import Mapping, Sequence
from fractions import Fraction
from pathlib import Path

DEFAULT_STATISTICS = Path("sccache-stats.json")

#: The share of store attempts that may fail to write, or of reads that may
#: time out, before the rate is reported. Exceeding it, not reaching it, counts.
#: Ten per cent is two orders of magnitude above the measured healthy rate
#: of about 0.1%, so ordinary noise stays below it.
ERROR_RATE_LIMIT = Fraction(1, 10)

#: Counters whose nonzero value is worth a warning on its own.
WARNED_COUNTERS: tuple[str, ...] = (
    "cache_read_errors",
    "cache_write_errors",
    "cache_timeouts",
)


@dataclasses.dataclass(frozen=True)
class Assessment:
    """What one lane's statistics say: failures first, then warnings."""

    failures: tuple[str, ...]
    warnings: tuple[str, ...]


def _counted(value: object) -> int:
    """Return a counter as an integer, summing a per-language breakdown.

    sccache reports some counters as plain integers and others as
    ``{"counts": {"Rust": n, ...}}``; both mean a total.

    Example
    -------
        >>> _counted({"counts": {"Rust": 3, "C/C++": 2}})
        5
    """
    if isinstance(value, int):
        return value
    if isinstance(value, Mapping):
        counts = value.get("counts", {})
        if isinstance(counts, Mapping):
            return sum(_counted(item) for item in counts.values())
    return 0


def _exceeds_limit(errors: int, attempts: int) -> bool:
    """Return whether ``errors`` are more than `ERROR_RATE_LIMIT` of ``attempts``.

    No attempts means no rate to judge; the "every store failed" and "every
    read failed" checks own the degenerate cases.

    Example
    -------
        >>> _exceeds_limit(11, 100), _exceeds_limit(10, 100), _exceeds_limit(1, 0)
        (True, False, False)
    """
    return attempts > 0 and Fraction(errors, attempts) > ERROR_RATE_LIMIT


def _excessive_rate(
    errors: int, attempts: int, error_name: str, attempt_name: str
) -> list[str]:
    """Return one message when ``errors`` exceed the limit, and none otherwise.

    Example
    -------
        >>> _excessive_rate(336, 459, "write errors", "store attempts")
        ['336 write errors in 459 store attempts (73.2%) exceed the 10% limit']
        >>> _excessive_rate(0, 0, "write errors", "store attempts")
        []
    """
    if not _exceeds_limit(errors, attempts):
        return []
    rate = errors / attempts
    return [
        f"{errors} {error_name} in {attempts} {attempt_name} ({rate:.1%}) "
        f"exceed the {float(ERROR_RATE_LIMIT):.0%} limit"
    ]


def _excessive_error_rates(stats: Mapping[str, object]) -> list[str]:
    """Return a message for each error rate above `ERROR_RATE_LIMIT`.

    A store attempt is a write or a write error. sccache counts a lookup that
    timed out as a miss, so the reads are the hits plus the misses and the
    timeouts are already inside that total.

    Example
    -------
        >>> _excessive_error_rates({"cache_hits": 1000, "cache_misses": 1,
        ...     "cache_timeouts": 1, "cache_writes": 1})
        []
    """
    write_errors = _counted(stats.get("cache_write_errors"))
    timeouts = _counted(stats.get("cache_timeouts"))
    stores = _counted(stats.get("cache_writes")) + write_errors
    reads = _counted(stats.get("cache_hits")) + _counted(stats.get("cache_misses"))
    return [
        *_excessive_rate(write_errors, stores, "write errors", "store attempts"),
        *_excessive_rate(timeouts, reads, "lookup timeouts", "reads"),
    ]


def _structural_failures(
    stats: Mapping[str, object], location: str, expected: str
) -> list[str]:
    """Return the conditions that mean the integration is broken."""
    writes = _counted(stats.get("cache_writes"))
    write_errors = _counted(stats.get("cache_write_errors"))
    hits = _counted(stats.get("cache_hits"))
    read_errors = _counted(stats.get("cache_read_errors"))
    checks = (
        (
            not location.startswith(expected),
            f"cache location is {location!r}, not the {expected!r} backend",
        ),
        (
            _counted(stats.get("compile_requests")) == 0,
            "sccache handled no compile requests, so it wrapped nothing",
        ),
        (
            write_errors > 0 and writes == 0,
            f"every store failed ({write_errors} write errors, no writes)",
        ),
        (
            read_errors > 0 and hits == 0,
            f"every read failed ({read_errors} read errors, no hits)",
        ),
    )
    return [message for failed, message in checks if failed]


def assess(
    document: Mapping[str, object], expected: str, *, rates_fail: bool = True
) -> Assessment:
    """Judge one `sccache --show-stats --stats-format json` document.

    Parameters
    ----------
    document : Mapping[str, object]
        The parsed statistics.
    expected : str
        The prefix the cache location must start with, such as ``ghac``.
    rates_fail : bool
        Whether an error rate above `ERROR_RATE_LIMIT` is a failure rather
        than a warning.

    Returns
    -------
    Assessment
        The structural failures, the excessive error rates on the side that
        ``rates_fail`` names, and a warning for each nonzero error counter.

    Example
    -------
        >>> assess({"cache_location": "ghac, name: x", "stats": {
        ...     "compile_requests": 1, "cache_writes": 1}}, "ghac").failures
        ()
    """
    stats = document.get("stats", {})
    stats = stats if isinstance(stats, Mapping) else {}
    location = str(document.get("cache_location", ""))
    failures = _structural_failures(stats, location, expected)
    rates = _excessive_error_rates(stats)
    counters = (*WARNED_COUNTERS, "cache_errors")
    warnings = [
        f"{name} is {count}"
        for name in counters
        if (count := _counted(stats.get(name))) > 0
    ]
    (failures if rates_fail else warnings).extend(rates)
    return Assessment(tuple(failures), tuple(warnings))


def parse_arguments(arguments: Sequence[str] | None = None) -> argparse.Namespace:
    """Parse the command line."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--expect-location",
        required=True,
        help="prefix the reported cache location must start with, such as ghac",
    )
    parser.add_argument(
        "--error-rates",
        choices=("fail", "warn"),
        default="fail",
        help="what an error rate above the limit does (default: %(default)s)",
    )
    parser.add_argument("statistics", nargs="?", type=Path, default=DEFAULT_STATISTICS)
    return parser.parse_args(arguments)


def main(arguments: Sequence[str] | None = None) -> int:
    """Report the assessment as workflow commands and return the exit status."""
    options = parse_arguments(arguments)
    try:
        document = json.loads(options.statistics.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"::error::cannot read {options.statistics}: {error}")
        return 1
    if not isinstance(document, Mapping):
        print(f"::error::{options.statistics} is not a statistics object")
        return 1
    assessment = assess(
        document,
        options.expect_location,
        rates_fail=options.error_rates == "fail",
    )
    for warning in assessment.warnings:
        print(f"::warning::sccache {warning}")
    for failure in assessment.failures:
        print(f"::error::sccache {failure}")
    return 1 if assessment.failures else 0


if __name__ == "__main__":
    sys.exit(main())
