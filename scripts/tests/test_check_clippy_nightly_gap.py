"""Test the scheduled Clippy nightly-gap checker.

Run with ``make test-clippy-nightly-gap``. The suite reads the checker as a
module for the pure and I/O boundaries, then runs it as a real subprocess
against a loopback server for the annotations and exit status a scheduled
workflow sees. No test reaches the live network.
"""

from __future__ import annotations

import collections.abc as cabc
import contextlib
import datetime
import http.server
import importlib.util
import subprocess
import sys
import threading
import types
import typing as typ
import urllib.error
import urllib.request
from pathlib import Path

import pytest
from hypothesis import given
from hypothesis import strategies as st

SCRIPTS = Path(__file__).resolve().parents[1]
REPOSITORY_ROOT = SCRIPTS.parent
SCRIPT = SCRIPTS / "check_clippy_nightly_gap.py"
LIVE_TOOLCHAIN = REPOSITORY_ROOT / "rust-toolchain.toml"


@pytest.fixture(scope="module")
def checker() -> types.ModuleType:
    """Import the checker script as a module."""
    spec = importlib.util.spec_from_file_location("check_clippy_nightly_gap", SCRIPT)
    if spec is None or spec.loader is None:
        message = "could not load the Clippy nightly-gap checker"
        raise ImportError(message)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class _Channel(typ.Protocol):
    """The shape of a channel the checker builds."""

    name: str
    day: datetime.date


def _channel(checker: types.ModuleType, day: datetime.date) -> _Channel:
    """Return a channel naming ``day``."""
    return checker.Channel(name=f"nightly-{day.isoformat()}", day=day)


def _document(channel: str = "nightly-2031-03-07") -> bytes:
    """Return a minimal toolchain document naming ``channel``."""
    return f'[toolchain]\nchannel = "{channel}"\n'.encode()


def _diagnose(error: BaseException) -> str:
    """Return an exception's message and cause chain for a readable assertion."""
    parts = [str(error)]
    cause = error.__cause__
    while cause is not None:
        parts.append(str(cause))
        cause = cause.__cause__
    return " | ".join(parts)


@pytest.mark.parametrize(
    ("data", "expected"),
    [
        pytest.param(_document("nightly-2031-03-07"), "2031-03-07", id="minimal"),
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
    checker: types.ModuleType, data: bytes, expected: str
) -> None:
    """The same strict path reads both sources, so every valid shape works."""
    channel = checker.parse_channel(data, "probe.toml")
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
    checker: types.ModuleType, data: bytes, expected: str
) -> None:
    """An unreadable source is an error, never a quiet pass."""
    with pytest.raises(checker.NightlyGapError) as caught:
        checker.parse_channel(data, "probe.toml")
    message = _diagnose(caught.value)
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
    checker: types.ModuleType, gap_days: int, expected: str
) -> None:
    """Forty-five warns, sixty still warns, and sixty-one fails."""
    severity = checker.severity_for(gap_days)
    assert severity.value == expected, (gap_days, severity)


def test_the_gap_is_clippy_minus_whitaker(checker: types.ModuleType) -> None:
    """A negative gap means Whitaker is ahead, which is not a failure."""
    clippy = _channel(checker, datetime.date(2031, 1, 2))
    whitaker = _channel(checker, datetime.date(2031, 1, 3))
    assessment = checker.assess_gap(clippy, whitaker)
    assert assessment.gap_days == -1, assessment
    assert assessment.severity is checker.Severity.OK, assessment


def test_the_thresholds_are_the_reviewed_values(
    checker: types.ModuleType,
) -> None:
    """The named constants carry the reviewed numbers, not a condition."""
    assert checker.WARNING_THRESHOLD_DAYS == 45, checker.WARNING_THRESHOLD_DAYS
    assert checker.FAILURE_THRESHOLD_DAYS == 60, checker.FAILURE_THRESHOLD_DAYS


@given(
    whitaker=st.dates(
        min_value=datetime.date(2000, 1, 1),
        max_value=datetime.date(2035, 12, 31),
    ),
    ahead=st.integers(min_value=-500, max_value=500),
)
def test_the_classification_matches_the_named_thresholds(
    checker: types.ModuleType, whitaker: datetime.date, ahead: int
) -> None:
    """The verdict is the thresholds read over a broad range of pairs."""
    clippy = whitaker + datetime.timedelta(days=ahead)
    assessment = checker.assess_gap(
        _channel(checker, clippy), _channel(checker, whitaker)
    )
    if ahead > checker.FAILURE_THRESHOLD_DAYS:
        expected = checker.Severity.FAILURE
    elif ahead >= checker.WARNING_THRESHOLD_DAYS:
        expected = checker.Severity.WARNING
    else:
        expected = checker.Severity.OK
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
    checker: types.ModuleType, whitaker: datetime.date, ahead: int
) -> None:
    """One more day of drift cannot make the verdict less severe."""
    clippy = whitaker + datetime.timedelta(days=ahead)
    lower = checker.assess_gap(_channel(checker, clippy), _channel(checker, whitaker))
    higher = checker.assess_gap(
        _channel(checker, clippy + datetime.timedelta(days=1)),
        _channel(checker, whitaker),
    )
    assert _RANK[higher.severity.value] >= _RANK[lower.severity.value], (
        ahead,
        lower,
        higher,
    )


class _Response:
    """A minimal ``urlopen`` response carrying fixed bytes."""

    def __init__(self, data: bytes) -> None:
        """Store the bytes the response will return."""
        self._data = data
        self.read_sizes: list[int] = []

    def __enter__(self) -> _Response:
        """Enter the response context."""
        return self

    def __exit__(self, *error: object) -> None:
        """Leave the response context."""
        del error

    def read(self, amount: int = -1) -> bytes:
        """Return at most ``amount`` bytes, recording the bound requested."""
        self.read_sizes.append(amount)
        return self._data if amount < 0 else self._data[:amount]


class _Recorder:
    """A ``urlopen`` stand-in that records its calls and returns a response."""

    def __init__(self, response: _Response) -> None:
        """Store the response to return."""
        self._response = response
        self.calls: list[tuple[object, int]] = []

    def __call__(self, request: object, *, timeout: int) -> _Response:
        """Record the call and return the prepared response."""
        self.calls.append((request, timeout))
        return self._response


class _Raiser:
    """A ``urlopen`` stand-in that raises one prepared error."""

    def __init__(self, error: BaseException) -> None:
        """Store the error to raise."""
        self._error = error

    def __call__(self, request: object, *, timeout: int) -> _Response:
        """Raise the prepared error."""
        del request, timeout
        raise self._error


def test_a_response_at_the_size_limit_is_accepted(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A file exactly at the bound is read, not treated as oversized."""
    data = b"x" * checker.MAXIMUM_RESPONSE_BYTES
    response = _Response(data)
    monkeypatch.setattr(urllib.request, "urlopen", _Recorder(response))
    fetched = checker._fetch_toolchain("https://example.invalid/rust-toolchain.toml")
    assert fetched == data, len(fetched)
    assert response.read_sizes == [checker.MAXIMUM_RESPONSE_BYTES + 1], (
        response.read_sizes
    )


def test_a_response_above_the_size_limit_is_refused(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The read is bounded, and an oversized response is an error."""
    data = b"x" * (checker.MAXIMUM_RESPONSE_BYTES + 10)
    response = _Response(data)
    monkeypatch.setattr(urllib.request, "urlopen", _Recorder(response))
    with pytest.raises(checker.NightlyGapError, match="oversized") as caught:
        checker._fetch_toolchain("https://example.invalid/rust-toolchain.toml")
    assert str(checker.MAXIMUM_RESPONSE_BYTES) in str(caught.value)


def test_the_fetch_makes_exactly_one_request(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """One raw request is the whole external cost of a run."""
    url = "https://example.invalid/rust-toolchain.toml"
    recorder = _Recorder(_Response(_document()))
    monkeypatch.setattr(urllib.request, "urlopen", recorder)
    checker._fetch_toolchain(url)
    assert len(recorder.calls) == 1, recorder.calls
    assert recorder.calls[0][1] == checker.REQUEST_TIMEOUT_SECONDS, recorder.calls


def test_a_timeout_names_the_url_and_the_remedy(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A transient timeout is reported, with a re-run as the remedy."""
    url = "https://example.invalid/rust-toolchain.toml"
    monkeypatch.setattr(urllib.request, "urlopen", _Raiser(TimeoutError("slow")))
    with pytest.raises(checker.NightlyGapError) as caught:
        checker._fetch_toolchain(url)
    message = _diagnose(caught.value)
    assert url in message, message
    assert "timed out" in message, message
    assert "re-run" in message, message


def test_a_url_error_names_the_url_and_the_remedy(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A name-resolution failure is a transient error, not a quiet pass."""
    url = "https://example.invalid/rust-toolchain.toml"
    error = urllib.error.URLError("name resolution failed")
    monkeypatch.setattr(urllib.request, "urlopen", _Raiser(error))
    with pytest.raises(checker.NightlyGapError) as caught:
        checker._fetch_toolchain(url)
    message = _diagnose(caught.value)
    assert url in message, message
    assert "name resolution failed" in message, message
    assert "re-run" in message, message


@pytest.mark.parametrize("status", [404, 500])
def test_an_http_error_reports_its_status(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch, status: int
) -> None:
    """Both a missing and a broken upstream name the status and the URL."""
    url = "https://example.invalid/rust-toolchain.toml"
    error = urllib.error.HTTPError(url, status, "error", None, None)
    monkeypatch.setattr(urllib.request, "urlopen", _Raiser(error))
    with pytest.raises(checker.NightlyGapError) as caught:
        checker._fetch_toolchain(url)
    message = _diagnose(caught.value)
    assert url in message, message
    assert f"HTTP {status}" in message, message


@pytest.mark.parametrize(
    "url",
    [
        pytest.param("ftp://example.invalid/rust-toolchain.toml", id="ftp"),
        pytest.param("file:///etc/passwd", id="file"),
        pytest.param("http://example.com/rust-toolchain.toml", id="remote-http"),
        pytest.param("https:///rust-toolchain.toml", id="https-without-host"),
        pytest.param("not-a-url", id="not-a-url"),
    ],
)
def test_a_disallowed_url_never_reaches_the_network(
    checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch, url: str
) -> None:
    """Only HTTPS or loopback HTTP may be fetched."""
    recorder = _Recorder(_Response(_document()))
    monkeypatch.setattr(urllib.request, "urlopen", recorder)
    with pytest.raises(checker.NightlyGapError, match="refusing to fetch"):
        checker._fetch_toolchain(url)
    assert recorder.calls == [], recorder.calls


def test_annotation_escaping_neutralizes_workflow_commands(
    checker: types.ModuleType,
) -> None:
    """A newline in external text cannot start a new command line."""
    escaped = checker._escape_annotation("50%\r\n::error::injected")
    assert escaped == "50%25%0D%0A::error::injected", escaped
    assert "\n" not in escaped, escaped
    assert "\r" not in escaped, escaped


def test_annotation_escaping_does_not_double_decode(
    checker: types.ModuleType,
) -> None:
    """A literal escape sequence is escaped, not taken for a newline."""
    assert checker._escape_annotation("%0A") == "%250A"


def test_main_keeps_an_injected_command_on_one_line(
    checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failure message from outside is escaped before it is printed."""
    message = "upstream\n::error::injected"

    def explode(url: str) -> bytes:
        """Raise the prepared failure for any URL."""
        del url
        raise checker.NightlyGapError(message)

    monkeypatch.setattr(checker, "_fetch_toolchain", explode)
    status = checker.main(
        toolchain=LIVE_TOOLCHAIN,
        clippy_url="https://example.invalid/rust-toolchain.toml",
    )
    output = capsys.readouterr().out
    assert status == 1, output
    assert "%0A::error::injected" in output, output
    assert not any(
        line.startswith("::error::injected") for line in output.splitlines()
    ), output


@contextlib.contextmanager
def _serve(body: bytes, status: int = 200) -> cabc.Iterator[str]:
    """Serve one toolchain document on loopback and yield its URL."""

    class Handler(http.server.BaseHTTPRequestHandler):
        """Answer every GET with the prepared body and status."""

        def do_GET(self) -> None:
            """Write the prepared response."""
            self.send_response(status)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:
            """Keep the test output quiet."""
            del format, args

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        host, port = server.server_address[:2]
        yield f"http://{host}:{port}/rust-toolchain.toml"
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=5)


def _write_toolchain(path: Path, channel: str) -> Path:
    """Write a minimal toolchain file naming ``channel``."""
    path.write_text(f'[toolchain]\nchannel = "{channel}"\n', encoding="utf-8")
    return path


def _run(*arguments: str) -> subprocess.CompletedProcess[str]:
    """Run the checker as a real subprocess with the test interpreter."""
    return subprocess.run(
        [sys.executable, str(SCRIPT), *arguments],
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )


@pytest.mark.parametrize(
    ("local_channel", "upstream_channel", "status", "annotation"),
    [
        pytest.param(
            "nightly-2031-01-01", "nightly-2031-01-01", 0, None, id="gap-zero"
        ),
        pytest.param(
            "nightly-2031-01-01", "nightly-2031-02-15", 0, "::warning::", id="warn-45"
        ),
        pytest.param(
            "nightly-2031-01-01", "nightly-2031-03-03", 1, "::error::", id="fail-61"
        ),
    ],
)
def test_the_script_reports_the_verdict_it_earns(
    tmp_path: Path,
    local_channel: str,
    upstream_channel: str,
    status: int,
    annotation: str | None,
) -> None:
    """A real run prints the summary and annotation a workflow reads."""
    toolchain = _write_toolchain(tmp_path / "rust-toolchain.toml", local_channel)
    with _serve(_document(upstream_channel)) as url:
        result = _run("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == status, (result.stdout, result.stderr)
    assert local_channel in output, output
    assert upstream_channel in output, output
    assert annotation is None or annotation in output, output


def test_a_failing_gap_states_the_limits_of_the_signal(tmp_path: Path) -> None:
    """Failure names lag only, refuses to prove a move safe, and cites #561."""
    toolchain = _write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with _serve(_document("nightly-2031-03-03")) as url:
        result = _run("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "lag only" in output, output
    assert "does not prove a move is safe" in output, output
    assert "#561" in output, output


def test_an_upstream_error_fails_with_a_clear_message(tmp_path: Path) -> None:
    """A 500 is reported with its status, never read as a pass."""
    toolchain = _write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with _serve(_document(), status=500) as url:
        result = _run("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert "HTTP 500" in output, output
    assert "re-run" in output, output


def test_malformed_upstream_content_fails_closed(tmp_path: Path) -> None:
    """An upstream file without a dated nightly is an error."""
    toolchain = _write_toolchain(tmp_path / "rust-toolchain.toml", "nightly-2031-01-01")
    with _serve(b'[toolchain]\nchannel = "stable"\n') as url:
        result = _run("--toolchain", str(toolchain), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert "dated nightly" in output, output


def test_a_missing_local_file_fails_closed(tmp_path: Path) -> None:
    """A missing Whitaker pin is an error naming the path."""
    missing = tmp_path / "absent.toml"
    with _serve(_document()) as url:
        result = _run("--toolchain", str(missing), "--clippy-url", url)
    output = result.stdout
    assert result.returncode == 1, (result.stdout, result.stderr)
    assert "::error::" in output, output
    assert str(missing) in output, output


def test_the_script_does_not_restate_the_repository_channel(
    checker: types.ModuleType,
) -> None:
    """The check compares the two files; it must not embed Whitaker's pin."""
    live = checker.parse_channel(LIVE_TOOLCHAIN.read_bytes(), str(LIVE_TOOLCHAIN))
    source = SCRIPT.read_text(encoding="utf-8")
    assert live.name not in source, live.name
