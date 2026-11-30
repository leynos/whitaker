"""Test the nightly-gap checker's bounded fetch and its annotations.

The transport module owns the only external effect, so its time and size
bounds, its scheme allow-list, its redirect refusal, and its error messages
are pinned without touching the network. The checker owns the annotations a
workflow reads, so external text must not be able to start a command of its
own.

Run with ``make test-clippy-nightly-gap``.
"""

from __future__ import annotations

import http.client
import types
import urllib.error
import urllib.request

import pytest

from clippy_nightly_gap_support import (
    LIVE_TOOLCHAIN,
    Raiser,
    Recorder,
    Response,
    diagnose,
    document,
)

#: A URL that passes the scheme check but never resolves.
UNREACHABLE = "https://example.invalid/rust-toolchain.toml"


class _DeclaredResponse(Response):
    """A response that also carries a declared Content-Length."""

    def __init__(self, data: bytes, declared: int) -> None:
        """Store the body and the length it claims to carry."""
        super().__init__(data)
        self.headers = {"Content-Length": str(declared)}


def test_a_response_at_the_size_limit_is_accepted(
    clippy_gap_fetch: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A file exactly at the bound is read, not treated as oversized."""
    data = b"x" * clippy_gap_fetch.MAXIMUM_RESPONSE_BYTES
    response = Response(data)
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(response))
    fetched = clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    assert fetched == data, len(fetched)
    assert response.read_sizes == [clippy_gap_fetch.MAXIMUM_RESPONSE_BYTES + 1], (
        response.read_sizes
    )


def test_a_response_above_the_size_limit_is_refused(
    clippy_gap_fetch: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The read is bounded, and an oversized response is an error."""
    data = b"x" * (clippy_gap_fetch.MAXIMUM_RESPONSE_BYTES + 10)
    response = Response(data)
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(response))
    with pytest.raises(clippy_gap_fetch.NightlyGapError, match="oversized") as caught:
        clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    assert str(clippy_gap_fetch.MAXIMUM_RESPONSE_BYTES) in str(caught.value)


def test_a_response_shorter_than_its_declared_length_is_refused(
    clippy_gap_fetch: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A short read is a truncated transport, not a complete document."""
    body = document()
    response = _DeclaredResponse(body, len(body) + 20)
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(response))
    with pytest.raises(clippy_gap_fetch.NightlyGapError, match="truncated") as caught:
        clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    assert f"declared {len(body) + 20} bytes" in str(caught.value)


def test_the_fetch_makes_exactly_one_request(
    clippy_gap_fetch: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """One raw request is the whole external cost of a run."""
    recorder = Recorder(Response(document()))
    monkeypatch.setattr(urllib.request, "build_opener", recorder)
    clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    assert len(recorder.calls) == 1, recorder.calls
    assert recorder.calls[0][1] == clippy_gap_fetch.REQUEST_TIMEOUT_SECONDS, (
        recorder.calls
    )
    assert recorder.handlers == (clippy_gap_fetch._NoRedirects,), recorder.handlers


@pytest.mark.parametrize(
    ("headers", "expected"),
    [
        pytest.param(
            {"Location": "http://example.com/rust-toolchain.toml"},
            "http://example.com/rust-toolchain.toml",
            id="with-target",
        ),
        pytest.param({}, "served directly", id="without-location"),
    ],
)
def test_a_redirect_names_the_requested_url_and_any_target(
    clippy_gap_fetch: types.ModuleType,
    headers: dict[str, str],
    expected: str,
) -> None:
    """A refused redirect names the request, and its target when supplied."""
    handler = clippy_gap_fetch._NoRedirects()
    request = urllib.request.Request(UNREACHABLE)
    with pytest.raises(clippy_gap_fetch.NightlyGapError, match="redirect") as caught:
        handler.http_error_302(request, None, 302, "Found", headers)
    message = str(caught.value)
    assert UNREACHABLE in message, message
    assert expected in message, message
    assert "None" not in message, message


@pytest.mark.parametrize(
    ("error", "expected"),
    [
        pytest.param(TimeoutError("slow"), "timed out", id="timeout"),
        pytest.param(
            urllib.error.URLError("name resolution failed"),
            "name resolution failed",
            id="url-error",
        ),
        pytest.param(
            http.client.IncompleteRead(b"partial"),
            "reading the response",
            id="incomplete-read",
        ),
        pytest.param(ConnectionResetError("reset"), "reset", id="connection-reset"),
    ],
)
def test_a_transient_fetch_failure_names_the_url_and_the_remedy(
    clippy_gap_fetch: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    error: BaseException,
    expected: str,
) -> None:
    """A timeout, resolution failure, or interrupted read needs only a re-run."""
    monkeypatch.setattr(urllib.request, "build_opener", Raiser(error))
    with pytest.raises(clippy_gap_fetch.NightlyGapError) as caught:
        clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert expected in message, message
    assert "re-run" in message, message


@pytest.mark.parametrize("status", [404, 500])
def test_an_http_error_reports_its_status(
    clippy_gap_fetch: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    status: int,
) -> None:
    """Both a missing and a broken upstream name the status and the URL."""
    error = urllib.error.HTTPError(UNREACHABLE, status, "error", None, None)
    monkeypatch.setattr(urllib.request, "build_opener", Raiser(error))
    with pytest.raises(clippy_gap_fetch.NightlyGapError) as caught:
        clippy_gap_fetch.fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert f"HTTP {status}" in message, message


@pytest.mark.parametrize(
    "url",
    [
        pytest.param("ftp://example.invalid/rust-toolchain.toml", id="ftp"),
        pytest.param("file:///etc/passwd", id="file"),
        pytest.param("http://example.com/rust-toolchain.toml", id="remote-http"),
        pytest.param("https:///rust-toolchain.toml", id="https-without-host"),
        pytest.param("https://[", id="malformed-url"),
        pytest.param("not-a-url", id="not-a-url"),
    ],
)
def test_a_disallowed_url_never_reaches_the_network(
    clippy_gap_fetch: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    url: str,
) -> None:
    """Only HTTPS or loopback HTTP may be fetched."""
    recorder = Recorder(Response(document()))
    monkeypatch.setattr(urllib.request, "build_opener", recorder)
    with pytest.raises(clippy_gap_fetch.NightlyGapError, match="refusing to fetch"):
        clippy_gap_fetch.fetch_toolchain(url)
    assert recorder.calls == [], recorder.calls


def test_annotation_escaping_neutralizes_workflow_commands(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """A newline in external text cannot start a new command line."""
    escaped = clippy_gap_checker._escape_annotation("50%\r\n::error::injected")
    assert escaped == "50%25%0D%0A::error::injected", escaped
    assert "\n" not in escaped, escaped
    assert "\r" not in escaped, escaped


def test_annotation_escaping_does_not_double_decode(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """A literal escape sequence is escaped, not taken for a newline."""
    assert clippy_gap_checker._escape_annotation("%0A") == "%250A"


def test_main_keeps_an_injected_command_on_one_line(
    clippy_gap_checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failure message from outside is escaped before it is printed."""
    message = "upstream\n::error::injected"

    def explode(url: str) -> bytes:
        """Raise the prepared failure for any URL."""
        del url
        raise clippy_gap_checker.NightlyGapError(message)

    monkeypatch.setattr(clippy_gap_checker, "fetch_toolchain", explode)
    status = clippy_gap_checker.main(
        toolchain=LIVE_TOOLCHAIN,
        clippy_url=UNREACHABLE,
    )
    output = capsys.readouterr().out
    assert status == 1, output
    assert "%0A::error::injected" in output, output
    assert not any(
        line.startswith("::error::injected") for line in output.splitlines()
    ), output
